// SPDX-License-Identifier: EUPL-1.2
//! The host-facing half. It only builds for wasm, where the SDK's allocator exists.

use std::cell::RefCell;

use crate::{
   links,
   online::{self, Config, Online, Problem, Request, Source},
   player::{self, Limiter, Player},
   text::{self, EN, PT},
};
use serde_json::{Value, json};
use sunbird::plugin::{
   host::{defer, now, sleep},
   http,
   log::{Level, write},
   native,
   settings::{self, Choice, Kind, Select, Spec, SwitchSpec},
   ui::{Component, Dialog, DialogSize, Mounted, Node, Space, Stack, Align, Text, TextStyle, open_dialog},
};

/// Where the released DLL is downloaded from. Replace before publishing; see README.
const LIBRARY_URL: &str = "https://github.com/Darkkforce/music-rpc/releases/download/v0.6.0/sunbird_scrobbler_native.dll";
/// SHA-256 of the released DLL.
const LIBRARY_SHA256: &str = include_str!("../native.sha256");
const POLL_MS: u32 = 250;

#[derive(Default)]
struct State {
   player:     Player,
   online:     Online,
   limiter:    Limiter,
   library:    Option<u32>,
   /// Why there is no library.
   load_error: Option<String>,
   /// What the DLL last reported.
   server:     Option<String>,
   discord:    String,
   sent:       Option<String>,
   media_seq:  u64,
   dialog:     Option<(Mounted, Node)>,
}

thread_local! {
   static STATE: RefCell<State> = RefCell::default();
}

fn setting(key: &str, default: &str) -> String {
   match settings::get(key) {
      settings::Value::Text(text) => text.trim().to_owned(),
      _ => default.to_owned(),
   }
}

fn words() -> &'static text::Text {
   if setting("language", "pt") == "en" { &EN } else { &PT }
}

fn port() -> Option<u16> {
   setting("port", "5757").parse().ok().filter(|&p| p >= 1024)
}

fn app_id() -> Option<String> {
   Some(setting("appId", ""))
      .filter(|id| (17..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()))
}

fn source() -> Source {
   Source::from_setting(&setting("source", "webscrobbler"))
}

fn config() -> Config {
   let source = source();
   let (user, key) = match source {
      Source::Scrobbler => (String::new(), String::new()),
      Source::ListenBrainz => (setting("lbUser", ""), String::new()),
      Source::LastFm => (setting("lastfmUser", ""), setting("lastfmKey", "")),
   };
   Config { source, user, key }
}

/// On unless switched off.
fn links_on() -> bool {
   !matches!(settings::get("links"), settings::Value::Switch(false))
}

/// The label and link of the profile button, when one is configured.
fn profile() -> Option<(&'static str, String)> {
   let service = setting("profileService", "none");
   let t = words();
   let label = match service.as_str() {
      "lastfm" => t.on_lastfm,
      "listenbrainz" => t.on_lb,
      "librefm" => t.on_librefm,
      _ => return None,
   };
   online::profile_url(&service, &setting("profileUser", "")).map(|url| (label, url))
}

/// Only the fields that the chosen source and service use are on the page.
fn define_page() {
   let t = words();
   let spec = |key: &str, title: &str, description: Option<&str>, kind| Spec {
      key: key.to_owned(),
      title: title.to_owned(),
      description: description.map(str::to_owned),
      kind,
   };
   let choice = |value: &str, label: &str| Choice {
      value: value.to_owned(),
      label: label.to_owned(),
   };
   let select = |options: &[(&str, &str)]| {
      Kind::Select(Select {
         options: options.iter().map(|&(value, label)| choice(value, label)).collect(),
         default: options[0].0.to_owned(),
      })
   };
   let text = || Kind::Text(String::new());
   let source = source();
   let mut specs = vec![
      spec("appId", t.app_id, Some(t.app_id_help), text()),
      spec("source", t.source, Some(t.source_help), select(&[
         ("webscrobbler", "Web Scrobbler"),
         ("listenbrainz", "ListenBrainz"),
         ("lastfm", "Last.fm"),
      ])),
   ];
   match source {
      Source::Scrobbler => {
         specs.push(spec("port", t.port, Some(t.port_help), Kind::Text("5757".to_owned())));
      },
      Source::ListenBrainz => specs.push(spec("lbUser", t.lb_user, None, text())),
      Source::LastFm => {
         specs.push(spec("lastfmUser", t.fm_user, None, text()));
         specs.push(spec("lastfmKey", t.fm_key, Some(t.fm_key_help), Kind::Secret(String::new())));
      },
   }
   specs.push(spec("profileService", t.profile, Some(t.profile_help), select(&[
      ("none", t.none),
      ("lastfm", "Last.fm"),
      ("listenbrainz", "ListenBrainz"),
      ("librefm", "Libre.fm"),
   ])));
   if setting("profileService", "none") != "none" {
      specs.push(spec("profileUser", t.profile_user, None, text()));
   }
   specs.push(spec("links", t.links, Some(t.links_help), Kind::Switch(SwitchSpec {
      default: true,
      holds:   None,
   })));
   specs.push(spec("language", t.language, None, select(&[("pt", "Português"), ("en", "English")])));
   specs.push(spec("guide", t.guide, None, Kind::Button(None)));
   specs.push(spec("state", t.state, None, Kind::Button(None)));
   if source == Source::LastFm {
      // Last.fm's API terms ask for this credit, linking back.
      specs.push(spec("credit", "powered by AudioScrobbler", None, Kind::Button(None)));
   }
   settings::define(&specs);
}

