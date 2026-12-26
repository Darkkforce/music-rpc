// SPDX-License-Identifier: EUPL-1.2
//! The sources asked over HTTP, and the profile button. No host calls, so plain `cargo test` covers it.
//! ListenBrainz: https://listenbrainz.readthedocs.io/en/latest/users/json.html
//! Last.fm: https://www.last.fm/api/show/user.getRecentTracks

use serde_json::{Value, json};

use crate::{
   links::{self, Links, Page},
   player::Track,
};

pub const USER_AGENT: &str = concat!(
   "scrobbler-status/",
   env!("CARGO_PKG_VERSION"),
   " (https://github.com/Darkkforce/music-rpc)"
);

/// Wait after a settings change, so a half-typed name is not asked for.
pub const SETTLE_MS: u64 = 2_000;
/// Longest wait between retries after failures.
pub const MAX_BACKOFF_MS: u64 = 300_000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Source {
   #[default]
   Scrobbler,
   ListenBrainz,
   LastFm,
}

impl Source {
   #[must_use]
   pub fn from_setting(value: &str) -> Self {
      match value {
         "listenbrainz" => Self::ListenBrainz,
         "lastfm" => Self::LastFm,
         _ => Self::Scrobbler,
      }
   }

   /// Time between requests while something plays and while nothing does. ListenBrainz allows
   /// at most one call a second; Last.fm asks clients not to make several a second.
   const fn pace(self) -> (u64, u64) {
      match self {
         Self::LastFm => (30_000, 60_000),
         _ => (10_000, 15_000),
      }
   }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
   pub source: Source,
   pub user:   String,
   /// Last.fm only.
   pub key:    String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Problem {
   MissingUser,
   MissingKey,
   UnknownUser,
   /// Last.fm's `error` number.
   Refused(u64),
   RateLimited,
   Http(u16),
   Unreachable,
   BadReply,
}

impl Problem {
   /// Asking again cannot help until a setting changes.
   const fn is_final(self) -> bool {
      // 6: no such user. 10: invalid key. 26: suspended key.
      matches!(self, Self::MissingUser | Self::MissingKey | Self::UnknownUser | Self::Refused(6 | 10 | 26))
   }
}

pub struct Reply {
   pub status:  u16,
   pub headers: Vec<(String, String)>,
   pub body:    Vec<u8>,
}

impl Reply {
   fn seconds(&self, name: &str) -> Option<u64> {
      self.headers
         .iter()
         .find(|(key, _)| key.eq_ignore_ascii_case(name))
         .and_then(|(_, value)| value.trim().parse().ok())
   }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
   pub url:    String,
   /// What was asked, so an answer to outdated settings can be dropped.
   pub config: Config,
}

fn encode(text: &str) -> String {
   let mut out = String::new();
   for byte in text.bytes() {
      if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
         out.push(char::from(byte));
      } else {
         out.push_str(&format!("%{byte:02X}"));
      }
   }
   out
}

/// A name that stays one path segment.
#[must_use]
pub fn valid_user(user: &str) -> bool {
   !matches!(user, "" | "." | "..") && user.chars().count() <= 64 && !user.chars().any(char::is_control)
}

fn url(config: &Config) -> String {
   let user = encode(&config.user);
   match config.source {
      Source::LastFm => format!(
         "https://ws.audioscrobbler.com/2.0/?method=user.getrecenttracks&user={user}&api_key={}&format=json&limit=1&extended=1",
         encode(&config.key)
      ),
      _ => format!("https://api.listenbrainz.org/1/user/{user}/playing-now"),
   }
}

/// The public profile of `user` on `service`, or `None` when there is nothing valid to link.
#[must_use]
pub fn profile_url(service: &str, user: &str) -> Option<String> {
   if !valid_user(user) {
      return None;
   }
   let user = encode(user);
   let url = match service {
      "lastfm" => format!("https://www.last.fm/user/{user}"),
      "listenbrainz" => format!("https://listenbrainz.org/user/{user}/"),
      "librefm" => format!("https://libre.fm/user/{user}"),
      _ => return None,
   };
   // Discord takes at most 512 characters.
   (url.len() <= 512).then_some(url)
}

