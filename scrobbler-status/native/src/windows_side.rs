// SPDX-License-Identifier: EUPL-1.2
//! The named pipe and the media sessions.
//! https://learn.microsoft.com/uwp/api/windows.media.control.globalsystemmediatransportcontrolssessionmanager
//! https://learn.microsoft.com/windows/win32/api/namedpipeapi/nf-namedpipeapi-peeknamedpipe

use std::{
   fs::{File, OpenOptions},
   io::{self, Read, Write},
   os::windows::io::AsRawHandle,
};

use windows::{
   Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager,
   Win32::{Foundation::HANDLE, System::Pipes::PeekNamedPipe},
};

use crate::ipc::Pipe;

pub struct Named(File);

impl Named {
   pub fn open() -> io::Result<Self> {
      let mut last = io::Error::from(io::ErrorKind::NotFound);
      for n in 0..10 {
         match OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{n}")) {
            Ok(file) => return Ok(Self(file)),
            Err(err) => last = err,
         }
      }
      Err(last)
   }
}

impl Read for Named {
   fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
      self.0.read(buf)
   }
}

impl Write for Named {
   fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
      self.0.write(buf)
   }

   // Not `FlushFileBuffers`, which waits for the server to read.
   fn flush(&mut self) -> io::Result<()> {
      Ok(())
   }
}

impl Pipe for Named {
   fn available(&mut self) -> io::Result<usize> {
      let mut available = 0;
      // SAFETY: the handle is open for as long as `self.0` lives.
      unsafe {
         PeekNamedPipe(HANDLE(self.0.as_raw_handle()), None, 0, None, Some(&mut available), None)
      }
      .map_err(io::Error::other)?;
      Ok(available as usize)
   }
}

/// The titles of every media session Windows knows.
pub fn media_titles() -> windows::core::Result<Vec<String>> {
   let manager = Manager::RequestAsync()?.join()?;
   let mut titles = Vec::new();
   for session in manager.GetSessions()? {
      // A session can vanish between the list and the query.
      if let Ok(media) = session.TryGetMediaPropertiesAsync().and_then(|op| op.join()) {
         titles.push(media.Title()?.to_string());
      }
   }
   Ok(titles)
}
