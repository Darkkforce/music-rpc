//! Port do `getActivity` do index.tsx para o formato do RPC.

use crate::config::{Backend, Config, NameFormat, StatusDisplay};
use crate::scrobbler::{profile_url, Track};
use serde_json::{json, Map, Value};

const LASTFM_PLACEHOLDER: &str = "2a96cbd8b46e442fc41c2b86b821562f";

/// O Discord exige de 2 a 128 caracteres nos textos.
fn fit(text: &str) -> String {
    let mut out: String = text.chars().take(128).collect();
    while out.chars().count() < 2 {
        out.push('\u{2800}');
    }
    out
}

fn put(map: &mut Map<String, Value>, key: &str, value: Option<String>) {
    // URLs acima de 256 caracteres fazem o Discord recusar a atividade inteira.
    if let Some(value) = value.filter(|v| !v.is_empty() && v.len() <= 256) {
        map.insert(key.into(), value.into());
    }
}

fn name(config: &Config, track: &Track) -> String {
    let custom = || {
        config
            .status_name
            .replace("{artist}", &track.artist)
            .replace("{album}", &track.album)
            .replace("{title}", &track.name)
    };
    match config.name_format {
        NameFormat::StatusName => custom(),
        NameFormat::ServiceName => track.service_name.clone().unwrap_or_else(custom),
        NameFormat::ArtistFirst => format!("{} - {}", track.artist, track.name),
        NameFormat::SongFirst => format!("{} - {}", track.name, track.artist),
        NameFormat::Artist => track.artist.clone(),
        NameFormat::Song => track.name.clone(),
        NameFormat::Album if !track.album.is_empty() => track.album.clone(),
        NameFormat::Album => custom(),
    }
}

pub fn build(config: &Config, track: &Track) -> Value {
    let cover = track
        .image_url
        .clone()
        .filter(|url| config.show_album_cover && !url.contains(LASTFM_PLACEHOLDER));
    let has_cover = cover.is_some();

    let mut assets = Map::new();
    put(&mut assets, "large_image", cover.or_else(|| Some(config.fallback_image.clone())));
    if !assets.is_empty() {
        if !track.album.is_empty() {
            assets.insert("large_text".into(), fit(&track.album).into());
            if config.clickable_links {
                put(&mut assets, "large_url", track.album_url.clone());
            }
        }
        if has_cover && !config.logo_image.is_empty() {
            put(&mut assets, "small_image", Some(config.logo_image.clone()));
            let service = match config.backend {
                Backend::Lastfm => "lastfm",
                Backend::WebScrobbler => track.service_name.as_deref().unwrap_or("Web Scrobbler"),
                _ => "listenbrainz",
            };
            assets.insert("small_text".into(), fit(service).into());
        }
    }

    let mut activity = Map::new();
    activity.insert("name".into(), fit(&name(config, track)).into());
    activity.insert("type".into(), if config.listening_status { 2 } else { 0 }.into());
    activity.insert("details".into(), fit(&track.name).into());
    activity.insert("state".into(), fit(&track.artist).into());
    let display = match config.status_display {
        StatusDisplay::Off => 0,
        StatusDisplay::Artist => 1,
        StatusDisplay::Track => 2,
    };
    activity.insert("status_display_type".into(), display.into());
    activity.insert("instance".into(), true.into());
    // Com início e fim, o Discord desenha a barra; só com o início, o tempo decorrido.
    if let Some(start) = track.started_at {
        let mut timestamps = json!({ "start": start });
        if let Some(end) = track.ends_at {
            timestamps["end"] = end.into();
        }
        activity.insert("timestamps".into(), timestamps);
    }
    if config.clickable_links {
        put(&mut activity, "details_url", track.track_url.clone());
        put(&mut activity, "state_url", track.artist_url.clone());
    }
    if !assets.is_empty() {
        activity.insert("assets".into(), assets.into());
    }
    if config.share_username {
        if let Some(url) = profile_url(config) {
            let service = if matches!(config.backend, Backend::Lastfm | Backend::WebScrobbler) { "Last.FM" } else { "ListenBrainz" };
            activity.insert("buttons".into(), json!([{ "label": format!("{service} Profile"), "url": url }]));
        }
    }
    activity.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(extra: &str) -> Config {
        Config::parse(&format!("application_id = \"1\"\nusername = \"ana\"\n{extra}"), true).unwrap()
    }

    #[test]
    fn atividade_completa_e_reserva() {
        let mut track = Track {
            name: "S".into(),
            artist: "Artista".into(),
            album: "Álbum".into(),
            image_url: Some("https://img/a.jpg".into()),
            ..Track::default()
        };
        let config = config("share_username = true\nname_format = \"song-first\"");
        let activity = build(&config, &track);
        assert_eq!(activity["name"], "S - Artista");
        assert_eq!(activity["details"].as_str().unwrap().chars().count(), 2);
        assert_eq!(activity["assets"]["large_image"], "https://img/a.jpg");
        assert_eq!(activity["buttons"][0]["url"], "https://www.last.fm/user/ana");

        track.image_url = Some(format!("https://img/{LASTFM_PLACEHOLDER}.png"));
        assert!(build(&config, &track).get("assets").is_none());
    }

    #[test]
    fn config_invalida() {
        assert!(Config::parse("username = \"ana\"", true).is_err());
        assert!(Config::parse("application_id = \"1\"\nusername = \"a\"\nerro_de_digitacao = 1", true).is_err());
    }
}
