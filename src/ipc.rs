//! Cliente mínimo do RPC local do Discord: `\\.\pipe\discord-ipc-N` no Windows,
//! socket Unix nos demais (usado nos testes).

use crate::lang::tr;
use serde_json::{json, Value};
use std::io::{self, Read, Write};

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

#[cfg(windows)]
type Stream = std::fs::File;
#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;

#[cfg(windows)]
fn open(index: u8) -> io::Result<Stream> {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(format!(r"\\.\pipe\discord-ipc-{index}"))
}

#[cfg(unix)]
fn open(index: u8) -> io::Result<Stream> {
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let stream = Stream::connect(format!("{dir}/discord-ipc-{index}"))?;
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    Ok(stream)
}

pub struct Client {
    stream: Stream,
    nonce: u64,
}

impl Client {
    pub fn connect(application_id: &str) -> io::Result<Self> {
        let stream = (0..10)
            .find_map(|i| open(i).ok())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, tr("o Discord está aberto?", "is Discord running?")))?;
        let mut client = Self { stream, nonce: 0 };
        client.send(HANDSHAKE, &json!({ "v": 1, "client_id": application_id }))?;
        client.response()?;
        Ok(client)
    }

    /// `None` limpa a atividade.
    pub fn set_activity(&mut self, activity: Option<&Value>) -> io::Result<()> {
        self.nonce += 1;
        let command = json!({
            "cmd": "SET_ACTIVITY",
            "args": { "pid": std::process::id(), "activity": activity },
            "nonce": self.nonce.to_string(),
        });
        self.send(FRAME, &command)?;
        self.response()
    }

    fn send(&mut self, opcode: u32, payload: &Value) -> io::Result<()> {
        let body = payload.to_string();
        let mut frame = Vec::with_capacity(8 + body.len());
        frame.extend_from_slice(&opcode.to_le_bytes());
        frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
        frame.extend_from_slice(body.as_bytes());
        self.stream.write_all(&frame)
    }

    fn receive(&mut self) -> io::Result<(u32, Value)> {
        let mut header = [0; 8];
        self.stream.read_exact(&mut header)?;
        let opcode = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
        let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        if length > 1 << 20 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, tr("resposta grande demais", "response too large")));
        }
        let mut body = vec![0; length];
        self.stream.read_exact(&mut body)?;
        Ok((opcode, serde_json::from_slice(&body)?))
    }

    /// Um erro do Discord sobre a atividade vira `InvalidInput`, e a conexão continua válida.
    fn response(&mut self) -> io::Result<()> {
        loop {
            let (opcode, body) = self.receive()?;
            match opcode {
                PING => self.send(PONG, &body)?,
                CLOSE => {
                    return Err(io::Error::new(
                        io::ErrorKind::ConnectionAborted,
                        format!("{}: {body}", tr("o Discord fechou a conexão", "Discord closed the connection")),
                    ))
                }
                FRAME if body["evt"] == "ERROR" => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("{}: {}", tr("o Discord recusou", "Discord rejected it"), body["data"]),
                    ))
                }
                FRAME => return Ok(()),
                _ => {}
            }
        }
    }
}
