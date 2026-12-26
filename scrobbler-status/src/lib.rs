// SPDX-License-Identifier: EUPL-1.2
//! Shows the track you are listening to as the Discord activity. The sandbox cannot listen on a
//! port, open Discord's IPC pipe or read Windows' media controls, so `native/` does only that.
//! ListenBrainz and Last.fm are asked through Sunbird's own HTTP grant.

pub mod links;
pub mod online;
pub mod player;
pub mod text;

#[cfg(target_family = "wasm")]
mod plugin;
