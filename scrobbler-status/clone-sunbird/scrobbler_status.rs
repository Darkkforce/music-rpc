// SPDX-License-Identifier: EUPL-1.2
//! The harness cannot load a DLL, so these cover what the plugin does before the user allows it.
//! The status logic is tested in the plugin's `player.rs`, the server and IPC in `native/`.

use plugin_harness::scenario;

scenario!(settings_follow_the_language, |app| {
   assert_eq!(app.setting("guide").title(), "Guia de uso");
   app.setting("language").pick("en");
   assert_eq!(app.setting("guide").title(), "How to use");
});

scenario!(guide_names_the_webhook_address, |app| {
   app.setting("guide").press();
   assert!(app.page().texts().iter().any(|line| line.contains("http://127.0.0.1:5757")));
});

scenario!(state_says_it_waits_for_permission, |app| {
   app.setting("state").press();
   assert_eq!(app.page().texts(), ["Aguardando você permitir o código nativo deste plugin."]);
});

fn missing(app: &plugin_harness::App, key: &'static str) -> bool {
   std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.setting(key).title())).is_err()
}

scenario!(fields_follow_the_source, |app| {
   assert_eq!(app.setting("port").title(), "Porta");
   assert!(missing(app, "lbUser") && missing(app, "lastfmKey") && missing(app, "credit"));
   app.setting("source").pick("listenbrainz");
   assert_eq!(app.setting("lbUser").title(), "Usuário do ListenBrainz");
   assert!(missing(app, "port") && missing(app, "lastfmKey"));
   app.setting("source").pick("lastfm");
   assert_eq!(app.setting("lastfmKey").title(), "Chave de API do Last.fm");
   assert!(missing(app, "lbUser"));
   app.setting("language").pick("en");
   assert_eq!(app.setting("lastfmKey").title(), "Last.fm API key");
   app.setting("source").pick("webscrobbler");
   assert_eq!(app.setting("port").title(), "Port");
});

scenario!(profile_user_appears_with_a_service, |app| {
   assert!(missing(app, "profileUser"));
   app.setting("profileService").pick("librefm");
   assert_eq!(app.setting("profileUser").title(), "Usuário do perfil");
   app.setting("profileService").pick("none");
   assert!(missing(app, "profileUser"));
});

scenario!(guide_follows_the_source, |app| {
   app.setting("source").pick("lastfm");
   app.setting("guide").press();
   let page = app.page();
   let lines = page.texts();
   assert!(lines.iter().any(|line| line.contains("chave de API")));
   assert!(!lines.iter().any(|line| line.contains("http://127.0.0.1")));
});

scenario!(credit_links_back_to_lastfm, |app| {
   app.setting("source").pick("lastfm");
   app.setting("credit").press();
   assert_eq!(app.opened(), ["https://www.last.fm"]);
});

scenario!(nothing_is_fetched_before_the_native_code_is_allowed, |app| {
   app.setting("appId").text("123456789012345678");
   app.setting("source").pick("listenbrainz");
   app.setting("lbUser").text("rob");
   std::thread::sleep(std::time::Duration::from_secs(3));
   assert!(app.fetched().is_empty());
});

scenario!(links_switch_is_on_the_page_in_both_languages, |app| {
   assert_eq!(app.setting("links").title(), "Links no status");
   app.setting("language").pick("en");
   assert_eq!(app.setting("links").title(), "Links in the status");
   app.setting("source").pick("lastfm");
   assert_eq!(app.setting("links").title(), "Links in the status");
});
