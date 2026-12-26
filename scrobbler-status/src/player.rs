// SPDX-License-Identifier: EUPL-1.2
//! What should be on the Discord status. No host calls, so plain `cargo test` covers it.
//! Payload: https://github.com/web-scrobbler/web-scrobbler/wiki/Webhook-API
//! Activity: https://docs.discord.com/developers/topics/rpc#setactivity

use std::collections::{BTreeMap, VecDeque};

use serde_json::{Map, Value, json};

use crate::links::{self, Links, Page};

/// Slack after the predicted end of a track.
pub const GRACE_MS: u64 = 15_000;
/// Cap for a track with no duration that Windows never reported.
pub const UNKNOWN_MS: u64 = 600_000;
/// How long a bound media session must be missing before the tab counts as closed. Long enough
/// for the next track's webhook to arrive first.
pub const GONE_MS: u64 = 10_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
   pub title:    String,
   /// The title as the page had it, which is what Windows tends to report.
   pub parsed:   String,
   pub artist:   String,
   pub album:    Option<String>,
   pub art:      Option<String>,
   pub duration: Option<u64>,
   pub position: Option<u64>,
   pub links:    Links,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
   Playing(Track),
   Paused,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
   pub event: Event,
   pub tab:   Option<i64>,
   pub sent:  Option<u64>,
}

/// `None` for events that don't change the status (`scrobble`, `loved`) and for bad bodies.
#[must_use]
pub fn parse(body: &str) -> Option<Notice> {
   let root: Value = serde_json::from_str(body).ok()?;
   let name = root.get("eventName")?.as_str()?;
   let song = root.get("data")?.get("song")?;
   let (processed, parsed) = (&song["processed"], &song["parsed"]);
   let text = |v: &Value| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
   let pick = |key: &str| text(&processed[key]).or_else(|| text(&parsed[key]));
   let millis = |v: &Value| {
      v.as_f64()
         .filter(|s| s.is_finite() && *s >= 0.0 && *s < 1e7)
         .map(|s| (s * 1000.0) as u64)
   };
   let event = match name {
      "paused" => Event::Paused,
      "nowplaying" | "resumedplaying" => {
         // A `paused` event is what removes the status.
         if parsed["isPlaying"].as_bool() == Some(false) {
            return None;
         }
         let title = pick("track")?;
         // Only the metadata's Last.fm addresses; `originUrl` is where the music plays.
         let page = |key: &str, page| {
            text(&song["metadata"][key]).and_then(|url| links::lastfm(&url, page))
         };
         Event::Playing(Track {
            parsed:   text(&parsed["track"]).unwrap_or_else(|| title.clone()),
            title,
            artist:   pick("artist")?,
            album:    pick("album"),
            art:      text(&song["metadata"]["trackArtUrl"])
               .or_else(|| text(&parsed["trackArt"]))
               .filter(|url| url.starts_with("https://") && url.len() <= 256),
            duration: millis(&parsed["duration"])
               .or_else(|| millis(&processed["duration"]))
               .filter(|&d| d > 0),
            position: millis(&parsed["currentTime"]),
            links:    Links {
               track:  page("trackUrl", Page::Track),
               artist: page("artistUrl", Page::Artist),
               album:  page("albumUrl", Page::Album),
            },
         })
      },
      _ => return None,
   };
   Some(Notice {
      event,
      tab: song["controllerTabId"].as_i64(),
      sent: root["time"].as_u64(),
   })
}

struct Now {
   track:         Track,
   tab:           Option<i64>,
   since:         u64,
   expires:       Option<u64>,
   /// Windows has reported a media session with this title.
   bound:         bool,
   missing_since: Option<u64>,
   hidden:        bool,
}

#[derive(Default)]
pub struct Player {
   now:  Option<Now>,
   /// Newest `time` seen per tab: requests may arrive out of order.
   sent: BTreeMap<i64, u64>,
}

