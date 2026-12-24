# Sources

Opened during development (December 2026):

- Web Scrobbler, Webhook API: https://github.com/web-scrobbler/web-scrobbler/wiki/Webhook-API
- Discord, RPC (IPC, handshake, opcodes, SET_ACTIVITY): https://docs.discord.com/developers/topics/rpc
- Discord, Gateway events (activity object; 5 updates per 20 s): https://docs.discord.com/developers/events/gateway-events
- Sunbird (README, `wit/`, `crates/sdk`, `crates/sdk-macros`, `crates/runtime`, `crates/loader`, `crates/plugin-harness`), commit 6d4f465: https://github.com/sunbird-tools/sunbird
- Microsoft, search results about the system media controls: https://learn.microsoft.com/en-us/uwp/api/windows.media.control.globalsystemmediatransportcontrolssession.trygetmediapropertiesasync and https://devblogs.microsoft.com/oldnewthing/20231108-00/?p=108980

References cited in the code but not opened during that session (please verify): the Microsoft Learn pages for `GlobalSystemMediaTransportControlsSessionManager` and `PeekNamedPipe`.

No code was copied from another status plugin. Dependencies: `sunbird-sdk`, `serde_json`, `windows` (Microsoft).

## Note on authentication
The RPC page says commands require authentication (error 4006). This plugin sends `SET_ACTIVITY` after the handshake only. It worked in the author's test on a real client. If an error shows up in "State and errors", check this first.
