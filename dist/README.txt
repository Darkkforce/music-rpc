music-rpc: show what you play in your browser on Discord (Windows 64-bit)

1. Create an app at https://discord.com/developers/applications and copy the
   Application ID.
2. Open config.toml in Notepad, fill in application_id and set language = "en".
3. Run music-rpc.exe. An icon appears next to the clock (maybe inside the ^ arrow).
4. In Web Scrobbler options: Accounts > Webhook. Type a name, use the URL
   http://127.0.0.1:5757 and click Add Webhook.
5. Reload the music tab and press play.

Click the icon to see the song, turn the status off, start with Windows, open or
reload settings, switch language and quit.

License: GPL-3.0-or-later. Based on Vencord's MusicRichPresence plugin.
Source: https://github.com/Darkkforce/music-rpc
