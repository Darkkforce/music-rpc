use crate::lang::{self, tr, Language};
use serde::Deserialize;

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Backend {
    #[default]
    Lastfm,
    Listenbrainz,
    ListenbrainzCompatible,
    #[serde(rename = "webscrobbler")]
    WebScrobbler,
}

#[derive(Deserialize, Clone, Copy, Default, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum NameFormat {
    #[default]
    StatusName,
    ServiceName,
    ArtistFirst,
    SongFirst,
    Artist,
    Song,
    Album,
}

#[derive(Deserialize, Clone, Copy, Default, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum StatusDisplay {
    Off,
    #[default]
    Artist,
    Track,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub application_id: String,
    pub backend: Backend,
    pub username: String,
    pub api_key: String,
    pub instance_base_url: String,
    pub instance_api_url: String,
    pub share_username: bool,
    pub clickable_links: bool,
    pub hide_when_spotify_open: bool,
    pub status_name: String,
    pub status_display: StatusDisplay,
    pub name_format: NameFormat,
    pub listening_status: bool,
    pub show_album_cover: bool,
    pub fallback_image: String,
    pub logo_image: String,
    pub webhook_port: u16,
    pub language: Language,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            application_id: String::new(),
            backend: Backend::default(),
            username: String::new(),
            api_key: String::new(),
            instance_base_url: String::new(),
            instance_api_url: String::new(),
            share_username: false,
            clickable_links: true,
            hide_when_spotify_open: false,
            status_name: "some music".into(),
            status_display: StatusDisplay::default(),
            name_format: NameFormat::default(),
            listening_status: true,
            show_album_cover: true,
            fallback_image: String::new(),
            logo_image: String::new(),
            webhook_port: 5757,
            language: Language::default(),
        }
    }
}

impl Config {
    pub fn parse(text: &str, needs_user: bool) -> Result<Self, String> {
        // O Bloco de Notas pode salvar o arquivo com BOM.
        let mut config: Self =
            toml::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        lang::set(config.language);
        for field in [
            &mut config.application_id,
            &mut config.username,
            &mut config.api_key,
        ] {
            *field = field.trim().to_owned();
        }
        for field in [&mut config.instance_base_url, &mut config.instance_api_url] {
            *field = field.trim().trim_end_matches('/').to_owned();
        }
        if config.application_id.is_empty() || !config.application_id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(tr("preencha application_id com o ID numérico do seu aplicativo", "set application_id to your application's numeric ID").into());
        }
        if needs_user && config.username.is_empty() && config.backend != Backend::WebScrobbler {
            return Err(tr("preencha username", "set username").into());
        }
        if config.backend == Backend::ListenbrainzCompatible
            && (config.instance_base_url.is_empty() || config.instance_api_url.is_empty())
        {
            return Err(tr("listenbrainz-compatible exige instance_base_url e instance_api_url", "listenbrainz-compatible requires instance_base_url and instance_api_url").into());
        }
        Ok(config)
    }
}
