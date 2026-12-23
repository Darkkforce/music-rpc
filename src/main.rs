// Sem janela de terminal no Windows: o programa fica no ícone da bandeja.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod tray;

use config::Config;
use music_rpc::config;
use music_rpc::engine::Engine;
use music_rpc::scrobbler;
use music_rpc::ui;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

/// Ao lado do executável, para funcionar também quando aberto pela inicialização do Windows.
fn config_path() -> PathBuf {
    std::env::current_exe()
        .map(|exe| exe.with_file_name("config.toml"))
        .unwrap_or_else(|_| "config.toml".into())
}

fn run(test: bool, ui: Arc<ui::Ui>) -> Result<(), String> {
    let path = config_path();
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("{} {}: {e}", music_rpc::lang::tr("não consegui ler", "could not read"), path.display()))?;
    // O teste só precisa do application_id.
    let config = Config::parse(&text, !test)?;

    if std::env::args().any(|arg| arg == "--diagnostico") {
        let report = scrobbler::Scrobbler::new().diagnose(&config);
        let file = path.with_file_name("diagnostico.txt");
        std::fs::write(&file, &report).map_err(|e| e.to_string())?;
        println!("{}", report.split("--- HTML ---").next().unwrap_or_default());
        println!("Relatório completo em {}", file.display());
        return Ok(());
    }
    let dir = path.parent().unwrap_or_else(|| ".".as_ref());
    Engine::start(config, dir, ui, test)?.join();
    Ok(())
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