fn plain(text: &str) -> String {
   text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn same_title(session: &str, track: &Track) -> bool {
   let session = plain(session);
   [&track.title, &track.parsed].into_iter().map(|t| plain(t)).any(|title| {
      title.chars().count() >= 2
         && (session.contains(&title) || (session.chars().count() >= 4 && title.contains(&session)))
   })
}

/// Discord takes 2 to 128 characters.
fn fit(text: &str) -> String {
   let mut out: String = text.chars().take(128).collect();
   while out.chars().count() < 2 {
      out.push('\u{200b}');
   }
   out
}

impl Player {
   pub fn apply(&mut self, notice: Notice, now: u64) {
      if let (Some(tab), Some(sent)) = (notice.tab, notice.sent) {
         if self.sent.get(&tab).is_some_and(|&last| sent < last) {
            return;
         }
         if self.sent.len() >= 256 {
            self.sent.clear();
         }
         self.sent.insert(tab, sent);
      }
      match notice.event {
         Event::Paused => {
            let ours = self.now.as_ref().is_some_and(|playing| {
               playing.tab.is_none() || notice.tab.is_none() || playing.tab == notice.tab
            });
            if ours {
               self.now = None;
            }
         },
         Event::Playing(track) => {
            let expires = track
               .duration
               .map(|d| now + d.saturating_sub(track.position.unwrap_or(0)) + GRACE_MS);
            self.now = Some(Now {
               track,
               tab: notice.tab,
               since: now,
               expires,
               bound: false,
               missing_since: None,
               hidden: false,
            });
         },
      }
   }

   /// A fresh list of the titles of Windows' media sessions.
   pub fn media(&mut self, titles: &[String], now: u64) {
      let Some(playing) = self.now.as_mut() else {
         return;
      };
      if titles.iter().any(|title| same_title(title, &playing.track)) {
         playing.bound = true;
         playing.missing_since = None;
         playing.hidden = false;
      } else if playing.bound {
         let since = *playing.missing_since.get_or_insert(now);
         playing.hidden = now.saturating_sub(since) >= GONE_MS;
      }
   }

   pub fn tick(&mut self, now: u64) {
      let over = self.now.as_ref().is_some_and(|playing| {
         playing.expires.map_or_else(
            || !playing.bound && now.saturating_sub(playing.since) >= UNKNOWN_MS,
            |at| now >= at,
         )
      });
      if over {
         self.now = None;
      }
   }

   #[must_use]
   pub fn playing(&self) -> Option<&Track> {
      self.now.as_ref().filter(|p| !p.hidden).map(|p| &p.track)
   }

   /// The `activity` of `SET_ACTIVITY`, or `None` to clear it.
   #[must_use]
   pub fn activity(&self) -> Option<Value> {
      let playing = self.now.as_ref().filter(|p| !p.hidden)?;
      Some(compose(&playing.track, playing.since))
   }
}

/// The activity for `track`, reported as playing at `since`.
#[must_use]
pub fn compose(track: &Track, since: u64) -> Value {
   // With no cover there is nothing to hang the album text on, so it joins the artist.
   let state = match (&track.art, &track.album) {
      (None, Some(album)) => format!("{} · {album}", track.artist),
      _ => track.artist.clone(),
   };
   let mut activity = json!({
      "type": 2,
      "status_display_type": 1,
      "details": fit(&track.title),
      "state": fit(&state),
   });
   if let Some(art) = &track.art {
      let mut assets = Map::new();
      assets.insert("large_image".into(), json!(art));
      if let Some(album) = &track.album {
         assets.insert("large_text".into(), json!(fit(album)));
      }
      activity["assets"] = assets.into();
   }
   // A resume without a position would show a wrong time, so it shows none.
   if let Some(position) = track.position {
      let start = since.saturating_sub(position);
      activity["timestamps"] = json!({ "start": start / 1000 });
      if let Some(duration) = track.duration {
         activity["timestamps"]["end"] = json!((start + duration) / 1000);
      }
   }
   activity
}

/// Discord takes 5 activity updates per 20 seconds.
#[derive(Default)]
pub struct Limiter(VecDeque<u64>);

impl Limiter {
   pub fn allow(&mut self, now: u64) -> bool {
      while self.0.front().is_some_and(|&at| now.saturating_sub(at) >= 20_000) {
         self.0.pop_front();
      }
      let free = self.0.len() < 5;
      if free {
         self.0.push_back(now);
      }
      free
   }
}

#[cfg(test)]
mod tests {
   use super::*;

   fn body(event: &str, tab: i64, time: u64, duration: Value) -> String {
      json!({"eventName": event, "time": time, "data": {"song": {
         "parsed": {"track": "Stand By Me", "artist": "Ben", "duration": duration,
                    "currentTime": 2, "isPlaying": event != "paused"},
         "processed": {"album": "Gold"},
         "metadata": {"trackArtUrl": "https://example.com/a.jpg"},
         "controllerTabId": tab}}})
      .to_string()
   }

   fn started(duration: Value) -> Player {
      let mut player = Player::default();
      player.apply(parse(&body("nowplaying", 1, 10, duration)).unwrap(), 100_000);
      player
   }

   #[test]
   fn shows_track_cover_and_time() {
      let activity = started(json!(200)).activity().unwrap();
      assert_eq!(activity["details"], "Stand By Me");
      assert_eq!(activity["state"], "Ben");
      assert_eq!(activity["assets"]["large_text"], "Gold");
      assert_eq!(activity["timestamps"], json!({"start": 98, "end": 298}));
   }

   #[test]
   fn album_cover_wins_over_the_site_image() {
      let event = body("nowplaying", 1, 10, json!(200))
         .replace("\"isPlaying\"", "\"trackArt\":\"https://example.com/wide.jpg\",\"isPlaying\"");
      let mut player = Player::default();
      player.apply(parse(&event).unwrap(), 100_000);
      let activity = player.activity().unwrap();
      assert_eq!(activity["assets"]["large_image"], "https://example.com/a.jpg");
   }

   #[test]
   fn pause_from_the_same_tab_only() {
      let mut player = started(json!(200));
      player.apply(parse(&body("paused", 2, 20, json!(200))).unwrap(), 101_000);
      assert!(player.activity().is_some());
      player.apply(parse(&body("paused", 1, 20, json!(200))).unwrap(), 101_000);
      assert!(player.activity().is_none());
   }

   #[test]
   fn late_request_is_ignored() {
      let mut player = started(json!(200));
      player.apply(parse(&body("paused", 1, 9, json!(200))).unwrap(), 101_000);
      assert!(player.activity().is_some());
   }

   #[test]
   fn expires_after_duration_and_grace() {
      let mut player = started(json!(200));
      player.tick(100_000 + 198_000 + GRACE_MS - 1);
      assert!(player.activity().is_some());
      player.tick(100_000 + 198_000 + GRACE_MS);
      assert!(player.activity().is_none());
   }

   #[test]
   fn no_duration_is_capped_unless_windows_sees_it() {
      let mut alone = started(Value::Null);
      alone.tick(100_000 + UNKNOWN_MS);
      assert!(alone.activity().is_none());
      let mut seen = started(Value::Null);
      seen.media(&["Stand by me - YouTube".into()], 101_000);
      seen.tick(100_000 + UNKNOWN_MS);
      assert!(seen.activity().is_some());
   }

   #[test]
   fn closed_tab_hides_and_return_restores() {
      let mut player = started(json!(200));
      player.media(&["Stand By Me".into()], 101_000);
      player.media(&[], 103_000);
      assert!(player.activity().is_some());
      player.media(&[], 103_000 + GONE_MS);
      assert!(player.activity().is_none());
      player.media(&["Stand By Me".into()], 120_000);
      assert!(player.activity().is_some());
   }

   #[test]
   fn never_seen_by_windows_is_not_removed_early() {
      let mut player = started(json!(200));
      player.media(&[], 101_000);
      player.media(&[], 101_000 + GONE_MS);
      assert!(player.activity().is_some());
   }

   #[test]
   fn ignores_scrobble_and_garbage() {
      assert!(parse(&body("scrobble", 1, 1, json!(1))).is_none());
      assert!(parse("not json").is_none());
   }

   #[test]
   fn five_per_twenty_seconds() {
      let mut limiter = Limiter::default();
      assert!((0..5).all(|i| limiter.allow(i)));
      assert!(!limiter.allow(19_999));
      assert!(limiter.allow(20_000));
   }

   fn linked(metadata: Value) -> Links {
      let raw = json!({"eventName": "nowplaying", "data": {"song": {
         "parsed": {"track": "Stand By Me", "artist": "Ben", "isPlaying": true,
                    "originUrl": "https://youtu.be/1pYg6pWwELg"},
         "processed": {}, "metadata": metadata}}})
      .to_string();
      match parse(&raw).unwrap().event {
         Event::Playing(track) => track.links,
         Event::Paused => unreachable!(),
      }
   }

   #[test]
   fn links_come_from_the_lastfm_addresses_in_the_metadata() {
      let links = linked(json!({
         "trackUrl": "https://www.last.fm/music/Ben/_/Stand+By+Me",
         "artistUrl": "https://www.last.fm/music/Ben",
         "albumUrl": "https://www.last.fm/music/Ben/Gold"}));
      assert_eq!(links.track.as_deref(), Some("https://www.last.fm/music/Ben/_/Stand+By+Me"));
      assert_eq!(links.artist.as_deref(), Some("https://www.last.fm/music/Ben"));
      assert_eq!(links.album.as_deref(), Some("https://www.last.fm/music/Ben/Gold"));
   }

   #[test]
   fn where_the_music_plays_is_never_linked() {
      // No metadata address: the names and `originUrl` are not used.
      assert_eq!(linked(json!({})), Links::default());
      assert_eq!(
         linked(json!({"trackUrl": "https://youtu.be/1pYg6pWwELg",
                       "artistUrl": "https://open.spotify.com/artist/x"})),
         Links::default()
      );
   }
}
