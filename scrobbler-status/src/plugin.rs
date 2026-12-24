// SPDX-License-Identifier: EUPL-1.2
//! The host-facing half. It only builds for wasm, where the SDK's allocator exists.

use std::cell::RefCell;

use crate::{
   player::{self, Limiter, Player},
   text::{self, EN, PT},
};
use serde_json::{Value, json};
use sunbird::plugin::{
   host::{defer, now, sleep},
   log::{Level, write},
   native,
   settings::{self, Choice, Kind, Select, Spec},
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
   settings::define(&[
      spec("appId", t.app_id, Some(t.app_id_help), Kind::Text(String::new())),
      spec("port", t.port, Some(t.port_help), Kind::Text("5757".to_owned())),
      spec("language", t.language, None, Kind::Select(Select {
         options: vec![choice("pt", "Português"), choice("en", "English")],
         default: "pt".to_owned(),
      })),
      spec("guide", t.guide, None, Kind::Button(None)),
      spec("state", t.state, None, Kind::Button(None)),
   ]);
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

/// Starts or moves the local server.
fn listen() {
   let Some(library) = STATE.with_borrow(|s| s.library) else {
      return;
   };
   let error = port().map_or_else(
      || Some(words().bad_port.to_owned()),
      |port| {
         call(library, "sws_start", &json!({ "port": port }))
            .and_then(|reply| reply["error"].as_str().map(str::to_owned))
      },
   );
   STATE.with_borrow_mut(|s| s.server = error);
}

fn step(library: u32) {
   let Some(reply) = call(library, "sws_poll", &Value::Null) else {
      return;
   };
   STATE.with_borrow_mut(|s| {
      let time = now();
      for body in reply["events"].as_array().into_iter().flatten() {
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
      let activity = client.as_ref().and_then(|_| s.player.activity());
      let desired = json!({ "client_id": client, "activity": activity }).to_string();
      let nothing_to_clear = activity.is_none() && s.sent.is_none();
      if !nothing_to_clear && s.sent.as_ref() != Some(&desired) && s.limiter.allow(time) {
         let value: Value = serde_json::from_str(&desired).unwrap_or_default();
         call(library, "sws_activity", &value);
         s.sent = Some(desired);
      }
   });
}

fn state_lines() -> Vec<String> {
   let t = words();
   STATE.with_borrow(|s| {
      if s.library.is_none() {
         let why = s.load_error.clone().unwrap_or_else(|| t.permission.to_owned());
         return vec![why];
      }
      let server = s.server.clone().unwrap_or_else(|| {
         format!("{} {}", t.listening, port().unwrap_or_default())
      });
      let discord = match s.discord.as_str() {
         "" => t.waiting,
         "connected" => t.connected,
         error => error,
      };
      let track = s.player.playing().map_or_else(
         || t.nothing.to_owned(),
         |track| format!("{} — {}", track.title, track.artist),
      );
      let mut lines = vec![
         format!("{}: {server}", t.server),
         format!("{}: {discord}", t.discord),
         format!("{}: {track}", t.track),
      ];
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
   grants: [native],
   description: "Shows the music Web Scrobbler reports as your Discord status",
   version: "0.1.0",
   author: "Igor",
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
         step(library);
         sleep(POLL_MS).await;
      }
   }

   async fn setting_changed(key: String, _value: settings::Value) {
      match key.as_str() {
         "language" => define_page(),
         "port" => listen(),
         _ => {},
      }
   }

   async fn setting_pressed(key: String) {
      let t = words();
      let shown = match key.as_str() {
         "guide" => show(t.guide, &t.steps.iter().map(|&s| s.to_owned()).collect::<Vec<_>>()),
         "state" => show(t.state, &state_lines()),
         _ => Ok(()),
      };
      if let Err(err) = shown {
         write(Level::Warn, &format!("dialog: {err}"));
      }
   }
}
