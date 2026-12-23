//! Recebe os avisos do Webhook do Web Scrobbler num servidor HTTP local.

use crate::lang::tr;
use crate::scrobbler::{youtube_thumbnail, Track};
use serde_json::{json, Value};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Sem duração conhecida, o status some depois deste tempo.
const UNKNOWN_DURATION: f64 = 600.0;
/// A extensão não avisa quando a aba fecha, então o status expira no fim da música.
const MARGIN: f64 = 30.0;
const MAX_BODY: usize = 1 << 20;

#[derive(Default)]
struct State {
    current: Option<(Track, Instant)>,
    /// Algum aviso da extensão já chegou desde que o programa abriu.
    heard: bool,
    /// A música veio do arquivo e a extensão ainda não falou dela.
    restored: bool,
    /// Título visto no controle de mídia do Windows.
    anchor: Option<String>,
    file: Option<PathBuf>,
}

impl State {
    /// Guarda a música atual, para recuperá-la se o programa for reaberto.
    fn save(&self, now: Instant, clock: u64) {
        let Some(file) = &self.file else {
            return;
        };
        let result = match &self.current {
            Some((track, until)) => {
                let until = clock + until.saturating_duration_since(now).as_millis() as u64;
                std::fs::write(file, json!({ "track": track, "until": until, "anchor": self.anchor }).to_string())
            }
            None => std::fs::remove_file(file),
        };
        match result {
            Err(err) if err.kind() != io::ErrorKind::NotFound => eprintln!("estado.json: {err}"),
            _ => {}
        }
    }

    fn load(file: PathBuf, now: Instant, clock: u64) -> Self {
        let saved: Value = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let left = saved["until"].as_u64().unwrap_or(0).saturating_sub(clock).min(86_400_000);
        let current = serde_json::from_value::<Track>(saved["track"].clone())
            .ok()
            .filter(|_| left > 0)
            .map(|track| (track, now + Duration::from_millis(left)));
        Self {
            restored: current.is_some(),
            anchor: text(&saved["anchor"]),
            current,
            heard: false,
            file: Some(file),
        }
    }

    /// `clock` é a hora atual em milissegundos desde 1970.
    fn apply(&mut self, event: &Value, now: Instant, clock: u64) {
        self.heard |= event["eventName"].is_string();
        let song = &event["data"]["song"];
        // "processed" tem as correções da extensão; "parsed", o que veio do site.
        let field = |key: &str| text(&song["processed"][key]).or_else(|| text(&song["parsed"][key]));
        let (Some(name), Some(artist)) = (field("track"), field("artist")) else {
            return;
        };
        match event["eventName"].as_str() {
            Some("nowplaying" | "resumedplaying") => {}
            Some("paused") => {
                // Outra aba pausada não apaga a música que está tocando.
                if matches!(&self.current, Some((t, _)) if t.name == name && t.artist == artist) {
                    self.current = None;
                    self.save(now, clock);
                }
                return;
            }
            _ => return,
        }

        let parsed = &song["parsed"];
        let metadata = &song["metadata"];
        let duration = parsed["duration"]
            .as_f64()
            .or_else(|| song["processed"]["duration"].as_f64())
            .filter(|d| *d > 0.0);
        let position = parsed["currentTime"].as_f64().filter(|t| *t >= 0.0);
        let played = position.unwrap_or(0.0);
        let left = duration.map_or(UNKNOWN_DURATION, |d| (d - played).clamp(0.0, 86_400.0));
        // Ao retomar sem saber a posição, é melhor não mostrar tempo do que mostrar errado.
        let started_at = position
            .or((event["eventName"] == "nowplaying").then_some(0.0))
            .map(|p| clock.saturating_sub((p * 1000.0) as u64));
        let ends_at = started_at
            .zip(duration)
            .map(|(start, d)| start + (d * 1000.0) as u64)
            .filter(|end| *end > clock);
        let https = |value: &Value| text(value).filter(|url| url.starts_with("https://"));

        let track = Track {
            album: field("album").unwrap_or_default(),
            image_url: https(&parsed["trackArt"])
                .or_else(|| https(&metadata["trackArtUrl"]))
                .or_else(|| parsed["originUrl"].as_str().and_then(youtube_thumbnail)),
            track_url: https(&metadata["trackUrl"]).or_else(|| https(&parsed["originUrl"])),
            artist_url: https(&metadata["artistUrl"]),
            album_url: https(&metadata["albumUrl"]),
            service_name: text(&song["connector"]["label"]),
            name,
            artist,
            started_at,
            ends_at,
        };
        self.current = Some((track, now + Duration::from_secs_f64(left + MARGIN)));
        self.restored = false;
        self.anchor = None;
        self.save(now, clock);
    }

