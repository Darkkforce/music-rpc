//! Liga e desliga tudo, para o .exe e para o plugin usarem o mesmo código.

use crate::lang::tr;
use crate::config::{Backend, Config};
use crate::{activity, ipc, media, scrobbler, ui, webhook};
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const INTERVAL: Duration = Duration::from_secs(16);
const MIN_GAP: Duration = Duration::from_secs(1);

/// Uma instância rodando. Ao ser descartada, limpa o status e solta a porta.
pub struct Engine {
    ui: Arc<ui::Ui>,
    worker: Option<JoinHandle<()>>,
}

impl Engine {
    /// `dir` é a pasta onde fica o `estado.json`.
    pub fn start(config: Config, dir: &Path, ui: Arc<ui::Ui>, test: bool) -> Result<Self, String> {
        let receiver = if !test && config.backend == Backend::WebScrobbler {
            let notifier = ui.clone();
            let receiver = webhook::Receiver::start(config.webhook_port, dir.join("estado.json"), move || notifier.notify())?;
            println!("{} http://127.0.0.1:{}", tr("Aguardando o Web Scrobbler em", "Waiting for Web Scrobbler at"), config.webhook_port);
            Some(receiver)
        } else {
            None
        };
        let worker_ui = ui.clone();
        let worker = std::thread::spawn(move || {
            publish(test, &config, scrobbler::Scrobbler::new(), receiver, &worker_ui);
        });
        Ok(Self { ui, worker: Some(worker) })
    }

    /// Espera até o laço terminar (só acontece depois de `Ui::stop`).
    pub fn join(mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.ui.stop();
            let _ = worker.join();
        }
    }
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

    while !ui.stopped() {
        let (status, wanted): (String, Option<Value>) = if !ui.visible() {
            (tr("Status desativado no menu.", "Status turned off in the menu.").into(), None)
        } else if test {
            (
                tr("Teste: atividade fixa publicada. Confira seu perfil.", "Test: fixed activity published. Check your profile.").into(),
                Some(json!({ "type": 2, "name": "teste do music-rpc", "details": "Música de teste", "state": "Artista de teste" })),
            )
        } else if config.hide_when_spotify_open && spotify_open() {
            (tr("Spotify aberto, status oculto.", "Spotify is open, status hidden.").into(), None)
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
                    format!("{}: {} - {}", tr("Tocando", "Playing"), track.artist, track.name),
                    Some(activity::build(config, &track)),
                ),
                Ok(None) if receiver.as_ref().is_some_and(|r| !r.heard()) => {
                    (tr("Nada recebido do Web Scrobbler ainda.", "Nothing received from Web Scrobbler yet.").into(), None)
                }
                Ok(None) => (tr("Nada tocando.", "Nothing playing.").into(), None),
                Err(err) => (format!("{}: {err}", tr("Erro", "Error")), None),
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
    // Ao desligar, não deixa o status para trás.
    if let Some(client) = &mut client {
        let _ = client.set_activity(None);
    }
}
