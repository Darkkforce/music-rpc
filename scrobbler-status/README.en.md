# scrobbler-status

[Português](README.md) | **English**

A [Sunbird](https://sunbird.tools/) plugin for Windows that shows the music you are listening to as your Discord status. By default it comes from [Web Scrobbler](https://webscrobbler.com/), with no Last.fm Pro and no separate app. ListenBrainz or Last.fm can be used as the source instead.

```
Web Scrobbler, ListenBrainz or Last.fm  ──►  scrobbler-status  ──►  Discord status
```

## Requirements

- Windows x86-64
- Discord Phoenix with Sunbird
- Depending on the source: the Web Scrobbler browser extension; or a ListenBrainz user; or a Last.fm user with your own API key (requires Last.fm Pro)

> Modifying the Discord client is against its Terms of Service. Use this plugin at your own risk.

## Installation

1. Quit any other program or plugin using port `5757`, such as `music-rpc.exe`.
2. Download `scrobbler-status.wasm` from the [Releases](https://github.com/Darkkforce/music-rpc/releases) page.
3. In Discord, open **Settings → Sunbird** and install the file.
4. Allow **native code** and **network access (HTTP)** when asked. The plugin downloads its DLL and checks the SHA-256. Coming from 0.1.0, you need to approve the network permission, which is new.
5. Enter your **Application ID**, created in the [Discord Developer Portal](https://discord.com/developers/applications).
6. In Web Scrobbler, go to **Accounts → Webhook** and add `http://127.0.0.1:5757`.
7. Reload the music tab and press play.

## Settings

| Setting | Description |
| --- | --- |
| Application ID | Your Discord application ID (required) |
| Music source | Web Scrobbler (default), ListenBrainz or Last.fm |
| ListenBrainz user | Only with the ListenBrainz source |
| Last.fm user and API key | Only with the Last.fm source |
| Profile button | None (default), Last.fm, ListenBrainz or Libre.fm |
| Profile user | Shown once a service is chosen |
| Links in the status | Clickable title, artist and cover (on by default) |
| Port | Web Scrobbler only. Local port for the webhook (default `5757`, minimum `1024`) |
| Language | Portuguese or English |
| Usage guide | Step-by-step instructions |
| State and errors | Server or query result, Discord connection and current track |
| powered by AudioScrobbler | Last.fm source only: opens Last.fm |

## Profile button

With a service and a user filled in, the status gets a button to the public profile (`last.fm/user/…`, `listenbrainz.org/user/…` or `libre.fm/user/…`). According to Discord's documentation, others see the button, you do not. It works with any source and sends no requests to the service.

## ListenBrainz and Last.fm sources

- The program that submits your music must send "playing now". A scrobble at the end of the track is not enough.
- There is no progress bar, because the plugin does not know when the track started.
- ListenBrainz: asked every 10 s while playing and 15 s otherwise. The `X-RateLimit-*` headers are honored. A cover appears only if the reply carries `mbid_mapping`.
- Last.fm: asked every 30 s while playing and 60 s otherwise.
- One failed request keeps the status; two in a row clear it. Retries space out up to 5 minutes.
- Unknown user or refused key: the plugin stops asking until you change the setting. See "State and errors".
- Without an Application ID nothing is asked.

## Links in the status

The title opens the track's page, the second line the artist's and the cover the album's. Addresses are never built from names, and the site the music plays on is never used. Without a valid address or identifier, or past 256 characters, the field is not clickable.

| Source | Track | Artist | Album (on the cover) |
|---|---|---|---|
| Web Scrobbler | Last.fm `trackUrl` | Last.fm `artistUrl` | Last.fm `albumUrl`, if sent |
| Last.fm | address in the reply | address in the reply | none: the reply has no album address |
| ListenBrainz | MusicBrainz, from `recording_mbid` | ListenBrainz, from the first `artist_mbids` | ListenBrainz, from `release_group_mbid` |

For Web Scrobbler and Last.fm only `last.fm/music/…` pages count. A ListenBrainz track opens on MusicBrainz because I found no documentation of a track page on ListenBrainz. The cover is clickable only when there is a cover.

## Behavior

For Web Scrobbler:

- The status appears when a song starts or resumes, and clears when you pause.
- It is removed 15 seconds after the expected end of the track. Without a known duration, after 10 minutes, unless Windows still shows the media.
- If you close the tab, it clears after about 12 seconds, as long as Windows had listed the song in its media controls.

For every source, updates are limited to 5 every 20 seconds.

## How it works

The rules, timing and languages run in WebAssembly (`src/`). A small native DLL (`native/`) does only what the sandbox cannot: listening on localhost, talking to Discord's local RPC pipe and reading Windows media sessions. ListenBrainz and Last.fm are asked through Sunbird's own HTTP; the DLL did not change in 0.2.0 or 0.3.0.

## Privacy and security

The server listens only on `127.0.0.1` and accepts requests from browser extensions, which blocks web pages. Other extensions, or a local program that forges the request headers, could still send data. Track details are sent to Discord, and the cover is an external URL provided by the chosen source.

Sunbird's network permission covers any site. The plugin only asks `api.listenbrainz.org` (ListenBrainz source) and `ws.audioscrobbler.com` (Last.fm source), follows no redirects, and opens `last.fm` in the browser if you press the credit button. The `User-Agent` names the plugin and this repository's address.

The Last.fm key is masked on screen and travels in the request URL, always over HTTPS. It is stored with Sunbird's settings on your computer; I found no encryption in the Sunbird code I read, so do not share those files.

## Limitations

- Seeking does not send an event, so the progress bar may be off.
- With two Discord clients open, the status may go to the other one.
- A song that started before the plugin was running appears only after you pause and play.
- If the port is busy, choose another one and update the URL in Web Scrobbler.
- Switching from Web Scrobbler to another source while the plugin runs leaves the local server open (and ignored) until you disable the plugin or restart Discord.
- After a user or key change, asking resumes about 2 seconds later.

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

The DLL only needs rebuilding if `native/` changes.

### Tests

```sh
(cd plugins/scrobbler-status && cargo test)
nu scripts/test-plugins.nu --windows <path to Discord.exe> scrobbler_status
```

Use `--windows`. With another client the harness skips this plugin and reports "ok" without running anything. There is also an end-to-end test for Linux in `clone-sunbird/e2e/`.

If you rebuild the DLL, publish it, write its SHA-256 to `native.sha256`, update `LIBRARY_URL` in `src/plugin.rs` and rebuild the plugin.

## License

[EUPL-1.2](LICENSE). Sources consulted during development are listed in [SOURCES.md](SOURCES.md).
