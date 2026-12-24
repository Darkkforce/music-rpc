// SPDX-License-Identifier: EUPL-1.2
//! Shows the track Web Scrobbler reports as the Discord activity. The sandbox cannot listen on a
//! port, open Discord's IPC pipe or read Windows' media controls, so `native/` does only that.

pub mod player;
pub mod text;

#[cfg(target_family = "wasm")]
mod plugin;
