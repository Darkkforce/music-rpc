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
