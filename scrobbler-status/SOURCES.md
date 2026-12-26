# Sources

Opened during development (December 2026):

- Web Scrobbler, Webhook API: https://github.com/web-scrobbler/web-scrobbler/wiki/Webhook-API
- Discord, RPC (IPC, handshake, opcodes, SET_ACTIVITY): https://docs.discord.com/developers/topics/rpc
- Discord, Gateway events (activity object; 5 updates per 20 s): https://docs.discord.com/developers/events/gateway-events
- Sunbird (README, `wit/`, `crates/sdk`, `crates/sdk-macros`, `crates/runtime`, `crates/loader`, `crates/plugin-harness`), commit 6d4f465: https://github.com/sunbird-tools/sunbird
- Microsoft, search results about the system media controls: https://learn.microsoft.com/en-us/uwp/api/windows.media.control.globalsystemmediatransportcontrolssession.trygetmediapropertiesasync and https://devblogs.microsoft.com/oldnewthing/20231108-00/?p=108980

References cited in the code but not opened during that session (please verify): the Microsoft Learn pages for `GlobalSystemMediaTransportControlsSessionManager` and `PeekNamedPipe`.

### Version 0.2.0 (profile button and network sources)

Opened:

- Discord, Gateway events (activity buttons: label 1 to 32, URL 1 to 512 characters): https://docs.discord.com/developers/events/gateway-events.md
- Discord, Social SDK, Setting Rich Presence (up to two buttons, seen by others): https://docs.discord.com/developers/discord-social-sdk/development-guides/setting-rich-presence
- ListenBrainz, API usage (User-Agent, rate limit headers): https://listenbrainz.readthedocs.io/en/latest/users/api/
- ListenBrainz, Core endpoints (`playing-now`): https://listenbrainz.readthedocs.io/en/latest/users/api/core.html
- ListenBrainz, JSON documentation (payload, `mbid_mapping`, cover URL): https://listenbrainz.readthedocs.io/en/latest/users/json.html
- ListenBrainz, Widgets (`/user/<name>/` path): https://listenbrainz.readthedocs.io/en/latest/users/widgets.html
- Libre.fm front page (no profile URL format there): https://libre.fm/
- Sunbird at 6d4f465, cloned without `plugins/` sources and without other plugins' tests: README, `wit/`, `crates/sdk`, `crates/sdk-macros`, `crates/runtime`, `crates/runtime-desktop` (WinHTTP), `crates/plugin-harness/src`, `crates/sigscan`, `crates/plugin-pack`, `scripts/test-plugins.nu`: https://github.com/sunbird-tools/sunbird

Read only as excerpts in search results, because the page could not be opened:

- https://www.last.fm/api/show/user.getRecentTracks
- https://www.last.fm/api/tos and https://box.last.fm/api/tos
- https://last.fm:443/api/intro, https://www.last.fm/ja/api/intro, https://www.last.fm/fr/api/intro
- Libre.fm's repository, discussion 104 (profile URL `https://libre.fm/user/<name>`): https://github.com/libre-fm/libre-fm/discussions/104

Also returned by searches on official projects, and not relied on: `github.com/libre-fm/developer` wiki, `github.com/libre-fm/gnu-fm`, the `github.com/libre-fm` organization page, `last.fm/legal` and `last.fm/legal/terms`. A `git clone` of `libre-fm/libre-fm` was attempted and failed.

Not confirmed:

- Last.fm's JSON field names (`@attr.nowplaying`, `#text`): the official sample is XML. They are an assumption; see MANUAL-TEST.md.
- Last.fm's current API terms, including any numeric rate or monthly limit, and the Pro requirement for keys (the official announcement could not be opened).
- The meaning of Last.fm error 6, treated here as "user not found".
- The Discord RPC page was not opened again for `buttons`.

Searches also showed excerpts from unofficial pages (blogs, Wikipedia, unofficial API docs, and other projects' repositories, including Discord RPC libraries and scrobbling tools). None was opened and no code was taken from them. Vencord and music-rpc were not consulted.

### Version 0.3.0 (links in the status)

Opened:

- Discord, Gateway events (`details_url`, `state_url`, `assets.large_url`): https://docs.discord.com/developers/events/gateway-events
- Discord Social SDK, Activity (`details_url` and `state_url`: 2 to 256 characters): https://discord.com/developers/docs/social-sdk/classdiscordpp_1_1Activity.html
- Discord Social SDK, ActivityAssets (`large_url`: 1 to 256 characters): https://discord.com/developers/docs/social-sdk/classdiscordpp_1_1ActivityAssets.html
- Web Scrobbler, Webhook API (`metadata.trackUrl`, `metadata.artistUrl`): https://github.com/web-scrobbler/web-scrobbler/wiki/Webhook-API
- MetaBrainz blog (ListenBrainz artist and album page addresses): https://blog.metabrainz.org/2024/02/26/listenbrainz-2023-recap/
- MusicBrainz Identifier (URI = server, entity type, MBID): https://musicbrainz.org/doc/MusicBrainz_Identifier

Read only as excerpts in search results:

- Web Scrobbler issues 2403, 4183 and 4815, user logs showing `metadata.albumUrl`: https://github.com/web-scrobbler/web-scrobbler/issues/4815
- MetaBrainz Community, ListenBrainz search (albums are release groups): https://community.metabrainz.org/t/search-for-artists-albums-and-tracks-on-listenbrainz/699675
- Last.fm `user.getRecentTracks` (`extended` parameter): https://www.last.fm/api/show/user.getRecentTracks

Not confirmed:

- `metadata.albumUrl` is not in the Webhook wiki page; it is read and validated if present.
- The JSON field `artist.url` that `extended=1` is expected to add.
- That ListenBrainz `playing-now` carries `mbid_mapping` or `release_group_mbid`.
- A ListenBrainz track page: none found in documentation, so MusicBrainz is used.
- That the desktop client's RPC accepts these three fields; the RPC page was not opened.

Searches also showed excerpts from unofficial pages (libraries, other projects' repositories, Wikipedia, Wikidata). None was opened and no code was taken from them. Vencord and music-rpc were not consulted.

---

No code was copied from another status plugin. Dependencies: `sunbird-sdk`, `serde_json`, `windows` (Microsoft).

## Note on authentication
The RPC page says commands require authentication (error 4006). This plugin sends `SET_ACTIVITY` after the handshake only. It worked in the author's test on a real client. If an error shows up in "State and errors", check this first.
