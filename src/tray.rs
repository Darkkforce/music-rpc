//! Ícone perto do relógio, com o menu do programa.

use music_rpc::lang::{self, tr};
use crate::config::{Backend, Config};
use crate::ui::Ui;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::thread::JoinHandle;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIconBuilder};
use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MessageBoxW, SetTimer, TranslateMessage, MB_ICONERROR, MB_ICONINFORMATION, MSG,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "music-rpc";

pub fn attach_console() {
    // SAFETY: sem terminal pai a chamada apenas falha.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn error(message: &str) {
    message_box(message, MB_ICONERROR);
}

fn message_box(message: &str, kind: u32) {
    let (message, title) = (wide(message), wide("music-rpc"));
    // SAFETY: textos terminados em zero e válidos durante a chamada.
    unsafe { MessageBoxW(std::ptr::null_mut(), message.as_ptr(), title.as_ptr(), kind) };
}

fn reg(args: &[&str]) -> Option<String> {
    let out = Command::new("reg").args(args).creation_flags(CREATE_NO_WINDOW).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn starts_with_windows() -> bool {
    reg(&["query", RUN_KEY, "/v", RUN_NAME]).is_some()
}

fn set_startup(enabled: bool) {
    if !enabled {
        reg(&["delete", RUN_KEY, "/v", RUN_NAME, "/f"]);
    } else if let Ok(exe) = std::env::current_exe() {
        let command = format!("\"{}\"", exe.display());
        reg(&["add", RUN_KEY, "/v", RUN_NAME, "/d", &command, "/f"]);
    }
}

/// Círculo roxo com uma nota musical, desenhado aqui para não precisar de arquivo.
fn icon() -> Result<Icon, String> {
    const SIZE: i32 = 32;
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let circle = (2 * x - 31).pow(2) + (2 * y - 31).pow(2) <= 31 * 31;
            let head = (x - 12).pow(2) + (y - 22).pow(2) <= 20;
            let stem = (15..=17).contains(&x) && (7..=22).contains(&y);
            let flag = (18..=23).contains(&x) && (7..=11).contains(&(y - (x - 18) / 2));
            pixels.extend_from_slice(&if head || stem || flag {
                [255, 255, 255, 255]
            } else if circle {
                [88, 101, 242, 255]
            } else {
                [0, 0, 0, 0]
            });
        }
    }
    Icon::from_rgba(pixels, SIZE as u32, SIZE as u32).map_err(|e| e.to_string())
}

/// Lê o config.toml como o programa faz ao abrir.
fn read_config(path: &Path) -> Result<Config, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", tr("não consegui ler o config.toml", "could not read config.toml")))?;
    Config::parse(&text, true)
}

/// Abre uma cópia nova do programa, que lê o config.toml de novo.
fn restart() -> std::io::Result<()> {
    Command::new(std::env::current_exe()?).spawn().map(drop)
}

/// Troca a linha `language` do config.toml, sem mexer no resto.
fn switch_language(path: &Path) -> std::io::Result<()> {
    let text = std::fs::read_to_string(path)?;
    let mut lines: Vec<&str> = text
        .trim_start_matches('\u{feff}')
        .lines()
        .filter(|line| !line.trim_start().starts_with("language"))
        .collect();
    lines.insert(0, if lang::english() { "language = \"pt\"" } else { "language = \"en\"" });
    std::fs::write(path, lines.join("\r\n") + "\r\n")
}

fn how_to_connect(path: &Path) {
    let text = match read_config(path) {
        Ok(config) if config.backend == Backend::WebScrobbler && lang::english() => format!(
            "In Web Scrobbler options, open Accounts > Webhook, type a name, use the URL\n\nhttp://127.0.0.1:{}\n\nand click Add Webhook. Then reload the music tab and press play.",
            config.webhook_port
        ),
        Ok(config) if config.backend == Backend::WebScrobbler => format!(
            "Nas opções do Web Scrobbler, abra Contas > Webhook, dê um nome, use a URL\n\nhttp://127.0.0.1:{}\n\ne clique em Adicionar Webhook. Depois recarregue a aba da música e dê play.",
            config.webhook_port
        ),
        Ok(_) => tr("O config.toml não está no modo \"webscrobbler\". Mude backend e recarregue as configurações.", "config.toml is not in \"webscrobbler\" mode. Change backend and reload the settings.").into(),
        Err(err) => err,
    };
    message_box(&text, MB_ICONINFORMATION);
}

