// SPDX-License-Identifier: EUPL-1.2
//! The three things the wasm sandbox cannot do. Everything that decides what to show lives in
//! the plugin. ABI: `crates/runtime/src/native.rs` in sunbird-tools/sunbird.

pub mod http;
pub mod ipc;
#[cfg(windows)]
mod windows_side;

#[cfg(windows)]
mod exports;