fn call(library: u32, name: &str, arg: &Value) -> Option<Value> {
   match native::call(library, name, arg.to_string().as_bytes()) {
      Ok(reply) => reply.and_then(|bytes| serde_json::from_slice(&bytes).ok()),
      Err(err) => {
         write(Level::Error, &format!("{name}: {err}"));
         None
      },
   }
}

/// Starts or moves the local server, which only Web Scrobbler needs.
fn listen() {
   let Some(library) = STATE.with_borrow(|s| s.library) else {
      return;
   };
   if source() != Source::Scrobbler {
      return;
   }
   let error = port().map_or_else(
      || Some(words().bad_port.to_owned()),
      |port| {
         call(library, "sws_start", &json!({ "port": port }))
            .and_then(|reply| reply["error"].as_str().map(str::to_owned))
      },
   );
   STATE.with_borrow_mut(|s| s.server = error);
}

/// Sends one request and hands the answer back. The loop waits for it; settings changed in the
/// meantime make `finish` drop the answer.
async fn fetch(request: Request) {
   let sent = http::Request {
      method:  http::Method::Get,
      url:     request.url.clone(),
      headers: vec![("User-Agent".to_owned(), online::USER_AGENT.to_owned())],
      body:    None,
   };
   // No redirects, and no logging of the error: the Last.fm URL carries the key.
   let reply = http::fetch_with_redirects(sent, Vec::new()).await.ok().map(|r| online::Reply {
      status:  r.status,
      headers: r.headers,
      body:    r.body,
   });
   STATE.with_borrow_mut(|s| s.online.finish(&request, reply.as_ref(), now()));
}

/// One turn of the loop. Returns the HTTP request that is now due, if any.
fn step(library: u32) -> Option<Request> {
   let config = config();
   let source = config.source;
   // The settings may have left Web Scrobbler or come back to it since the last step.
   let returned = STATE.with_borrow_mut(|s| {
      let left = s.online.source();
      if left != source {
         s.player = Player::default();
         s.media_seq = 0;
      }
      s.online.configure(config, now());
      left != source && source == Source::Scrobbler
   });
   if returned {
      listen();
   }
   let reply = call(library, "sws_poll", &Value::Null)?;
   STATE.with_borrow_mut(|s| {
      let time = now();
      // Events are drained whatever the source, but only Web Scrobbler's are used.
      let events = reply["events"].as_array().filter(|_| source == Source::Scrobbler);
      for body in events.into_iter().flatten() {
         if let Some(notice) = body.as_str().and_then(player::parse) {
            s.player.apply(notice, time);
         }
      }
      let seq = reply["media"]["seq"].as_u64().unwrap_or(0);
      if seq != s.media_seq {
         s.media_seq = seq;
         let titles: Vec<String> = reply["media"]["titles"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|title| title.as_str().map(str::to_owned))
            .collect();
         s.player.media(&titles, time);
      }
      s.player.tick(time);
      reply["discord"].as_str().unwrap_or_default().clone_into(&mut s.discord);

      let client = app_id();
      let mut activity = client.as_ref().and_then(|_| match source {
         Source::Scrobbler => s.player.activity(),
         _ => s.online.track().map(|track| player::compose(track, time)),
      });
      let track = match source {
         Source::Scrobbler => s.player.playing(),
         _ => s.online.track(),
      };
      if links_on()
         && let (Some(activity), Some(track)) = (activity.as_mut(), track)
      {
         links::add(activity, &track.links);
      }
      if let Some(activity) = activity.as_mut()
         && let Some((label, url)) = profile()
      {
         online::add_button(activity, label, &url);
      }
      let desired = json!({ "client_id": client, "activity": activity }).to_string();
      let nothing_to_clear = activity.is_none() && s.sent.is_none();
      if !nothing_to_clear && s.sent.as_ref() != Some(&desired) && s.limiter.allow(time) {
         let value: Value = serde_json::from_str(&desired).unwrap_or_default();
         call(library, "sws_activity", &value);
         s.sent = Some(desired);
      }
   });
   // Without an Application ID there is no status, so nothing is asked.
   app_id().and_then(|_| STATE.with_borrow_mut(|s| s.online.due(now())))
}

