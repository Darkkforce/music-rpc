# Manual test

Fill in with the results of your test.

- Date:
- Windows (run `winver`):
- Discord Phoenix (build number, at the bottom of the settings):
- Sunbird (version):
- Browser and version:
- Web Scrobbler (version):

## First: test the DLL without Discord
Close Discord completely and run `smoke.exe <dll file>` (built from `native/smoke.c`). Every line should start with `ok`.
(The test uses port 5757 and a fake `discord-ipc-0`.)

## In Discord (check the status from a second account)
| # | Step | Expected | OK? |
|---|---|---|---|
| 1 | Install and allow native code | "State and errors" shows port 5757 | |
| 2 | Play a song | Song, artist, cover and time | |
| 3 | Pause | Status clears | |
| 4 | Resume | Status returns with the right time | |
| 5 | Skip songs several times, quickly | Ends on the right song | |
| 6 | Close the tab while playing | Clears in about 12 s | |
| 7 | Let a song end with no next one | Clears up to 15 s after the end | |
| 8 | Disable the plugin | Status clears; `netstat -ano \| findstr 5757` is empty | |
| 9 | Enable it again | Works again on the same port | |
| 10 | On a web page, in the console: `fetch('http://127.0.0.1:5757',{method:'POST',mode:'no-cors',body:'x'})` | Status does not change | |
| 11 | Change the language and the port | Texts change; the new port responds | |
| 12 | Repeat 2 and 3 in Firefox, if you use it | Same result | |

## Version 0.2.0: profile button and sources
Start with no new setting filled in and repeat steps 1 to 7: nothing should differ.

| # | Step | Expected | OK? |
|---|---|---|---|
| 13 | Update from 0.1.0 | Sunbird asks for the network (HTTP) permission; after allowing, steps 2 to 4 work | |
| 14 | Choose Last.fm in "Profile button", enter the user, play a song | A second account sees the button and it opens the right profile | |
| 15 | Same with ListenBrainz, then Libre.fm (use a user name with a space or accent if you have one) | Right profile page | |
| 16 | Set "Profile button" to None | Button disappears | |
| 17 | Switch the language to English and back | Button and settings show only the chosen language | |
| 18 | Source ListenBrainz, enter the user, play something that sends "playing now" | Track within about 15 s; no progress bar | |
| 19 | Stop the music | Status clears once ListenBrainz drops "playing now" (within about 10 s of that) | |
| 20 | Type a user that does not exist | "State and errors" says the user was not found | |
| 21 | Source Last.fm, enter user and key, play | Track within about 1 minute; cover if Last.fm has one | |
| 22 | Stop the music | Status clears within about 30 s of Last.fm dropping "now playing" | |
| 23 | Enter a wrong key | "State and errors" says the key is invalid or refused | |
| 24 | Disconnect the network for 2 minutes, then reconnect | Status clears, then returns (retries take up to 5 minutes) | |
| 25 | Back to Web Scrobbler, play | Works as before, with time bar | |
| 26 | Press "powered by AudioScrobbler" | last.fm opens | |
| 27 | Restart Discord | Source, users and key are still there | |

### Check the Last.fm reply fields
The JSON field names were assumed (the official sample is XML). While a song plays, run the line below with your user and key, and do not share the key.

```sh
curl "https://ws.audioscrobbler.com/2.0/?method=user.getrecenttracks&user=USER&api_key=KEY&format=json&limit=1&extended=1"
```

Expected: `recenttracks.track[0]` with `name`, `url`, `artist.name`, `artist.url`, `album."#text"`, `image[]."#text"` and `"@attr".nowplaying = "true"`.

## Version 0.3.0: links in the status
Clickable fields may only work for others, so check them from a second account.

| # | Step | Expected | OK? |
|---|---|---|---|
| 28 | Web Scrobbler, play a song Last.fm knows | Title and artist open their Last.fm pages; never the streaming site | |
| 29 | Same, with an album that has a cover | The cover opens the Last.fm album page (needs `albumUrl`; if not clickable, note it) | |
| 30 | A song Last.fm does not know, or with a very long name | No wrong link; the status still shows | |
| 31 | Turn "Links in the status" off, then on | Links disappear and return; the text stays | |
| 32 | Source ListenBrainz, a player that sends MBIDs | Title opens MusicBrainz; artist and cover open ListenBrainz | |
| 33 | Source ListenBrainz, a player that sends no MBIDs | Status without links | |
| 34 | Source Last.fm | Title and artist clickable, cover not | |
| 35 | Profile button set together with links | Both work | |