    fn playing(&self, now: Instant) -> Option<Track> {
        self.current
            .as_ref()
            .filter(|(_, until)| now < *until)
            .map(|(track, _)| track.clone())
    }
}

fn unix_millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis() as u64)
}

fn text(value: &Value) -> Option<String> {
    value.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

pub struct Receiver {
    state: Arc<Mutex<State>>,
    address: SocketAddr,
    closing: Arc<AtomicBool>,
    server: Option<JoinHandle<()>>,
}

/// Fecha o servidor e solta a porta, para o plugin poder ser religado.
impl Drop for Receiver {
    fn drop(&mut self) {
        self.closing.store(true, Ordering::SeqCst);
        // Uma conexão vazia acorda o `accept`. Se falhar, não espera para não travar.
        if TcpStream::connect(self.address).is_ok() {
            if let Some(server) = self.server.take() {
                let _ = server.join();
            }
        }
    }
}

impl Receiver {
    /// `on_change` é chamada a cada aviso da extensão.
    pub fn start(port: u16, file: PathBuf, on_change: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        // Só 127.0.0.1: nada da rede alcança o programa.
        // Ao recarregar, a cópia anterior pode demorar um instante para soltar a porta.
        let listener = (0..20)
            .find_map(|_| {
                TcpListener::bind(("127.0.0.1", port))
                    .inspect_err(|_| std::thread::sleep(Duration::from_millis(150)))
                    .ok()
            })
            .map_or_else(|| TcpListener::bind(("127.0.0.1", port)), Ok)
            .map_err(|e| format!("{} {port} ({}): {e}", tr("não consegui abrir a porta", "could not open port"), tr("o programa já está aberto?", "is it already running?")))?;
        let state = Arc::new(Mutex::new(State::load(file, Instant::now(), unix_millis())));
        let shared = state.clone();
        let on_change = Arc::new(on_change);
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        let closing = Arc::new(AtomicBool::new(false));
        let stop = closing.clone();
        let server = std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let state = shared.clone();
                let on_change = on_change.clone();
                std::thread::spawn(move || {
                    if let Err(err) = handle(stream, &state, on_change.as_ref()) {
                        eprintln!("Webhook: {err}");
                    }
                });
            }
        });
        Ok(Self { state, address, closing, server: Some(server) })
    }

    pub fn heard(&self) -> bool {
        self.state.lock().expect("estado do webhook").heard
    }

    /// A música, o título salvo do Windows e se ela veio do arquivo.
    pub fn playing(&self) -> Option<(Track, Option<String>, bool)> {
        let state = self.state.lock().expect("estado do webhook");
        let track = state.playing(Instant::now())?;
        Some((track, state.anchor.clone(), state.restored))
    }

    pub fn set_anchor(&self, anchor: Option<String>) {
        let mut state = self.state.lock().expect("estado do webhook");
        if anchor.is_some() && state.anchor != anchor {
            state.anchor = anchor;
            state.save(Instant::now(), unix_millis());
        }
    }
}

