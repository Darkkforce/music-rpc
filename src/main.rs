// Sem janela de terminal no Windows: o programa fica no ícone da bandeja.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod activity;
mod config;
mod ipc;
mod media;
mod scrobbler;
#[cfg(windows)]
mod tray;
mod ui;
mod webhook;

use config::{Backend, Config};
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

const INTERVAL: Duration = Duration::from_secs(16);
const MIN_GAP: Duration = Duration::from_secs(1);

/// Ao lado do executável, para funcionar também quando aberto pela inicialização do Windows.
fn config_path() -> PathBuf {
    std::env::current_exe()
        .map(|exe| exe.with_file_name("config.toml"))
        .unwrap_or_else(|_| "config.toml".into())
}

#[cfg(windows)]
fn spotify_open() -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq Spotify.exe", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains("Spotify.exe"))
}

#[cfg(not(windows))]
fn spotify_open() -> bool {
    false
}

fn run(test: bool, ui: Arc<ui::Ui>) -> Result<(), String> {
    let path = config_path();
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("não consegui ler {}: {e}", path.display()))?;
    // O teste só precisa do application_id.
    let config = Config::parse(&text, !test)?;

    let scrobbler = scrobbler::Scrobbler::new();
    if std::env::args().any(|arg| arg == "--diagnostico") {
        let report = scrobbler.diagnose(&config);
        let file = path.with_file_name("diagnostico.txt");
        std::fs::write(&file, &report).map_err(|e| e.to_string())?;
        println!("{}", report.split("--- HTML ---").next().unwrap_or_default());
        println!("Relatório completo em {}", file.display());
        return Ok(());
    }
    let receiver = if !test && config.backend == Backend::WebScrobbler {
        let notifier = ui.clone();
        let receiver = webhook::Receiver::start(config.webhook_port, path.with_file_name("estado.json"), move || notifier.notify())?;
        println!("Aguardando o Web Scrobbler em http://127.0.0.1:{}", config.webhook_port);
        Some(receiver)
    } else {
        None
    };
    publish(test, &config, scrobbler, receiver, &ui);
    Ok(())
}

/// Lê a música e a envia ao Discord, sem parar.
fn publish(
    test: bool,
    config: &Config,
    mut scrobbler: scrobbler::Scrobbler,
    receiver: Option<webhook::Receiver>,
    ui: &ui::Ui,
) {
    let mut client: Option<ipc::Client> = None;
    let mut last_status = String::new();
    let mut failures = 0;
    let mut guard = media::Guard::default();
    // O que o Discord já recebeu e quando, para só enviar o que mudou.
    let mut last_sent: Option<(Option<Value>, Instant)> = None;

    loop {
        let (status, wanted): (String, Option<Value>) = if !ui.visible() {
            ("Status desativado no menu.".into(), None)
        } else if test {
            (
                "Teste: atividade fixa publicada. Confira seu perfil.".into(),
                Some(json!({ "type": 2, "name": "teste do music-rpc", "details": "Música de teste", "state": "Artista de teste" })),
            )
        } else if config.hide_when_spotify_open && spotify_open() {
            ("Spotify aberto, status oculto.".into(), None)
        } else {
            let fetched = match &receiver {
                Some(receiver) => Ok(receiver.playing().and_then(|(track, saved, restored)| {
                    let titles = media::playing_titles();
                    let now = Instant::now();
                    let alive = guard.alive(&track, saved.as_deref(), restored, titles.as_deref(), now);
                    receiver.set_anchor(guard.anchor.clone());
                    alive.then_some(track)
                })),
                None => scrobbler.fetch(config),
            };
            failures = if fetched.is_err() { failures + 1 } else { 0 };
            // Uma falha passageira não apaga o status; só depois de 4 seguidas.
            if let (Err(err), 1..=3) = (&fetched, failures) {
                eprintln!("Erro: {err} (tentativa {failures}, mantendo o status)");
                ui.wait(INTERVAL);
                continue;
            }
            match fetched {
                Ok(Some(track)) => (
                    format!("Tocando: {} - {}", track.artist, track.name),
                    Some(activity::build(config, &track)),
                ),
                Ok(None) if receiver.as_ref().is_some_and(|r| !r.heard()) => {
                    ("Nada recebido do Web Scrobbler ainda.".into(), None)
                }
                Ok(None) => ("Nada tocando.".into(), None),
                Err(err) => (format!("Erro: {err}"), None),
            }
        };

        // Reenvia de tempos em tempos para perceber se o Discord reiniciou.
        let unchanged = matches!(&last_sent, Some((last, at)) if *last == wanted && at.elapsed() < INTERVAL);
        let sent = if unchanged && client.is_some() {
            Ok(())
        } else {
            // O Discord limita a frequência; avisos muito próximos viram um só envio.
            if last_sent.as_ref().is_some_and(|(_, at)| at.elapsed() < MIN_GAP) {
                std::thread::sleep(MIN_GAP);
                continue;
            }
            last_sent = Some((wanted.clone(), Instant::now()));
            match &mut client {
                Some(client) => client.set_activity(wanted.as_ref()),
                None => ipc::Client::connect(&config.application_id)
                    .and_then(|new| client.insert(new).set_activity(wanted.as_ref())),
            }
        };
        let status = match sent {
            Ok(()) => status,
            Err(err) => {
                last_sent = None;
                if err.kind() != ErrorKind::InvalidInput {
                    client = None;
                }
                format!("Discord: {err}")
            }
        };
        if status != last_status {
            println!("{status}");
            ui.set_status(&status);
            last_status = status;
        }
        // Os avisos da extensão já estão na memória, então dá para olhar mais vezes.
        ui.wait(if receiver.is_some() { Duration::from_secs(4) } else { INTERVAL });
    }
}

fn main() -> ExitCode {
    let test = std::env::args().any(|arg| arg == "--teste");
    let ui = Arc::new(ui::Ui::default());

    #[cfg(windows)]
    {
        // Com --teste ou --diagnostico num terminal, as mensagens aparecem nele.
        tray::attach_console();
        if !std::env::args().any(|arg| arg == "--diagnostico") {
            let worker_ui = ui.clone();
            let worker = std::thread::spawn(move || {
                if let Err(err) = run(test, worker_ui) {
                    tray::error(&err);
                    std::process::exit(1);
                }
            });
            if let Err(err) = tray::run(&ui, worker, &config_path()) {
                tray::error(&err);
                return ExitCode::FAILURE;
            }
            return ExitCode::SUCCESS;
        }
    }

    match run(test, ui) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            #[cfg(windows)]
            tray::error(&err);
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}