/// Usa o icone.ico ao lado do programa, o embutido na compilação ou o desenhado.
fn load_icon(config: &Path) -> Result<Icon, String> {
    let file = config.with_file_name("icone.ico");
    if file.exists() {
        match Icon::from_path(&file, Some((32, 32))) {
            Ok(icon) => return Ok(icon),
            Err(err) => error(&format!("{}: {err}", tr("não consegui usar o icone.ico", "could not use icone.ico"))),
        }
    }
    Icon::from_resource(1, Some((32, 32))).or_else(|_| icon())
}

/// No menu, "&" marca atalho de teclado; a dica do ícone aceita até 127 caracteres.
fn short(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        text.into()
    } else {
        text.chars().take(limit - 1).chain(['…']).collect()
    }
}

pub fn run(ui: &Ui, worker: JoinHandle<()>, config: &Path) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", tr("não consegui criar o ícone", "could not create the icon"));
    let status = MenuItem::new(tr("Iniciando...", "Starting..."), false, None);
    let visible = CheckMenuItem::new(tr("Mostrar no Discord", "Show on Discord"), true, true, None);
    let startup = CheckMenuItem::new(tr("Iniciar com o Windows", "Start with Windows"), true, starts_with_windows(), None);
    let settings = MenuItem::new(tr("Abrir configurações", "Open settings"), true, None);
    let reload = MenuItem::new(tr("Recarregar configurações", "Reload settings"), true, None);
    let help = MenuItem::new(tr("Como conectar o Web Scrobbler", "How to connect Web Scrobbler"), true, None);
    let language = MenuItem::new(tr("Switch to English", "Mudar para português"), true, None);
    let quit = MenuItem::new(tr("Sair", "Quit"), true, None);
    let menu = Menu::with_items(&[
        &status,
        &PredefinedMenuItem::separator(),
        &visible,
        &startup,
        &settings,
        &reload,
        &help,
        &language,
        &PredefinedMenuItem::separator(),
        &quit,
    ])
    .map_err(|e| fail(&e))?;
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_icon(load_icon(config)?)
        .with_tooltip("music-rpc")
        .build()
        .map_err(|e| fail(&e))?;

    // O temporizador acorda o laço para atualizar o texto da música.
    // SAFETY: temporizador da própria thread, sem função de retorno.
    unsafe { SetTimer(std::ptr::null_mut(), 0, 500, None) };
    let mut shown = String::new();
    // SAFETY: MSG é uma estrutura C preenchida por GetMessageW.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: ponteiro válido; o laço roda na thread que criou o ícone.
    while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {
        // SAFETY: mensagem recebida logo acima.
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == *quit.id() {
                // Ao encerrar, o Discord remove o status sozinho.
                return Ok(());
            } else if event.id == *visible.id() {
                ui.set_visible(visible.is_checked());
            } else if event.id == *startup.id() {
                set_startup(startup.is_checked());
                startup.set_checked(starts_with_windows());
            } else if event.id == *language.id() {
                // Só troca se o arquivo estiver válido, para poder reabrir.
                match read_config(config).and_then(|_| {
                    switch_language(config).and_then(|()| restart()).map_err(|e| e.to_string())
                }) {
                    Ok(()) => return Ok(()),
                    Err(e) => error(&e),
                }
            } else if event.id == *help.id() {
                how_to_connect(config);
            } else if event.id == *reload.id() {
                // Com erro no arquivo, o programa continua rodando como estava.
                match read_config(config) {
                    Ok(_) => match restart() {
                        Ok(()) => return Ok(()),
                        Err(e) => error(&format!("{}: {e}", tr("não consegui reiniciar", "could not restart"))),
                    },
                    Err(e) => error(&e),
                }
            } else if event.id == *settings.id() {
                if let Err(e) = Command::new("notepad").arg(config).spawn() {
                    error(&format!("{}: {e}", tr("não consegui abrir o Bloco de Notas", "could not open Notepad")));
                }
            }
        }
        // O laço só termina por erro, e o erro é mostrado pela própria thread.
        if worker.is_finished() {
            return Err(tr("o programa parou inesperadamente", "the program stopped unexpectedly").into());
        }
        let now = ui.status();
        if now != shown {
            status.set_text(short(&now, 60).replace('&', "&&"));
            let _ = tray.set_tooltip(Some(short(&now, 120)));
            shown = now;
        }
    }
    Ok(())
}
