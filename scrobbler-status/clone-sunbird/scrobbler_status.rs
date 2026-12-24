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