/// Adds the one profile button to a `SET_ACTIVITY` activity.
pub fn add_button(activity: &mut Value, label: &str, url: &str) {
   activity["buttons"] = json!([{ "label": label, "url": url }]);
}

fn text(value: &Value) -> Option<String> {
   value.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

fn cover(url: String) -> Option<String> {
   (url.starts_with("https://") && url.len() <= 256).then_some(url)
}

fn track(
   title: String,
   artist: String,
   album: Option<String>,
   art: Option<String>,
   duration: Option<u64>,
   links: Links,
) -> Track {
   // No position: neither service says when the track started, so no time is shown.
   Track {
      parsed: title.clone(),
      title,
      artist,
      album,
      art,
      duration,
      position: None,
      links,
   }
}

/// `Err` when the reply is not the documented shape.
fn listenbrainz(root: &Value) -> Result<Option<Track>, Problem> {
   let listens = root["payload"]["listens"].as_array().ok_or(Problem::BadReply)?;
   let Some(meta) = listens.first().map(|listen| &listen["track_metadata"]) else {
      return Ok(None);
   };
   let (Some(title), Some(artist)) = (text(&meta["track_name"]), text(&meta["artist_name"])) else {
      return Ok(None);
   };
   let info = &meta["additional_info"];
   let duration = info["duration_ms"]
      .as_u64()
      .or_else(|| info["duration"].as_u64().map(|s| s.saturating_mul(1000)));
   let mapping = &meta["mbid_mapping"];
   let art = mapping["caa_id"].as_u64().zip(text(&mapping["caa_release_mbid"])).and_then(|(id, mbid)| {
      mbid.bytes()
         .all(|b| b.is_ascii_hexdigit() || b == b'-')
         .then(|| format!("https://coverartarchive.org/release/{mbid}/{id}-250.jpg"))
         .and_then(cover)
   });
   // ListenBrainz's own match first, then what the player submitted.
   let page = |key: &str, build: fn(&str) -> Option<String>| {
      text(&mapping[key])
         .and_then(|id| build(&id))
         .or_else(|| text(&info[key]).and_then(|id| build(&id)))
   };
   let first_artist = |from: &Value| {
      text(&from["artist_mbids"][0]).and_then(|id| links::listenbrainz_artist(&id))
   };
   let found = Links {
      track:  page("recording_mbid", links::recording),
      artist: first_artist(mapping).or_else(|| first_artist(info)),
      album:  page("release_group_mbid", links::listenbrainz_album),
   };
   Ok(Some(track(title, artist, text(&meta["release_name"]), art, duration, found)))
}

/// The JSON field names are not spelled out in Last.fm's documentation, which shows XML; see
/// SOURCES.md.
fn lastfm(root: &Value) -> Result<Option<Track>, Problem> {
   if let Some(code) = root["error"].as_u64() {
      return Err(if code == 29 { Problem::RateLimited } else { Problem::Refused(code) });
   }
   let recent = root["recenttracks"].as_object().ok_or(Problem::BadReply)?;
   let list = recent.get("track").unwrap_or(&Value::Null);
   let first = list.as_array().map_or(Some(list), |all| all.first());
   let Some(first) = first else {
      return Ok(None);
   };
   let now = &first["@attr"]["nowplaying"];
   if now.as_str() != Some("true") && now.as_bool() != Some(true) {
      return Ok(None);
   }
   let inner = |v: &Value| text(&v["#text"]).or_else(|| text(&v["name"])).or_else(|| text(v));
   let (Some(title), Some(artist)) = (text(&first["name"]), inner(&first["artist"])) else {
      return Ok(None);
   };
   // Sizes go from small to large.
   let art = first["image"]
      .as_array()
      .into_iter()
      .flatten()
      .rev()
      .find_map(|image| text(&image["#text"]).and_then(cover));
   // `extended=1` adds the artist's address. There is none for the album.
   let page = |url: &Value, page| text(url).and_then(|url| links::lastfm(&url, page));
   let found = Links {
      track:  page(&first["url"], Page::Track),
      artist: page(&first["artist"]["url"], Page::Artist),
      album:  None,
   };
   Ok(Some(track(title, artist, inner(&first["album"]), art, None, found)))
}

#[derive(Default)]
pub struct Online {
   config:   Config,
   track:    Option<Track>,
   problem:  Option<Problem>,
   answered: bool,
   busy:     bool,
   next:     u64,
   /// A rate limit, kept across settings changes for the same service.
   quiet:    (Source, u64),
   failures: u32,
}

impl Online {
   pub fn configure(&mut self, config: Config, now: u64) {
      if config == self.config {
         return;
      }
      self.problem = match config.source {
         Source::Scrobbler => None,
         _ if !valid_user(&config.user) => Some(Problem::MissingUser),
         Source::LastFm
            if config.key.is_empty()
               || config.key.len() > 64
               || !config.key.bytes().all(|b| b.is_ascii_alphanumeric()) =>
         {
            Some(Problem::MissingKey)
         },
         _ => None,
      };
      self.config = config;
      self.track = None;
      self.answered = false;
      self.failures = 0;
      self.next = now + SETTLE_MS;
   }

   #[must_use]
   pub const fn source(&self) -> Source {
      self.config.source
   }

   /// The request to send now, if one is due. Only one is out at a time.
   pub fn due(&mut self, now: u64) -> Option<Request> {
      let limited = self.quiet.0 == self.config.source && now < self.quiet.1;
      if self.config.source == Source::Scrobbler
         || self.busy
         || limited
         || now < self.next
         || self.problem.is_some_and(Problem::is_final)
      {
         return None;
      }
      self.busy = true;
      Some(Request {
         url:    url(&self.config),
         config: self.config.clone(),
      })
   }

   /// `None` for a reply that never came.
   pub fn finish(&mut self, request: &Request, reply: Option<&Reply>, now: u64) {
      self.busy = false;
      let source = request.config.source;
      if let Some(reply) = reply {
         let reset = reply.seconds("x-ratelimit-reset-in").or_else(|| reply.seconds("retry-after"));
         let wait = if reply.status == 429 {
            Some(reset.unwrap_or(60).clamp(10, 3600))
         } else if reply.seconds("x-ratelimit-remaining") == Some(0) {
            Some(reset.unwrap_or(10).clamp(1, 3600))
         } else {
            None
         };
         if let Some(seconds) = wait {
            self.quiet = (source, now + seconds * 1000);
         }
      }
      if request.config != self.config {
         return;
      }
      let result = reply.map_or(Err(Problem::Unreachable), |reply| {
         let root: Option<Value> = serde_json::from_slice(&reply.body).ok();
         match (source, reply.status, root) {
            (_, 429, _) => Err(Problem::RateLimited),
            // Last.fm explains a failure in the body, whatever the status.
            (Source::LastFm, _, Some(root)) if root["error"].is_u64() => lastfm(&root),
            (Source::ListenBrainz, 404, _) => Err(Problem::UnknownUser),
            (Source::LastFm, 200, Some(root)) => lastfm(&root),
            (_, 200, Some(root)) => listenbrainz(&root),
            (_, 200, None) => Err(Problem::BadReply),
            (_, status, _) => Err(Problem::Http(status)),
         }
      });
      let (playing, idle) = source.pace();
      match result {
         Ok(found) => {
            self.next = now + if found.is_some() { playing } else { idle };
            self.track = found;
            self.problem = None;
            self.answered = true;
            self.failures = 0;
         },
         Err(problem) => {
            self.failures = self.failures.saturating_add(1);
            let wait = if problem == Problem::RateLimited && source == Source::LastFm {
               MAX_BACKOFF_MS
            } else {
               idle.saturating_mul(1 << (self.failures - 1).min(5)).min(MAX_BACKOFF_MS)
            };
            self.next = now + wait;
            self.problem = Some(problem);
            // One lost request does not clear the status; a second one, or a refusal, does.
            if self.failures >= 2 || problem.is_final() {
               self.track = None;
            }
         },
      }
   }

   #[must_use]
   pub const fn track(&self) -> Option<&Track> {
      self.track.as_ref()
   }

   #[must_use]
   pub const fn problem(&self) -> Option<Problem> {
      self.problem
   }

   #[must_use]
   pub const fn answered(&self) -> bool {
      self.answered
   }
}

#[cfg(test)]
mod tests {
   use super::*;
   use crate::player::compose;

   fn config(source: Source) -> Config {
      Config { source, user: "rob".into(), key: "abc123".into() }
   }

   fn ready(source: Source) -> (Online, Request) {
      let mut online = Online::default();
      online.configure(config(source), 0);
      let request = online.due(SETTLE_MS).unwrap();
      (online, request)
   }

   fn reply(status: u16, headers: &[(&str, &str)], body: Value) -> Reply {
      Reply {
         status,
         headers: headers.iter().map(|&(k, v)| (k.into(), v.into())).collect(),
         body: body.to_string().into_bytes(),
      }
   }

   fn lb(listens: Value) -> Value {
      json!({"payload": {"count": 1, "playing_now": true, "listens": listens}})
   }

   fn lb_track() -> Value {
      lb(json!([{"track_metadata": {"track_name": "Some Resolve", "artist_name": "Röyksopp",
         "release_name": "Profound Mysteries II", "additional_info": {"duration_ms": 402390},
         "mbid_mapping": {"caa_id": 32916450708_u64,
            "caa_release_mbid": "f1418001-7f1e-46af-bfdb-95faeded8841"}}}]))
   }

   fn fm(nowplaying: bool) -> Value {
      let mut track = json!({"name": "Believe", "artist": {"#text": "Cher"}, "album": {"#text": "Believe"},
         "image": [{"size": "small", "#text": "https://example.com/s.png"},
                   {"size": "extralarge", "#text": "https://example.com/l.png"}]});
      if nowplaying {
         track["@attr"] = json!({"nowplaying": "true"});
      }
      json!({"recenttracks": {"track": [track]}})
   }

   #[test]
   fn scrobbler_never_asks() {
      let mut online = Online::default();
      online.configure(config(Source::Scrobbler), 0);
      assert_eq!(online.due(1_000_000), None);
   }

   #[test]
   fn waits_for_typing_and_asks_one_at_a_time() {
      let mut online = Online::default();
      online.configure(config(Source::ListenBrainz), 0);
      assert_eq!(online.due(SETTLE_MS - 1), None);
      assert_eq!(online.due(SETTLE_MS).unwrap().url, "https://api.listenbrainz.org/1/user/rob/playing-now");
      assert_eq!(online.due(1_000_000), None);
   }

   #[test]
   fn listenbrainz_track_has_cover_and_no_time() {
      let (mut online, request) = ready(Source::ListenBrainz);
      online.finish(&request, Some(&reply(200, &[], lb_track())), 5_000);
      let activity = compose(online.track().unwrap(), 5_000);
      assert_eq!(activity["details"], "Some Resolve");
      assert_eq!(activity["state"], "Röyksopp");
      assert_eq!(
         activity["assets"]["large_image"],
         "https://coverartarchive.org/release/f1418001-7f1e-46af-bfdb-95faeded8841/32916450708-250.jpg"
      );
      assert!(activity.get("timestamps").is_none());
      assert_eq!(online.due(14_999), None);
      assert!(online.due(15_000).is_some());
   }

   #[test]
   fn nothing_playing_clears_at_once() {
      let (mut online, request) = ready(Source::ListenBrainz);
      online.finish(&request, Some(&reply(200, &[], lb_track())), 5_000);
      let request = online.due(20_000).unwrap();
      online.finish(&request, Some(&reply(200, &[], lb(json!([])))), 20_000);
      assert!(online.track().is_none());
      assert_eq!(online.problem(), None);
   }

   #[test]
   fn obeys_listenbrainz_limits_even_after_a_settings_change() {
      for headers in [[("X-RateLimit-Remaining", "0"), ("X-RateLimit-Reset-In", "40")]] {
         let (mut online, request) = ready(Source::ListenBrainz);
         online.finish(&request, Some(&reply(200, &headers, lb(json!([])))), 10_000);
         assert_eq!(online.due(49_999), None);
         assert!(online.due(50_000).is_some());
      }
      let (mut online, request) = ready(Source::ListenBrainz);
      online.finish(&request, Some(&reply(429, &[("x-ratelimit-reset-in", "100")], json!({}))), 10_000);
      assert_eq!(online.problem(), Some(Problem::RateLimited));
      online.configure(Config { user: "other".into(), ..config(Source::ListenBrainz) }, 11_000);
      assert_eq!(online.due(109_999), None);
      assert!(online.due(110_000).is_some());
   }

   #[test]
   fn lastfm_shows_only_what_is_playing_now() {
      let (mut online, request) = ready(Source::LastFm);
      assert!(request.url.contains("method=user.getrecenttracks&user=rob&api_key=abc123&format=json"));
      online.finish(&request, Some(&reply(200, &[], fm(true))), 5_000);
      let track = online.track().unwrap();
      assert_eq!((track.title.as_str(), track.artist.as_str()), ("Believe", "Cher"));
      assert_eq!(track.art.as_deref(), Some("https://example.com/l.png"));
      assert_eq!(online.due(34_999), None);
      let request = online.due(35_000).unwrap();
      online.finish(&request, Some(&reply(200, &[], fm(false))), 35_000);
      assert!(online.track().is_none());
      assert_eq!(online.due(94_999), None);
      assert!(online.due(95_000).is_some());
   }

   #[test]
   fn bad_key_or_user_stops_asking_until_settings_change() {
      for (source, status, body, problem) in [
         (Source::LastFm, 403, json!({"error": 10}), Problem::Refused(10)),
         (Source::LastFm, 200, json!({"error": 6}), Problem::Refused(6)),
         (Source::ListenBrainz, 404, json!({}), Problem::UnknownUser),
      ] {
         let (mut online, request) = ready(source);
         online.finish(&request, Some(&reply(status, &[], body)), 5_000);
         assert_eq!(online.problem(), Some(problem));
         assert_eq!(online.due(u64::MAX), None);
         online.configure(Config { user: "new".into(), ..config(source) }, 6_000);
         assert!(online.due(6_000 + SETTLE_MS).is_some());
      }
   }

   #[test]
   fn failures_back_off_and_a_second_one_clears() {
      let (mut online, request) = ready(Source::ListenBrainz);
      online.finish(&request, Some(&reply(200, &[], lb_track())), 0);
      let request = online.due(10_000).unwrap();
      online.finish(&request, None, 10_000);
      assert!(online.track().is_some());
      assert_eq!(online.due(24_999), None);
      let request = online.due(25_000).unwrap();
      online.finish(&request, Some(&reply(500, &[], json!({}))), 25_000);
      assert!(online.track().is_none());
      assert_eq!(online.problem(), Some(Problem::Http(500)));
      assert_eq!(online.due(54_999), None);
      let mut now = 55_000;
      for _ in 0..10 {
         let request = online.due(now).unwrap();
         online.finish(&request, None, now);
         now += MAX_BACKOFF_MS;
      }
   }

   #[test]
   fn answer_to_old_settings_is_dropped() {
      let (mut online, request) = ready(Source::ListenBrainz);
      online.configure(config(Source::Scrobbler), 3_000);
      online.finish(&request, Some(&reply(200, &[], lb_track())), 4_000);
      assert!(online.track().is_none());
   }

   #[test]
   fn missing_settings_send_nothing() {
      let mut online = Online::default();
      online.configure(Config { user: String::new(), ..config(Source::ListenBrainz) }, 0);
      assert_eq!((online.due(u64::MAX), online.problem()), (None, Some(Problem::MissingUser)));
      online.configure(Config { key: "a&b".into(), ..config(Source::LastFm) }, 0);
      assert_eq!((online.due(u64::MAX), online.problem()), (None, Some(Problem::MissingKey)));
   }

   #[test]
   fn profile_links() {
      assert_eq!(profile_url("lastfm", "rj").unwrap(), "https://www.last.fm/user/rj");
      assert_eq!(profile_url("listenbrainz", "a b/?").unwrap(), "https://listenbrainz.org/user/a%20b%2F%3F/");
      assert_eq!(profile_url("librefm", "djp").unwrap(), "https://libre.fm/user/djp");
      for (service, user) in [("none", "rj"), ("lastfm", ""), ("lastfm", ".."), ("lastfm", "a\nb")] {
         assert_eq!(profile_url(service, user), None);
      }
      assert_eq!(profile_url("lastfm", &"é".repeat(64)).map(|u| u.len() <= 512), Some(true));
      assert_eq!(profile_url("lastfm", &"🎵".repeat(64)), None);
      let mut activity = json!({"type": 2});
      add_button(&mut activity, "Perfil", "https://libre.fm/user/djp");
      assert_eq!(activity["buttons"], json!([{"label": "Perfil", "url": "https://libre.fm/user/djp"}]));
   }

   const RECORDING: &str = "30d08f4c-d825-4ae1-b79c-44242cddd7c0";
   const GROUP: &str = "1d98b0bc-5832-49d2-a93e-463032631a2f";
   const ARTIST: &str = "db92a151-1ac2-438b-bc43-b82e149ddd50";

   fn lb_links(mapping: Value, info: Value) -> Links {
      let listen = lb(json!([{"track_metadata": {"track_name": "T", "artist_name": "A",
         "additional_info": info, "mbid_mapping": mapping}}]));
      listenbrainz(&listen).unwrap().unwrap().links
   }

   #[test]
   fn listenbrainz_links_come_from_either_set_of_mbids() {
      let ids = json!({"recording_mbid": RECORDING, "release_group_mbid": GROUP,
         "artist_mbids": [ARTIST, RECORDING]});
      for links in [lb_links(ids.clone(), Value::Null), lb_links(Value::Null, ids)] {
         assert_eq!(links.track.unwrap(), format!("https://musicbrainz.org/recording/{RECORDING}"));
         assert_eq!(links.artist.unwrap(), format!("https://listenbrainz.org/artist/{ARTIST}/"));
         assert_eq!(links.album.unwrap(), format!("https://listenbrainz.org/album/{GROUP}/"));
      }
   }

   #[test]
   fn listenbrainz_without_usable_mbids_has_no_link() {
      // A release is not an album page, and the player's own addresses are ignored.
      let info = json!({"release_mbid": GROUP, "recording_mbid": "not-an-id",
         "origin_url": "https://youtu.be/x", "artist_mbids": "not-a-list"});
      assert_eq!(lb_links(Value::Null, info), Links::default());
   }

   #[test]
   fn a_bad_matched_mbid_falls_back_to_the_submitted_one() {
      let links = lb_links(json!({"recording_mbid": ""}), json!({"recording_mbid": RECORDING}));
      assert!(links.track.unwrap().ends_with(RECORDING));
   }

   #[test]
   fn lastfm_links_are_the_replys_addresses() {
      let mut body = fm(true);
      let track = &mut body["recenttracks"]["track"][0];
      track["url"] = json!("www.last.fm/music/Cher/_/Believe");
      track["artist"] = json!({"name": "Cher", "url": "https://www.last.fm/music/Cher"});
      let found = lastfm(&body).unwrap().unwrap();
      assert_eq!(found.artist, "Cher");
      assert_eq!(found.links.track.as_deref(), Some("https://www.last.fm/music/Cher/_/Believe"));
      assert_eq!(found.links.artist.as_deref(), Some("https://www.last.fm/music/Cher"));
      assert_eq!(found.links.album, None);
      assert_eq!(lastfm(&fm(true)).unwrap().unwrap().links, Links::default());
   }
}
