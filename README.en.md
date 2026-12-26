# music-rpc

[Português](README.md) | **English**

<img width="397" height="148" alt="image" src="https://github.com/user-attachments/assets/513bb6a0-0989-410b-85a3-d1ebfdfa6c30" />

Show what you're listening to in your browser on Discord, **without Last.fm Pro**.

music-rpc is a lightweight Windows program (about 2 MB of memory) that sits in the system tray, receives the song from the [Web Scrobbler](https://webscrobbler.com/) extension and publishes it on your Discord profile (Rich Presence).

```
Web Scrobbler  ──►  music-rpc (on your PC)  ──►  Discord
```

## Program or plugin?

| | Program (`.exe`) | Sunbird plugin (experimental) |
| --- | --- | --- |
| Runs | In the Windows tray | Inside Discord Phoenix |
| Settings | `config.toml` and tray menu | Application ID, port and language |
| Music sources | Web Scrobbler, Last.fm, ListenBrainz | Web Scrobbler, ListenBrainz or Last.fm (own key) |

Use **only one at a time**, since both use port `5757`.

## Features

- "Listening" status with song, artist, album and cover, when available
- Progress bar
- Updates when the song changes; clears when you pause or close the tab
- English and Portuguese
- No password, API key or public profile needed in the default mode

## Installing the program

You need 64-bit Windows, the Discord desktop app and Web Scrobbler.

1. Download the latest `.zip` from **Releases** and extract it into a permanent folder.
2. Create an app in the [Discord Developer Portal](https://discord.com/developers/applications) and copy the **Application ID**.
3. Open `config.toml`, fill in `application_id` and set `language = "en"`.
4. Run `music-rpc.exe`. An icon appears next to the clock (maybe inside the `^` arrow).
5. In Web Scrobbler options, go to **Accounts → Webhook**, type a name, use the URL `http://127.0.0.1:5757` and click **Add Webhook**.
6. Reload the music tab and press play.

> The executable is not signed, so SmartScreen may warn you the first time.

## Tray menu

Current song, show on Discord, start with Windows, open settings, reload settings, how to connect Web Scrobbler, switch language and quit. Put an `icone.ico` file next to the program to change the tray icon.

## Settings

All options are listed in [`config.example.toml`](config.example.toml). After editing `config.toml`, click **Reload settings**.

## Sunbird plugin (experimental)

You need 64-bit Windows, [Discord Phoenix](https://sunbird.tools/phoenix/) with [Sunbird](https://sunbird.tools/). By default the music comes from Web Scrobbler in your browser; ListenBrainz or Last.fm (your own key, requires Last.fm Pro) also work.

> Modifying the Discord client is against its Terms of Service. Use the plugin at your own risk.

1. Quit `music-rpc.exe` and disable the old plugin (`music-rpc.js`) if they are running.
2. Download `scrobbler-status.wasm` from **Releases**.
3. In Discord, open **Settings → Sunbird** and install the file.
4. Accept the **native code** and **network access (HTTP)** permissions. The plugin downloads the DLL from the release and checks its hash.
5. Fill in the **Application ID** and follow the plugin's **usage guide**.

When the source provides the address, the song, artist and cover are clickable. The settings also let you choose the music source and add a button to your profile (Last.fm, ListenBrainz or Libre.fm). See the [plugin documentation](scrobbler-status/README.en.md).

## Limitations

- Only songs recognized by Web Scrobbler show up.
- Seeking without pausing leaves the progress bar off until the next pause or track.
- Closed-tab detection needs the site to appear in the Windows media controls.
- Songs that started while the program was closed only show after pause and play.
- With the Sunbird plugin, the status may take a few more seconds to update compared to the app.

## Privacy

The program listens only on `127.0.0.1` and rejects requests from web pages. Song details are sent to Discord, so anyone who can see your activity sees them. The program saves the last song locally in `estado.json`, so the status comes back after a restart, and is deleted when you pause.

## Building

```sh
cargo test
cargo build --release
```

## Credits and license

The plugin in `scrobbler-status` is separate code under [EUPL-1.2](scrobbler-status/LICENSE). The rest of the repository is described below.

Based on the **MusicRichPresence** plugin from [Vencord](https://github.com/Vendicated/Vencord) (Copyright © Sofia Lima, Vendicated and contributors). Licensed under [GPL-3.0-or-later](LICENSE). Not affiliated with Discord, Last.fm, ListenBrainz or Web Scrobbler.
