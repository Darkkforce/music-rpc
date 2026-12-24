# scrobbler-status

[Português](README.md) | **English**

A [Sunbird](https://sunbird.tools/) plugin for Windows that shows the music recognized by [Web Scrobbler](https://webscrobbler.com/) as your Discord status. No Last.fm Pro and no separate app.

```
Web Scrobbler  ──►  scrobbler-status  ──►  Discord status
```

## Requirements

- Windows x86-64
- Discord Phoenix with Sunbird
- The Web Scrobbler browser extension

> Modifying the Discord client is against its Terms of Service. Use this plugin at your own risk.

## Installation

1. Quit any other program or plugin using port `5757`, such as `music-rpc.exe`.
2. Download `scrobbler-status.wasm` from the [Releases](https://github.com/Darkkforce/music-rpc/releases) page.
3. In Discord, open **Settings → Sunbird** and install the file.
4. Allow **native code** when asked. The plugin downloads its DLL and checks the SHA-256.
5. Enter your **Application ID**, created in the [Discord Developer Portal](https://discord.com/developers/applications).
6. In Web Scrobbler, go to **Accounts → Webhook** and add `http://127.0.0.1:5757`.
7. Reload the music tab and press play.

## Settings

| Setting | Description |
| --- | --- |
| Application ID | Your Discord application ID (required) |
| Port | Local port for the webhook (default `5757`, minimum `1024`) |
| Language | Portuguese or English |
| Usage guide | Step-by-step instructions |
| State and errors | Server, Discord connection and current track |

## Behavior

- The status appears when a song starts or resumes, and clears when you pause.
- It is removed 15 seconds after the expected end of the track. Without a known duration, after 10 minutes, unless Windows still shows the media.
- If you close the tab, it clears after about 12 seconds, as long as Windows had listed the song in its media controls.
- Updates are limited to 5 every 20 seconds.

## How it works

The rules, timing and languages run in WebAssembly (`src/`). A small native DLL (`native/`) does only what the sandbox cannot: listening on localhost, talking to Discord's local RPC pipe and reading Windows media sessions.

## Privacy and security

The server listens only on `127.0.0.1` and accepts requests from browser extensions, which blocks web pages. Other extensions, or a local program that forges the request headers, could still send data. Track details are sent to Discord, and the cover is an external URL provided by Web Scrobbler.

## Limitations

- Seeking does not send an event, so the progress bar may be off.
- With two Discord clients open, the status may go to the other one.
- A song that started before the plugin was running appears only after you pause and play.
- If the port is busy, choose another one and update the URL in Web Scrobbler.

## Building

Built inside a clone of [Sunbird](https://github.com/sunbird-tools/sunbird) at commit `6d4f465`:

1. Copy this folder to `plugins/scrobbler-status`.
2. Copy `clone-sunbird/scrobbler_status.rs` to `crates/plugin-harness/tests/plugins/` and apply `clone-sunbird/workspace.patch`.
3. Build the DLL and the plugin:

```sh
cd plugins/scrobbler-status/native
cargo build --release --target x86_64-pc-windows-msvc
cd ../../..
cargo run -p plugin-pack -- plugins/scrobbler-status --out dist/
```

If you rebuild the DLL, publish it, write its SHA-256 to `native.sha256`, update `LIBRARY_URL` in `src/plugin.rs` and rebuild the plugin.

## License

[EUPL-1.2](LICENSE). Sources consulted during development are listed in [SOURCES.md](SOURCES.md).
