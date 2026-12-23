//! Port de lastfm.ts, native.ts e listenbrainz.ts.

use crate::lang::tr;
use crate::config::{Backend, Config};
use scraper::{ElementRef, Html, Selector};
use serde_json::Value;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use url::Url;

const USER_AGENT: &str = concat!("music-rpc/", env!("CARGO_PKG_VERSION"), " (uso pessoal)");
const LASTFM: &str = "https://www.last.fm";
const CACHE_TTL: Duration = Duration::from_secs(15 * 60);

const BROWSER_HEADERS: [(&str, &str); 15] = [
    ("accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/jxl,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7"),
    ("accept-language", "en-US,en;q=0.9"),
    ("cache-control", "no-cache"),
    ("pragma", "no-cache"),
    ("priority", "u=0, i"),
    ("upgrade-insecure-requests", "1"),
    ("user-agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36"),
    ("sec-ch-ua", r#""Chromium";v="158", "Not.A/Brand";v="24", "Google Chrome";v="158""#),
    ("sec-ch-ua-mobile", "?0"),
    ("sec-ch-ua-platform", r#""Windows""#),
    ("sec-fetch-dest", "document"),
    ("sec-fetch-mode", "navigate"),
    ("sec-fetch-site", "none"),
    ("sec-fetch-user", "?1"),
    ("cookie", "lfmjs=1; X-UA-Device-Type=desktop; X-UA-Country-Code=US; lpfrmo=0; lfmanon=0; not_first_visit=1"),
];

#[derive(Debug, Default, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Track {
    pub name: String,
    pub album: String,
    pub artist: String,
    pub track_url: Option<String>,
    pub artist_url: Option<String>,
    pub album_url: Option<String>,
    pub image_url: Option<String>,
    pub service_name: Option<String>,
    /// Início e fim em milissegundos desde 1970, para a barra de progresso.
    pub started_at: Option<u64>,
    pub ends_at: Option<u64>,
}

pub struct Scrobbler {
    agent: ureq::Agent,
    unusable_api_key: bool,
    metadata: HashMap<String, (Instant, Track)>,
}

fn text(value: &Value) -> Option<String> {
    value.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

/// Monta `base/a/b`, codificando cada segmento.
fn page(base: &str, segments: &[&str]) -> Option<String> {
    let mut url = Url::parse(base).ok()?;
    url.path_segments_mut().ok()?.pop_if_empty().extend(segments);
    Some(url.into())
}

pub fn profile_url(config: &Config) -> Option<String> {
    let base = match config.backend {
        Backend::Lastfm | Backend::WebScrobbler => LASTFM,
        _ => site(config),
    };
    if config.username.is_empty() {
        return None;
    }
    page(base, &["user", &config.username])
}

fn site(config: &Config) -> &str {
    match config.backend {
        Backend::ListenbrainzCompatible => &config.instance_base_url,
        _ => "https://listenbrainz.org",
    }
}

impl Scrobbler {
    pub fn new() -> Self {
        Self {
            agent: ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).build(),
            unusable_api_key: false,
            metadata: HashMap::new(),
        }
    }

    pub fn fetch(&mut self, config: &Config) -> Result<Option<Track>, String> {
        match config.backend {
            Backend::Lastfm => self.lastfm(config),
            // Tratado em main.rs: a extensão é que envia a música.
            Backend::WebScrobbler => Ok(None),
            _ => self.listenbrainz(config),
        }
    }

    fn get_json(&self, url: &str, query: &[(&str, &str)]) -> Result<Value, String> {
        let mut request = self.agent.get(url).set("User-Agent", USER_AGENT);
        for (key, value) in query {
            request = request.query(key, value);
        }
        // O erro do ureq inclui a URL, que pode conter a chave da API.
        match request.call() {
            Ok(response) => response.into_json().map_err(|e| e.to_string()),
            Err(ureq::Error::Status(code, _)) => Err(format!("HTTP {code}")),
            Err(ureq::Error::Transport(t)) => Err(format!("{}: {}", tr("falha de rede", "network error"), t.kind())),
        }
    }

    /// Mostra o que o Last.fm responde pela API e pela página, sem exibir a chave.
    pub fn diagnose(&self, config: &Config) -> String {
        let mut out = String::new();
        if config.api_key.is_empty() {
            out += "API: api_key vazia\n";
        } else {
            let hex = config.api_key.len() == 32 && config.api_key.bytes().all(|b| b.is_ascii_hexdigit());
            out += &format!("API: chave com {} caracteres (formato {})\n", config.api_key.len(), if hex { "ok" } else { "INESPERADO" });
            let result = self
                .agent
                .get("https://ws.audioscrobbler.com/2.0/")
                .set("User-Agent", USER_AGENT)
                .query("method", "user.getrecenttracks")
                .query("api_key", &config.api_key)
                .query("user", &config.username)
                .query("limit", "1")
                .query("format", "json")
                .call();
            let (status, body) = match result {
                Ok(r) => (r.status(), r.into_string().unwrap_or_default()),
                Err(ureq::Error::Status(code, r)) => (code, r.into_string().unwrap_or_default()),
                Err(ureq::Error::Transport(t)) => (0, t.kind().to_string()),
            };
            let body = body.replace(&config.api_key, "***");
            out += &format!("API: HTTP {status}\n{}\n", body.chars().take(1500).collect::<String>());
        }
        match self.lastfm_page(&config.username) {
            Ok(html) => {
                out += &format!(
                    "Página: {} bytes, lista: {}, marcada como tocando: {}\nResultado: {:?}\n\n--- HTML ---\n{}\n",
                    html.len(),
                    html.contains("chartlist"),
                    html.contains("now-scrobbling"),
                    parse_lastfm_html(&html),
                    html,
                );
            }
            Err(err) => out += &format!("Página: {err}\n"),
        }
        out
    }

    fn lastfm(&mut self, config: &Config) -> Result<Option<Track>, String> {
        if !config.api_key.is_empty() && !self.unusable_api_key {
            let request = self
                .agent
                .get("https://ws.audioscrobbler.com/2.0/")
                .set("User-Agent", USER_AGENT)
                .query("method", "user.getrecenttracks")
                .query("api_key", &config.api_key)
                .query("user", &config.username)
                .query("limit", "1")
                .query("format", "json");
            match request.call() {
                Ok(response) => {
                    let json: Value = response.into_json().map_err(|e| e.to_string())?;
                    return parse_lastfm(&json);
                }
                // 17 é histórico privado; outro 403 ou 429 é problema da chave.
                Err(ureq::Error::Status(code @ (403 | 429), response)) => {
                    let body: Value = response.into_json().unwrap_or_default();
                    if code == 403 && body["error"] == 17 {
                        return Err("o histórico deste usuário é privado".into());
                    }
                    eprintln!("Chave da API recusada (HTTP {code}: {}); lendo a página do perfil.", body["message"]);
                    self.unusable_api_key = true;
                }
                Err(ureq::Error::Status(code, _)) => return Err(format!("Last.fm: HTTP {code}")),
                Err(ureq::Error::Transport(t)) => return Err(format!("Last.fm: {}", t.kind())),
            }
        }
        self.scrape_lastfm(&config.username)
    }

    fn scrape_lastfm(&self, username: &str) -> Result<Option<Track>, String> {
        parse_lastfm_html(&self.lastfm_page(username)?)
    }

    fn lastfm_page(&self, username: &str) -> Result<String, String> {
        let valid = (2..=15).contains(&username.len())
            && username.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        if !valid {
            return Err("nome de usuário do Last.fm inválido".into());
        }
        // Os mesmos cabeçalhos do native.ts. O anti-spam responde 600 ou 503 em
        // parte das vezes, então vale tentar de novo.
        let url = format!("{LASTFM}/user/{username}/partial/recenttracks");
        let mut attempt = 1;
        let html = loop {
            let mut request = self.agent.get(&url);
            for (key, value) in BROWSER_HEADERS {
                request = request.set(key, value);
            }
            match request.call() {
                Ok(response) => break response.into_string().map_err(|e| e.to_string())?,
                Err(ureq::Error::Status(503 | 600, _)) if attempt < 4 => {
                    attempt += 1;
                    std::thread::sleep(Duration::from_secs(2));
                }
                Err(ureq::Error::Status(code, _)) => {
                    return Err(format!("o anti-spam do Last.fm recusou (HTTP {code})"))
                }
                Err(ureq::Error::Transport(t)) => return Err(format!("página do Last.fm: {}", t.kind())),
            }
        };
        Ok(html)
    }

    fn listenbrainz(&mut self, config: &Config) -> Result<Option<Track>, String> {
        let api = match config.backend {
            Backend::ListenbrainzCompatible => config.instance_api_url.as_str(),
            _ => "https://api.listenbrainz.org",
        };
        let url = page(api, &["1", "user", &config.username, "playing-now"])
            .ok_or("URL da API inválida")?;
        let json = self.get_json(&url, &[])?;
        let listen = &json["payload"]["listens"][0];
        let meta = &listen["track_metadata"];
        if listen["playing_now"] != true || meta.is_null() {
            return Ok(None);
        }

        let info = &meta["additional_info"];
        let name = text(&meta["track_name"]).unwrap_or_else(|| "Unknown".into());
        let artist = text(&meta["artist_name"]).unwrap_or_else(|| "Unknown".into());
        let release = text(&meta["release_name"]);

        let key = format!("{name}\0{artist}\0{release:?}\0{info}");
        self.metadata.retain(|_, (at, _)| at.elapsed() < CACHE_TTL);
        let extra = match self.metadata.get(&key) {
            Some((_, cached)) => cached.clone(),
            None => {
                match self.lookup(config, info, &name, &artist, release.as_deref()) {
                    Ok(found) => {
                        self.metadata.insert(key, (Instant::now(), found.clone()));
                        found
                    }
                    // Sem MusicBrainz a música ainda aparece, só sem capa e links.
                    Err(err) => {
                        eprintln!("MusicBrainz: {err}");
                        Track::default()
                    }
                }
            }
        };

        Ok(Some(Track {
            album: release.unwrap_or(extra.album.clone()),
            name,
            artist,
            service_name: text(&info["music_service_name"]).or_else(|| text(&info["submission_client"])),
            ..extra
        }))
    }

    fn cover(&self, kind: &str, mbid: &str) -> Option<String> {
        let json = self
            .get_json(&format!("https://coverartarchive.org/{kind}/{mbid}"), &[])
            .ok()?;
        text(&json["images"][0]["thumbnails"]["large"])
    }

    fn lookup(
        &self,
        config: &Config,
        info: &Value,
        name: &str,
        artist: &str,
        release: Option<&str>,
    ) -> Result<Track, String> {
        let base = site(config);
        let origin = info["origin_url"].as_str();
        let mut recording = text(&info["recording_mbid"]);
        let mut release_id = text(&info["release_mbid"]);
        let mut group_id = text(&info["release_group_mbid"]);
        let mut artist_id = text(&info["artist_mbids"][0]);
        let mut album = String::new();

        // Sem MBID, busca no MusicBrainz por ISRC e depois por nome.
        if recording.is_none() {
            let quote = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
            let mut by_name = format!("artist:\"{}\" AND recording:\"{}\"", quote(artist), quote(name));
            if let Some(release) = release {
                by_name += &format!(" AND release:\"{}\"", quote(release));
            }
            let by_isrc = info["isrc"].as_str().map(|isrc| format!("isrc:{isrc}"));
            for query in by_isrc.into_iter().chain([by_name]) {
                let json = self.get_json(
                    "https://musicbrainz.org/ws/2/recording/",
                    &[("fmt", "json"), ("limit", "1"), ("query", &query)],
                )?;
                let found = &json["recordings"][0];
                if found.is_null() {
                    continue;
                }
                let releases = found["releases"].as_array().map(Vec::as_slice).unwrap_or_default();
                let chosen = releases
                    .iter()
                    .find(|r| r["title"].as_str() == release)
                    .or_else(|| releases.first())
                    .unwrap_or(&Value::Null);
                recording = text(&found["id"]);
                release_id = text(&chosen["id"]);
                group_id = text(&chosen["release-group"]["id"]);
                artist_id = text(&found["artist-credit"][0]["artist"]["id"]);
                album = text(&chosen["title"]).unwrap_or_default();
                break;
            }
        }

        let image_url = release_id
            .as_deref()
            .and_then(|id| self.cover("release", id))
            .or_else(|| group_id.as_deref().and_then(|id| self.cover("release-group", id)))
            .or_else(|| origin.and_then(youtube_thumbnail));

        Ok(Track {
            album,
            image_url,
            track_url: recording.and_then(|id| page(base, &["track", &id])),
            album_url: release_id
                .and_then(|id| page(base, &["release", &id]))
                .or_else(|| group_id.and_then(|id| page(base, &["release-group", &id]))),
            artist_url: artist_id.and_then(|id| page(base, &["artist", &id])),
            ..Track::default()
        })
    }
}

fn parse_lastfm(json: &Value) -> Result<Option<Track>, String> {
    if !json["error"].is_null() {
        return Err(format!("Last.fm: {} {}", json["error"], json["message"]));
    }
    let tracks = &json["recenttracks"]["track"];
    // A API devolve um objeto em vez de lista quando há um item só.
    let track = if tracks.is_array() { &tracks[0] } else { tracks };
    if track["@attr"]["nowplaying"] != "true" {
        return Ok(None);
    }
    let artist = text(&track["artist"]["#text"]);
    let album = text(&track["album"]["#text"]);
    let image_url = track["image"]
        .as_array()
        .and_then(|images| images.iter().find(|i| i["size"] == "large"))
        .and_then(|i| text(&i["#text"]));
    Ok(Some(Track {
        name: text(&track["name"]).unwrap_or_else(|| "Unknown".into()),
        track_url: text(&track["url"]),
        artist_url: artist.as_deref().and_then(|a| page(LASTFM, &["music", a])),
        album_url: artist
            .as_deref()
            .zip(album.as_deref())
            .and_then(|(a, b)| page(LASTFM, &["music", a, b])),
        artist: artist.unwrap_or_else(|| "Unknown".into()),
        album: album.unwrap_or_default(),
        image_url,
        ..Track::default()
    }))
}

fn parse_lastfm_html(html: &str) -> Result<Option<Track>, String> {
    let selector = |s: &str| Selector::parse(s).expect("seletor fixo válido");
    let dom = Html::parse_fragment(&format!("<table>{html}</table>"));
    // Perfil privado devolve a página inteira, só com as mais tocadas.
    if dom.select(&selector(".join-cta--private")).next().is_some() {
        return Err("seu histórico recente está privado; desative em https://www.last.fm/settings/privacy".into());
    }
    // Sem a lista, a resposta é a página anti-spam e não "nada tocando".
    if dom.select(&selector(".chartlist")).next().is_none() {
        return Err("o Last.fm não devolveu a lista de músicas".into());
    }
    let Some(row) = dom.select(&selector(".chartlist-row--now-scrobbling")).next() else {
        return Ok(None);
    };
    let find = |s: &str| -> Result<ElementRef, String> {
        row.select(&selector(s))
            .next()
            .ok_or_else(|| format!("layout do Last.fm mudou: faltou {s}"))
    };
    let attr = |element: ElementRef, name: &str| element.value().attr(name).unwrap_or_default().to_owned();
    let absolute = |href: String| Url::parse(LASTFM).ok()?.join(&href).ok().map(String::from);

    let cover = find(".cover-art")?;
    let image = find(".cover-art img")?;
    let artist = find(".chartlist-artist a")?;
    let name = find(".chartlist-name a")?;

    // Pede a capa de 174px; tamanhos maiores podem estourar o tempo do Discord.
    let image_url = Url::parse(&attr(image, "src")).ok().map(|mut url| {
        if let Some(file) = url.path().rsplit('/').next().filter(|f| !f.is_empty()).map(str::to_owned) {
            url.set_path(&format!("/i/u/174s/{file}"));
        }
        url.into()
    });

    Ok(Some(Track {
        name: attr(name, "title"),
        album: attr(image, "alt"),
        artist: attr(artist, "title"),
        track_url: absolute(attr(name, "href")),
        artist_url: absolute(attr(artist, "href")),
        album_url: absolute(attr(cover, "href")),
        image_url,
        ..Track::default()
    }))
}

pub fn youtube_thumbnail(origin: &str) -> Option<String> {
    let url = Url::parse(origin).ok()?;
    let host = url.host_str()?.trim_start_matches("www.").trim_start_matches("m.");
    let mut path = url.path_segments()?;
    let id = match (host, path.next()?) {
        ("youtu.be", id) => id.to_owned(),
        ("youtube.com" | "youtube-nocookie.com", "watch") => {
            url.query_pairs().find(|(k, _)| k == "v")?.1.into_owned()
        }
        ("youtube.com" | "youtube-nocookie.com", "embed" | "live" | "v") => path.next()?.to_owned(),
        _ => return None,
    };
    let valid = !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    valid.then(|| format!("https://i.ytimg.com/vi/{id}/maxresdefault.jpg"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn api_do_lastfm() {
        let playing = json!({"recenttracks":{"track":[{
            "name":"Song","url":"https://www.last.fm/music/A/_/Song",
            "artist":{"#text":"AC/DC"},"album":{"#text":"Album"},
            "image":[{"size":"large","#text":"https://img/x.png"}],
            "@attr":{"nowplaying":"true"}}]}});
        let track = parse_lastfm(&playing).unwrap().unwrap();
        assert_eq!(track.artist_url.as_deref(), Some("https://www.last.fm/music/AC%2FDC"));
        assert_eq!(track.image_url.as_deref(), Some("https://img/x.png"));
        let old = json!({"recenttracks":{"track":[{"name":"Song"}]}});
        assert_eq!(parse_lastfm(&old).unwrap(), None);
    }

    #[test]
    fn pagina_do_lastfm() {
        let html = r#"<table class="chartlist"><tbody><tr class="chartlist-row chartlist-row--now-scrobbling">
            <td><a class="cover-art" href="/music/A/B"><img src="https://lastfm.freetls.fastly.net/i/u/64s/abc.jpg" alt="B"></a></td>
            <td class="chartlist-name"><a href="/music/A/_/S" title="S">S</a></td>
            <td class="chartlist-artist"><a href="/music/A" title="A">A</a></td></tr></tbody></table>"#;
        let track = parse_lastfm_html(html).unwrap().unwrap();
        assert_eq!((track.name.as_str(), track.artist.as_str(), track.album.as_str()), ("S", "A", "B"));
        assert_eq!(track.image_url.as_deref(), Some("https://lastfm.freetls.fastly.net/i/u/174s/abc.jpg"));
        assert_eq!(parse_lastfm_html(r#"<table class="chartlist"></table>"#).unwrap(), None);
        assert!(parse_lastfm_html("<h1>503</h1>").is_err());
        let private = r#"<div class="join-cta join-cta--private"></div><table class="chartlist"></table>"#;
        assert!(parse_lastfm_html(private).unwrap_err().contains("privado"));
    }

    #[test]
    fn miniatura_do_youtube() {
        for url in ["https://youtu.be/dQw4", "https://www.youtube.com/watch?v=dQw4&t=1"] {
            assert_eq!(youtube_thumbnail(url).as_deref(), Some("https://i.ytimg.com/vi/dQw4/maxresdefault.jpg"));
        }
        assert_eq!(youtube_thumbnail("https://example.com/watch?v=x"), None);
    }
}
