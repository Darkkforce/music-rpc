//! Confere no controle de mídia do Windows se o navegador ainda está tocando.
//! A extensão não avisa quando a aba é fechada, mas o Windows percebe.

use crate::scrobbler::Track;
use std::time::{Duration, Instant};

/// Trocas de faixa e saltos fazem a sessão sumir por um instante.
const GRACE: Duration = Duration::from_secs(5);

/// Título de cada mídia de navegador que está tocando. `None`: não deu para consultar.
#[cfg(windows)]
pub fn playing_titles() -> Option<Vec<String>> {
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    const BROWSERS: [&str; 6] = ["brave", "chrome", "msedge", "firefox", "opera", "vivaldi"];

    let sessions = Manager::RequestAsync().ok()?.get().ok()?.GetSessions().ok()?;
    let mut titles = Vec::new();
    for session in sessions {
        let app = session.SourceAppUserModelId().ok()?.to_string().to_lowercase();
        // O Firefox se identifica por um código em vez do nome.
        let browser = BROWSERS.iter().any(|b| app.contains(b)) || app == "308046b0af4a39cb";
        if !browser || session.GetPlaybackInfo().ok()?.PlaybackStatus().ok()? != Status::Playing {
            continue;
        }
        let media = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
        titles.push(media.Title().ok()?.to_string());
    }
    Some(titles)
}

#[cfg(not(windows))]
pub fn playing_titles() -> Option<Vec<String>> {
    None
}

#[derive(Default)]
pub struct Guard {
    song: Option<(String, String)>,
    /// Título que o Windows mostrava enquanto esta música tocava.
    pub anchor: Option<String>,
    missing: Option<Instant>,
}

impl Guard {
    /// `saved` e `restored` valem para uma música recuperada do arquivo, que
    /// só aparece depois que o Windows confirma que ela ainda toca.
    pub fn alive(
        &mut self,
        track: &Track,
        saved: Option<&str>,
        restored: bool,
        titles: Option<&[String]>,
        now: Instant,
    ) -> bool {
        let song = (track.name.clone(), track.artist.clone());
        if self.song.as_ref() != Some(&song) {
            *self = Self { song: Some(song), anchor: saved.map(str::to_owned), missing: None };
        }
        // Sem acesso ao Windows, vale o comportamento antigo: expirar pela duração.
        let Some(titles) = titles else {
            return true;
        };
        let name = track.name.to_lowercase();
        let found = titles
            .iter()
            .find(|t| t.to_lowercase().contains(&name))
            .or_else(|| titles.iter().find(|t| Some(t.as_str()) == self.anchor.as_deref()))
            // Título diferente do nome da música: só dá para confiar se há uma mídia só.
            .or_else(|| (self.anchor.is_none() && !restored && titles.len() == 1).then(|| &titles[0]));
        if let Some(title) = found {
            self.anchor = Some(title.clone());
            self.missing = None;
            return true;
        }
        if restored {
            return false;
        }
        // Nunca confirmada (site que não informa o Windows): não interfere.
        self.anchor.is_none() || now.duration_since(*self.missing.get_or_insert(now)) < GRACE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn aba_fechada_apaga_o_status() {
        let track = Track { name: "Song".into(), artist: "A".into(), ..Track::default() };
        let mut guard = Guard::default();
        let now = Instant::now();
        let later = now + GRACE;
        assert!(guard.alive(&track, None, false, Some(&titles(&["A - Song (Official)"])), now));
        // Fechou a aba: resta outra mídia, depois de uma folga o status some.
        assert!(guard.alive(&track, None, false, Some(&titles(&["outro vídeo"])), now));
        assert!(!guard.alive(&track, None, false, Some(&titles(&["outro vídeo"])), later));
        // Volta sozinho, por exemplo depois de um anúncio.
        assert!(guard.alive(&track, None, false, Some(&titles(&["A - Song (Official)"])), later));
    }

    #[test]
    fn sem_confirmacao_nao_interfere_exceto_se_recuperada() {
        let track = Track { name: "Song".into(), ..Track::default() };
        let now = Instant::now();
        assert!(Guard::default().alive(&track, None, false, Some(&[]), now));
        assert!(Guard::default().alive(&track, None, false, None, now));
        assert!(!Guard::default().alive(&track, None, true, Some(&titles(&["outro"])), now));
        assert!(Guard::default().alive(&track, Some("título"), true, Some(&titles(&["título"])), now));
    }
}
