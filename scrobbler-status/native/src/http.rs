// SPDX-License-Identifier: EUPL-1.2
//! The webhook receiver, on 127.0.0.1 only.

use std::{
   collections::VecDeque,
   io::{self, Read, Write},
   net::{Ipv4Addr, TcpListener, TcpStream},
   sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}},
   thread::{self, JoinHandle},
   time::{Duration, Instant},
};

const MAX_HEAD: usize = 16 * 1024;
const MAX_BODY: usize = 1024 * 1024;
const MAX_QUEUE: usize = 64;

pub type Queue = Arc<Mutex<VecDeque<String>>>;

/// Web pages send their `http(s)` origin, or `null` when sandboxed.
fn extension(origin: &str) -> bool {
   ["chrome-extension://", "moz-extension://", "safari-web-extension://"]
      .iter()
      .any(|scheme| origin.strip_prefix(scheme).is_some_and(|id| !id.is_empty()))
}

fn answer(stream: &mut TcpStream, status: &str, cors: Option<&str>) -> io::Result<()> {
   let cors = cors.map_or_else(String::new, |origin| {
      format!(
         "Access-Control-Allow-Origin: {origin}\r\nAccess-Control-Allow-Methods: POST\r\n\
          Access-Control-Allow-Headers: content-type\r\n\
          Access-Control-Allow-Private-Network: true\r\nVary: Origin\r\n"
      )
   });
   write!(stream, "HTTP/1.1 {status}\r\n{cors}Content-Length: 0\r\nConnection: close\r\n\r\n")
}

/// Bytes read before the deadline, which bounds a client that trickles.
fn more(stream: &mut TcpStream, into: &mut Vec<u8>, deadline: Instant) -> io::Result<()> {
   let mut chunk = [0; 4096];
   if Instant::now() >= deadline {
      return Err(io::ErrorKind::TimedOut.into());
   }
   match stream.read(&mut chunk)? {
      0 => Err(io::ErrorKind::UnexpectedEof.into()),
      n => {
         into.extend_from_slice(&chunk[..n]);
         Ok(())
      },
   }
}

fn serve(mut stream: TcpStream, port: u16, queue: &Queue) -> io::Result<()> {
   stream.set_nonblocking(false)?;
   stream.set_read_timeout(Some(Duration::from_millis(500)))?;
   stream.set_write_timeout(Some(Duration::from_millis(500)))?;
   let deadline = Instant::now() + Duration::from_secs(2);
   let mut data = Vec::new();
   let end = loop {
      if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
         break at + 4;
      }
      if data.len() > MAX_HEAD {
         return answer(&mut stream, "431 Request Header Fields Too Large", None);
      }
      more(&mut stream, &mut data, deadline)?;
   };
   let head = String::from_utf8_lossy(&data[..end]).into_owned();
   let mut lines = head.split("\r\n");
   let method = lines.next().and_then(|l| l.split(' ').next()).unwrap_or_default();
   let (mut origin, mut host, mut length) = (None, "", None);
   for (name, value) in lines.filter_map(|l| l.split_once(':')) {
      let value = value.trim();
      if name.eq_ignore_ascii_case("origin") {
         origin = Some(value);
      } else if name.eq_ignore_ascii_case("host") {
         host = value;
      } else if name.eq_ignore_ascii_case("content-length") {
         length = value.parse::<usize>().ok();
      }
   }
   // The Host check stops a DNS name rebound to 127.0.0.1.
   let local = host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}");
   let Some(origin) = origin.filter(|o| local && extension(o)) else {
      return answer(&mut stream, "403 Forbidden", None);
   };
   match method {
      "OPTIONS" => answer(&mut stream, "204 No Content", Some(origin)),
      "POST" => {
         let Some(length) = length.filter(|&n| n <= MAX_BODY) else {
            return answer(&mut stream, "413 Content Too Large", Some(origin));
         };
         while data.len() < end + length {
            more(&mut stream, &mut data, deadline)?;
         }
         let body = String::from_utf8_lossy(&data[end..end + length]).into_owned();
         let mut queue = queue.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
         if queue.len() >= MAX_QUEUE {
            queue.pop_front();
         }
         queue.push_back(body);
         drop(queue);
         answer(&mut stream, "200 OK", Some(origin))
      },
      _ => answer(&mut stream, "405 Method Not Allowed", Some(origin)),
   }
}

pub struct Server {
   stop:   Arc<AtomicBool>,
   thread: Option<JoinHandle<()>>,
   pub port: u16,
}

impl Server {
   pub fn start(port: u16, queue: Queue) -> io::Result<Self> {
      let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
      listener.set_nonblocking(true)?;
      let port = listener.local_addr()?.port();
      let stop = Arc::new(AtomicBool::new(false));
      let stopped = stop.clone();
      let thread = thread::Builder::new().name("sws-http".into()).spawn(move || {
         while !stopped.load(Ordering::Acquire) {
            match listener.accept() {
               Ok((stream, _)) => drop(serve(stream, port, &queue)),
               Err(_) => thread::sleep(Duration::from_millis(50)),
            }
         }
      })?;
      Ok(Self { stop, thread: Some(thread), port })
   }
}

/// Joins, so the port is free when this returns.
impl Drop for Server {
   fn drop(&mut self) {
      self.stop.store(true, Ordering::Release);
      if let Some(thread) = self.thread.take() {
         let _ = thread.join();
      }
   }
}

#[cfg(test)]
mod tests {
   use super::*;

   fn send(port: u16, method: &str, origin: Option<&str>, host: &str, body: &str) -> String {
      let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
      let origin = origin.map_or_else(String::new, |o| format!("Origin: {o}\r\n"));
      write!(stream, "{method} / HTTP/1.1\r\nHost: {host}:{port}\r\n{origin}Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
      let mut reply = String::new();
      let _ = stream.read_to_string(&mut reply);
      reply.split("\r\n").next().unwrap_or_default().to_owned()
   }

   #[test]
   fn accepts_extensions_refuses_pages_and_frees_the_port() {
      let queue = Queue::default();
      let server = Server::start(0, queue.clone()).unwrap();
      let port = server.port;
      for origin in ["chrome-extension://abc", "moz-extension://abc"] {
         assert_eq!(send(port, "POST", Some(origin), "127.0.0.1", "{}"), "HTTP/1.1 200 OK");
      }
      assert_eq!(send(port, "OPTIONS", Some("moz-extension://abc"), "localhost", ""), "HTTP/1.1 204 No Content");
      for origin in [Some("https://evil.example"), Some("http://127.0.0.1"), Some("null"), None] {
         assert!(send(port, "POST", origin, "127.0.0.1", "").contains("403"), "{origin:?}");
      }
      assert!(send(port, "POST", Some("chrome-extension://abc"), "evil.example", "").contains("403"));
      assert_eq!(queue.lock().unwrap().len(), 2);
      drop(server);
      TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
   }
}
