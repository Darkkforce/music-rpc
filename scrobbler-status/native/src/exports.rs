// SPDX-License-Identifier: EUPL-1.2
//! What Sunbird calls.

use std::{
   ffi::c_void,
   sync::{
      Arc, Mutex, MutexGuard, PoisonError,
      atomic::{AtomicBool, Ordering},
   },
   thread::{self, JoinHandle},
   time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::{
   http::{Queue, Server},
   ipc,
   windows_side::{Named, media_titles},
};

type Reply = unsafe extern "C" fn(slot: *mut c_void, bytes: *const u8, len: usize);

#[derive(Default)]
struct Shared {
   stop:    AtomicBool,
   /// Client id and activity (`Null` clears).
   desired: Mutex<Option<(String, Value)>>,
   discord: Mutex<String>,
   media:   Mutex<(u64, Vec<String>)>,
   /// An activity is up, so media sessions matter.
   showing: AtomicBool,
}

struct Instance {
   shared: Arc<Shared>,
   queue:  Queue,
   server: Option<Server>,
   rpc:    Option<JoinHandle<()>>,
}

static INSTANCE: Mutex<Option<Instance>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
   mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keeps Discord showing what is desired, reconnecting as needed. Closing the pipe also makes
/// Discord drop the activity.
fn rpc(shared: &Shared) {
   let mut connection: Option<(String, Named)> = None;
   let mut sent = None;
   let mut retry = Instant::now();
   let mut nonce = 0;
   while !shared.stop.load(Ordering::Acquire) {
      thread::sleep(Duration::from_millis(50));
      let desired = lock(&shared.desired).clone();
      if desired == sent || Instant::now() < retry {
         continue;
      }
      let Some((client, activity)) = desired.clone() else {
         connection = None;
         sent = None;
         continue;
      };
      let result = (|| {
         if connection.as_ref().is_none_or(|(id, _)| *id != client) {
            connection = None;
            let mut pipe = Named::open()?;
            ipc::handshake(&mut pipe, &client)?;
            connection = Some((client.clone(), pipe));
         }
         let (_, pipe) = connection.as_mut().ok_or(std::io::ErrorKind::NotConnected)?;
         nonce += 1;
         ipc::set_activity(pipe, &activity, nonce)
      })();
      match result {
         Ok(()) => {
            "connected".clone_into(&mut lock(&shared.discord));
            sent = desired;
         },
         // Discord refused this activity, so asking again would get the same answer.
         Err(err) if err.kind() == std::io::ErrorKind::InvalidInput && connection.is_some() => {
            *lock(&shared.discord) = err.to_string();
            sent = desired;
         },
         Err(err) => {
            *lock(&shared.discord) = err.to_string();
            connection = None;
            sent = None;
            retry = Instant::now() + Duration::from_secs(15);
         },
      }
   }
   // Without waiting for the answer: the thread unloading us may be the one that would send it.
   if let Some((_, mut pipe)) = connection {
      let _ = ipc::send(&mut pipe, ipc::FRAME, &ipc::frame(&Value::Null, std::process::id(), nonce + 1));
   }
}

/// Not joined on unload: a `WinRT` call may be slow, and the library stays mapped.
fn media(shared: &Shared) {
   while !shared.stop.load(Ordering::Acquire) {
      if shared.showing.load(Ordering::Acquire)
         && let Ok(titles) = media_titles()
      {
         let mut media = lock(&shared.media);
         media.0 += 1;
         media.1 = titles;
      }
      thread::sleep(Duration::from_secs(2));
   }
}

fn spawn() -> Option<Instance> {
   let shared = Arc::new(Shared::default());
   let worker = shared.clone();
   let rpc = thread::Builder::new().name("sws-rpc".into()).spawn(move || rpc(&worker)).ok()?;
   let worker = shared.clone();
   thread::Builder::new().name("sws-media".into()).spawn(move || media(&worker)).ok()?;
   Some(Instance { shared, queue: Queue::default(), server: None, rpc: Some(rpc) })
}

fn stop() {
   let Some(mut instance) = lock(&INSTANCE).take() else {
      return;
   };
   instance.server = None;
   instance.shared.stop.store(true, Ordering::Release);
   if let Some(rpc) = instance.rpc.take() {
      // Bounded, so a stuck pipe can't hang Discord's unload.
      let deadline = Instant::now() + Duration::from_secs(1);
      while !rpc.is_finished() && Instant::now() < deadline {
         thread::sleep(Duration::from_millis(10));
      }
   }
}

/// # Safety
///
/// Called by Sunbird.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sunbird_native_init(_api: *const c_void) -> i32 {
   stop();
   let instance = spawn();
   let failed = instance.is_none();
   *lock(&INSTANCE) = instance;
   i32::from(failed)
}

#[unsafe(no_mangle)]
pub extern "C" fn sunbird_native_unload() {
   stop();
}

/// # Safety
///
/// `arg` is `len` readable bytes and `reply` takes `slot`, as Sunbird passes them.
unsafe fn answer(arg: *const u8, len: usize, reply: Reply, slot: *mut c_void, f: fn(&mut Instance, Value) -> Value) {
   let bytes = if arg.is_null() {
      &[]
   } else {
      // SAFETY: the caller's contract.
      unsafe { std::slice::from_raw_parts(arg, len) }
   };
   let arg = serde_json::from_slice(bytes).unwrap_or_default();
   let out = lock(&INSTANCE).as_mut().map_or(Value::Null, |i| f(i, arg)).to_string();
   // SAFETY: the caller's contract.
   unsafe { reply(slot, out.as_ptr(), out.len()) };
}

fn start(instance: &mut Instance, arg: Value) -> Value {
   let Some(port) = arg["port"].as_u64().and_then(|p| u16::try_from(p).ok()) else {
      return json!({ "error": "port" });
   };
   if instance.server.as_ref().is_some_and(|s| s.port == port) {
      return json!({ "error": null });
   }
   instance.server = None;
   match Server::start(port, instance.queue.clone()) {
      Ok(server) => {
         instance.server = Some(server);
         json!({ "error": null })
      },
      Err(err) => json!({ "error": format!("{port}: {err}") }),
   }
}

fn poll(instance: &mut Instance, _: Value) -> Value {
   let events: Vec<String> = lock(&instance.queue).drain(..).collect();
   let media = lock(&instance.shared.media);
   json!({
      "events": events,
      "discord": *lock(&instance.shared.discord),
      "media": { "seq": media.0, "titles": media.1 },
   })
}

fn activity(instance: &mut Instance, mut arg: Value) -> Value {
   let activity = arg["activity"].take();
   // Stays on while a closed tab's status is hidden, so a session that returns restores it.
   instance.shared.showing.store(true, Ordering::Release);
   *lock(&instance.shared.desired) = arg["client_id"].as_str().map(|id| (id.to_owned(), activity));
   Value::Null
}

macro_rules! export {
   ($name:ident, $handler:ident) => {
      /// # Safety
      ///
      /// Called by Sunbird with a valid argument and reply slot.
      #[unsafe(no_mangle)]
      pub unsafe extern "C" fn $name(arg: *const u8, len: usize, reply: Reply, slot: *mut c_void) {
         // SAFETY: forwarded from Sunbird.
         unsafe { answer(arg, len, reply, slot, $handler) };
      }
   };
}

export!(sws_start, start);
export!(sws_poll, poll);
export!(sws_activity, activity);
