//! DLL que o Sunbird carrega dentro do Discord.
//!
//! As chamadas do JavaScript só deixam um pedido e voltam na hora. Quem liga e
//! desliga é uma thread própria: esperar o laço terminar na thread do Discord
//! poderia travar, porque o laço espera respostas do próprio Discord.

use music_rpc::config::Config;
use music_rpc::lang::{self, tr};
use music_rpc::engine::Engine;
use music_rpc::ui::Ui;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};

type Reply = unsafe extern "C" fn(slot: *mut c_void, bytes: *const u8, len: usize);

/// `Some(config em JSON)` liga, `None` desliga.
static COMMANDS: OnceLock<Sender<Option<String>>> = OnceLock::new();
static CURRENT: Mutex<Option<Arc<Ui>>> = Mutex::new(None);
static ERROR: Mutex<String> = Mutex::new(String::new());

fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("music-rpc-sunbird")
}

fn start(json: &str) -> Result<(Engine, Arc<Ui>), String> {
    let config: Config = serde_json::from_str(json).map_err(|e| e.to_string())?;
    lang::set(config.language);
    let id = &config.application_id;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(tr("preencha o Application ID nas configurações do plugin", "fill in the Application ID in the plugin settings").into());
    }
    let dir = data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ui = Arc::new(Ui::default());
    let engine = Engine::start(config, &dir, ui.clone(), false)?;
    Ok((engine, ui))
}

fn commands() -> &'static Sender<Option<String>> {
    COMMANDS.get_or_init(|| {
        let (sender, receiver) = channel::<Option<String>>();
        std::thread::spawn(move || {
            let mut engine = None;
            for command in receiver {
                // Desliga o anterior antes, para soltar a porta.
                drop(engine.take());
                *CURRENT.lock().expect("plugin") = None;
                ERROR.lock().expect("plugin").clear();
                match command.map(|json| start(&json)) {
                    Some(Ok((new, ui))) => {
                        engine = Some(new);
                        *CURRENT.lock().expect("plugin") = Some(ui);
                    }
                    Some(Err(err)) => *ERROR.lock().expect("plugin") = err,
                    None => {}
                }
            }
        });
        sender
    })
}

#[no_mangle]
pub extern "C" fn sunbird_native_init(_api: *const c_void) -> i32 {
    commands();
    0
}

#[no_mangle]
pub extern "C" fn sunbird_native_unload() {
    let _ = commands().send(None);
}

/// # Safety
/// `arg` precisa apontar para `len` bytes, como o Sunbird garante.
#[no_mangle]
pub unsafe extern "C" fn music_rpc_start(arg: *const u8, len: usize, _reply: Reply, _slot: *mut c_void) {
    if arg.is_null() {
        return;
    }
    let bytes = std::slice::from_raw_parts(arg, len);
    let _ = commands().send(Some(String::from_utf8_lossy(bytes).into_owned()));
}

#[no_mangle]
pub extern "C" fn music_rpc_stop(_arg: *const u8, _len: usize, _reply: Reply, _slot: *mut c_void) {
    let _ = commands().send(None);
}

/// # Safety
/// `reply` e `slot` vêm do Sunbird e valem durante a chamada.
#[no_mangle]
pub unsafe extern "C" fn music_rpc_status(_arg: *const u8, _len: usize, reply: Reply, slot: *mut c_void) {
    let error = ERROR.lock().expect("plugin").clone();
    let status = match CURRENT.lock().expect("plugin").as_ref() {
        Some(ui) => ui.status(),
        None if error.is_empty() => tr("Desligado", "Off").into(),
        None => format!("{}: {error}", tr("Erro", "Error")),
    };
    reply(slot, status.as_ptr(), status.len());
}
