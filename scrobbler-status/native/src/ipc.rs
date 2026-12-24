// SPDX-License-Identifier: EUPL-1.2
//! Discord's local RPC: https://docs.discord.com/developers/topics/rpc#rpc-over-ipc

use std::{
   io::{self, Read, Write},
   thread,
   time::{Duration, Instant},
};

use serde_json::{Value, json};

pub const HANDSHAKE: u32 = 0;
pub const FRAME: u32 = 1;
pub const CLOSE: u32 = 2;
pub const PING: u32 = 3;
pub const PONG: u32 = 4;

pub trait Pipe: Read + Write {
   /// Bytes that can be read without blocking.
   fn available(&mut self) -> io::Result<usize>;
}

pub fn send(pipe: &mut impl Write, op: u32, payload: &[u8]) -> io::Result<()> {
   let mut frame = Vec::with_capacity(8 + payload.len());
   frame.extend(op.to_le_bytes());
   frame.extend(u32::try_from(payload.len()).map_err(io::Error::other)?.to_le_bytes());
   frame.extend(payload);
   pipe.write_all(&frame)?;
   pipe.flush()
}

fn fill(pipe: &mut impl Pipe, into: &mut [u8], deadline: Instant) -> io::Result<()> {
   let mut done = 0;
   while done < into.len() {
      let ready = pipe.available()?.min(into.len() - done);
      if ready == 0 {
         if Instant::now() >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
         }
         thread::sleep(Duration::from_millis(10));
         continue;
      }
      pipe.read_exact(&mut into[done..done + ready])?;
      done += ready;
   }
   Ok(())
}

pub fn receive(pipe: &mut impl Pipe, wait: Duration) -> io::Result<(u32, Value)> {
   let deadline = Instant::now() + wait;
   let mut head = [0; 8];
   fill(pipe, &mut head, deadline)?;
   let op = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
   let length = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
   if length > 1 << 20 {
      return Err(io::ErrorKind::InvalidData.into());
   }
   let mut payload = vec![0; length];
   fill(pipe, &mut payload, deadline)?;
   Ok((op, serde_json::from_slice(&payload).unwrap_or_default()))
}

/// The next `FRAME`, answering pings. A `CLOSE` or an `ERROR` event is an error with Discord's
/// message.
fn reply(pipe: &mut impl Pipe) -> io::Result<Value> {
   loop {
      let (op, body) = receive(pipe, Duration::from_secs(3))?;
      let refused = |kind, message: &Value| {
         io::Error::new(kind, message.as_str().unwrap_or("refused").to_owned())
      };
      match op {
         FRAME if body["evt"] == "ERROR" => return Err(refused(io::ErrorKind::InvalidInput, &body["data"]["message"])),
         FRAME => return Ok(body),
         CLOSE => return Err(refused(io::ErrorKind::ConnectionAborted, &body["message"])),
         PING => send(pipe, PONG, body.to_string().as_bytes())?,
         _ => {},
      }
   }
}

pub fn handshake(pipe: &mut impl Pipe, client_id: &str) -> io::Result<()> {
   send(pipe, HANDSHAKE, json!({ "v": 1, "client_id": client_id }).to_string().as_bytes())?;
   reply(pipe).map(drop)
}

/// `Value::Null` clears.
pub fn frame(activity: &Value, pid: u32, nonce: u64) -> Vec<u8> {
   json!({ "cmd": "SET_ACTIVITY", "args": { "pid": pid, "activity": activity }, "nonce": nonce.to_string() })
      .to_string()
      .into_bytes()
}

pub fn set_activity(pipe: &mut impl Pipe, activity: &Value, nonce: u64) -> io::Result<()> {
   send(pipe, FRAME, &frame(activity, std::process::id(), nonce))?;
   reply(pipe).map(drop)
}

#[cfg(test)]
mod tests {
   use super::*;

   #[derive(Default)]
   struct Fake {
      input:  std::collections::VecDeque<u8>,
      output: Vec<u8>,
   }
   impl Read for Fake {
      fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> { self.input.read(buf) }
   }
   impl Write for Fake {
      fn write(&mut self, buf: &[u8]) -> io::Result<usize> { self.output.write(buf) }
      fn flush(&mut self) -> io::Result<()> { Ok(()) }
   }
   impl Pipe for Fake {
      fn available(&mut self) -> io::Result<usize> { Ok(self.input.len()) }
   }

   fn answering(op: u32, body: &str) -> Fake {
      let mut wire = Vec::new();
      send(&mut wire, op, body.as_bytes()).unwrap();
      Fake { input: wire.into(), output: Vec::new() }
   }

   #[test]
   fn handshake_frame() {
      let mut pipe = answering(FRAME, r#"{"evt":"READY"}"#);
      handshake(&mut pipe, "123").unwrap();
      assert_eq!(&pipe.output[..4], &[0; 4]);
      assert_eq!(pipe.output[4] as usize, pipe.output.len() - 8);
   }

   #[test]
   fn discord_errors_are_reported() {
      let mut pipe = answering(CLOSE, r#"{"code":4000,"message":"Invalid Client ID"}"#);
      assert_eq!(handshake(&mut pipe, "1").unwrap_err().to_string(), "Invalid Client ID");
   }

   #[test]
   fn a_refused_command_is_told_apart_from_a_lost_pipe() {
      let mut pipe = answering(FRAME, r#"{"evt":"ERROR","data":{"message":"bad image"}}"#);
      assert_eq!(set_activity(&mut pipe, &Value::Null, 1).unwrap_err().kind(), io::ErrorKind::InvalidInput);
   }

   #[test]
   fn null_clears() {
      let body: Value = serde_json::from_slice(&frame(&Value::Null, 7, 1)).unwrap();
      assert!(body["args"]["activity"].is_null());
      assert_eq!(body["args"]["pid"], 7);
   }
}