fn handle(stream: TcpStream, state: &Mutex<State>, on_change: &dyn Fn()) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut head = (&mut reader).take(16 * 1024);
    let mut method = String::new();
    let mut length = 0;
    let mut origin = String::new();
    let mut line = String::new();
    loop {
        line.clear();
        if head.read_line(&mut line)? == 0 {
            return Ok(());
        }
        if method.is_empty() {
            method = line.split(' ').next().unwrap_or_default().to_owned();
        } else if let Some((key, value)) = line.split_once(':') {
            match key.to_ascii_lowercase().as_str() {
                "content-length" => length = value.trim().parse().unwrap_or(MAX_BODY + 1),
                "origin" => origin = value.trim().to_owned(),
                _ => {}
            }
        } else if line.trim().is_empty() {
            break;
        }
    }

    // Um site aberto no navegador não pode falsificar o seu status.
    let allowed = origin.is_empty() || origin.starts_with("chrome-extension://") || origin.starts_with("moz-extension://");
    let status = if !allowed {
        "403 Forbidden"
    } else if length > MAX_BODY {
        "413 Payload Too Large"
    } else {
        if method == "POST" {
            let mut body = vec![0; length];
            reader.read_exact(&mut body)?;
            if let Ok(event) = serde_json::from_slice(&body) {
                state.lock().expect("estado do webhook").apply(&event, Instant::now(), unix_millis());
                on_change();
            }
        }
        "200 OK"
    };

    // Os cabeçalhos CORS dispensam pedir permissão extra para a extensão.
    let cors = if allowed && !origin.is_empty() {
        format!("Access-Control-Allow-Origin: {origin}\r\nAccess-Control-Allow-Methods: POST\r\nAccess-Control-Allow-Headers: Content-Type\r\nAccess-Control-Allow-Private-Network: true\r\n")
    } else {
        String::new()
    };
    (&stream).write_all(format!("HTTP/1.1 {status}\r\n{cors}Content-Length: 0\r\nConnection: close\r\n\r\n").as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn event(kind: &str, track: &str) -> Value {
        json!({"eventName": kind, "data": {"song": {
            "parsed": {"track": "bruto", "artist": "A", "duration": 100, "currentTime": 40,
                       "originUrl": "https://youtu.be/abc"},
            "processed": {"track": track},
            "metadata": {}, "connector": {"label": "YouTube"}}}})
    }

    #[test]
    fn solta_a_porta_ao_desligar() {
        let file = std::env::temp_dir().join(format!("music-rpc-porta-{}.json", std::process::id()));
        let receiver = Receiver::start(0, file, || {}).unwrap();
        let address = receiver.address;
        drop(receiver);
        assert!(TcpListener::bind(address).is_ok());
    }

    #[test]
    fn toca_pausa_e_expira() {
        let mut state = State::default();
        let now = Instant::now();
        state.apply(&event("nowplaying", "S"), now, 1_000_000);
        let track = state.playing(now).unwrap();
        assert_eq!((track.name.as_str(), track.artist.as_str()), ("S", "A"));
        assert_eq!(track.image_url.as_deref(), Some("https://i.ytimg.com/vi/abc/maxresdefault.jpg"));
        assert!(state.playing(now + Duration::from_secs(89)).is_some());
        assert!(state.playing(now + Duration::from_secs(91)).is_none());
        state.apply(&event("paused", "outra"), now, 1_000_000);
        assert!(state.playing(now).is_some());
        state.apply(&event("paused", "S"), now, 1_000_000);
        assert!(state.playing(now).is_none());
        state.apply(&event("resumedplaying", "S"), now, 1_000_000);
        assert!(state.playing(now).is_some());
    }

    #[test]
    fn barra_de_progresso() {
        let mut state = State::default();
        let now = Instant::now();
        state.apply(&event("nowplaying", "S"), now, 1_000_000);
        let track = state.playing(now).unwrap();
        assert_eq!((track.started_at, track.ends_at), (Some(960_000), Some(1_060_000)));

        let mut resumed = event("resumedplaying", "S");
        resumed["data"]["song"]["parsed"]["currentTime"] = Value::Null;
        state.apply(&resumed, now, 1_000_000);
        assert_eq!(state.playing(now).unwrap().started_at, None);
    }

    #[test]
    fn recupera_a_musica_ao_reabrir() {
        let file = std::env::temp_dir().join(format!("music-rpc-teste-{}.json", std::process::id()));
        let now = Instant::now();
        let mut state = State { file: Some(file.clone()), ..State::default() };
        state.apply(&event("nowplaying", "S"), now, 1_000_000);
        let loaded = State::load(file.clone(), now, 1_010_000);
        assert!(loaded.restored);
        assert_eq!(loaded.playing(now).unwrap().name, "S");
        assert!(State::load(file.clone(), now, 2_000_000).playing(now).is_none());
        state.apply(&event("paused", "S"), now, 1_000_000);
        assert!(!file.exists());
    }
}