fn problem_text(problem: Problem) -> String {
   let t = words();
   match problem {
      Problem::MissingUser => t.no_user.to_owned(),
      Problem::MissingKey => t.no_key.to_owned(),
      Problem::UnknownUser | Problem::Refused(6) => t.unknown_user.to_owned(),
      Problem::Refused(10) => t.bad_key.to_owned(),
      Problem::Refused(26) => t.suspended_key.to_owned(),
      Problem::Refused(code) => format!("{} {code}", t.refused),
      Problem::RateLimited => t.rate_limited.to_owned(),
      Problem::Http(status) => format!("{} {status}", t.http_error),
      Problem::Unreachable => t.unreachable.to_owned(),
      Problem::BadReply => t.bad_reply.to_owned(),
   }
}

fn guide_lines() -> Vec<String> {
   let t = words();
   let mut lines: Vec<String> = t.steps.iter().map(|&s| s.to_owned()).collect();
   match source() {
      Source::Scrobbler => {},
      Source::ListenBrainz => t.lb_step.clone_into(&mut lines[2]),
      Source::LastFm => t.fm_step.clone_into(&mut lines[2]),
   }
   lines
}

fn state_lines() -> Vec<String> {
   let t = words();
   STATE.with_borrow(|s| {
      if s.library.is_none() {
         let why = s.load_error.clone().unwrap_or_else(|| t.permission.to_owned());
         return vec![why];
      }
      let origin = match source() {
         Source::Scrobbler => {
            let server = s.server.clone().unwrap_or_else(|| {
               format!("{} {}", t.listening, port().unwrap_or_default())
            });
            vec![format!("{}: {server}", t.server)]
         },
         chosen => {
            let name = if chosen == Source::LastFm { "Last.fm" } else { "ListenBrainz" };
            let answer = s.online.problem().map_or_else(
               || (if s.online.answered() { t.ok } else { t.pending }).to_owned(),
               problem_text,
            );
            vec![format!("{}: {name}", t.source), format!("{}: {answer}", t.query)]
         },
      };
      let discord = match s.discord.as_str() {
         "" => t.waiting,
         "connected" => t.connected,
         error => error,
      };
      let playing = match source() {
         Source::Scrobbler => s.player.playing(),
         _ => s.online.track(),
      };
      let track = playing.map_or_else(
         || t.nothing.to_owned(),
         |track| format!("{} — {}", track.title, track.artist),
      );
      let mut lines = origin;
      lines.push(format!("{}: {discord}", t.discord));
      lines.push(format!("{}: {track}", t.track));
      if app_id().is_none() {
         lines.push(t.bad_id.to_owned());
      }
      lines
   })
}

fn show(title: &str, lines: &[String]) -> Result<(), String> {
   let error = |err: sunbird::plugin::ui::UiError| err.name().to_owned();
   let root = Node::create(0, &Component::Column(Stack {
      gap: Space::Sm,
      align: Align::Stretch,
      wrap: false,
   }))
   .map_err(error)?;
   for line in lines {
      let node = Node::create(1, &Component::Text(Text {
         value: line.clone(),
         style: TextStyle::Body,
         color: None,
      }))
      .map_err(error)?;
      root.insert(&node, None);
   }
   let dialog = Dialog {
      title: title.to_owned(),
      subtitle: None,
      size: DialogSize::Medium,
   };
   let mounted = open_dialog(&dialog, &root, None).map_err(error)?;
   STATE.with_borrow_mut(|s| s.dialog = Some((mounted, root)));
   Ok(())
}

struct ScrobblerStatus;

#[sunbird_sdk::plugin(
   grants: [native, http],
   description: "Shows the music you are listening to as your Discord status",
   version: "0.3.0",
   author: "Darkkforce",
   platform: "windows-x86_64",
)]
impl Plugin for ScrobblerStatus {
   async fn init() -> Result<(), String> {
      define_page();
      // The load may download and the loop never ends, so both run after init returns.
      defer(0, 0);
      Ok(())
   }

   async fn deferred(_tag: u32, _id: u64) {
      let library = match native::load(LIBRARY_URL.to_owned(), LIBRARY_SHA256.trim().to_owned()).await {
         Ok(library) => library,
         Err(err) => {
            write(Level::Warn, &format!("native load: {err}"));
            if !err.contains("allow") {
               let why = format!("{}: {err}", words().library);
               STATE.with_borrow_mut(|s| s.load_error = Some(why));
            }
            return;
         },
      };
      STATE.with_borrow_mut(|s| s.library = Some(library));
      listen();
      loop {
         if let Some(request) = step(library) {
            fetch(request).await;
         }
         sleep(POLL_MS).await;
      }
   }

   async fn setting_changed(key: String, _value: settings::Value) {
      match key.as_str() {
         // These change which fields the page has, or their labels.
         "language" | "source" | "profileService" => define_page(),
         "port" => listen(),
         _ => {},
      }
   }

   async fn setting_pressed(key: String) {
      let t = words();
      let shown = match key.as_str() {
         "guide" => show(t.guide, &guide_lines()),
         "state" => show(t.state, &state_lines()),
         "credit" => http::open_url("https://www.last.fm").map_err(|err| err.name().to_owned()),
         _ => Ok(()),
      };
      if let Err(err) = shown {
         write(Level::Warn, &format!("dialog: {err}"));
      }
   }
}
