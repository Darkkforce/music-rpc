use std::{fs, thread::sleep, time::Duration};
use plugin_harness::{App, scenario};
use serde_json::{Value, json};

fn log() -> Vec<String> {
   fs::read_to_string(format!("/tmp/e2e/log-{}", std::process::id()))
      .unwrap_or_default().lines().map(str::to_owned).collect()
}
fn activities() -> Vec<Value> {
   log().iter().filter_map(|l| l.strip_prefix("activity ")).map(|j| serde_json::from_str(j).unwrap()).collect()
}
fn until(what: &str, seconds: u64, f: impl Fn() -> bool) {
   for _ in 0..seconds * 10 { if f() { return; } sleep(Duration::from_millis(100)); }
   panic!("timed out: {what}; log = {:#?}", log());
}
fn last() -> Value { activities().pop().unwrap_or_default() }
fn web_event(title: &str) {
   let body = json!({"eventName":"nowplaying","time":10,"data":{"song":{"parsed":{"track":title,"artist":"Ben","duration":200,"currentTime":2,"isPlaying":true},"processed":{},"metadata":{},"controllerTabId":1}}}).to_string();
   fs::write(format!("/tmp/e2e/events-{}", std::process::id()), json!([body]).to_string()).unwrap();
}
const LB: &str = "https://api.listenbrainz.org/1/user/rob/playing-now";
const FM: &str = "https://ws.audioscrobbler.com/2.0/?method=user.getrecenttracks&user=rj&api_key=abc123&format=json&limit=1&extended=1";
fn lb(title: &str) -> Value { json!({"payload":{"count":1,"playing_now":true,"listens":[{"track_metadata":{"track_name":title,"artist_name":"Band"}}]}}) }
fn state(app: &App) -> Vec<String> { app.setting("state").press(); app.page().texts().iter().map(|s| s.to_string()).collect() }

const RECORDING: &str = "30d08f4c-d825-4ae1-b79c-44242cddd7c0";
const GROUP: &str = "1d98b0bc-5832-49d2-a93e-463032631a2f";
const ARTIST: &str = "db92a151-1ac2-438b-bc43-b82e149ddd50";

scenario!(web_scrobbler_links_and_switch, |app| {
   app.setting("appId").text("123456789012345678");
   until("server", 5, || log().iter().any(|l| l.starts_with("start ")));
   let body = json!({"eventName":"nowplaying","time":10,"data":{"song":{
      "parsed":{"track":"Linked","artist":"Ben","duration":200,"currentTime":2,"isPlaying":true,"originUrl":"https://youtu.be/x"},
      "processed":{},
      "metadata":{"trackArtUrl":"https://example.com/c.png","trackUrl":"https://www.last.fm/music/Ben/_/Linked",
                  "artistUrl":"https://www.last.fm/music/Ben","albumUrl":"https://www.last.fm/music/Ben/Gold"},
      "controllerTabId":1}}}).to_string();
   fs::write(format!("/tmp/e2e/events-{}", std::process::id()), json!([body]).to_string()).unwrap();
   until("track", 8, || last()["activity"]["details"] == "Linked");
   let activity = last()["activity"].clone();
   assert_eq!(activity["details_url"], "https://www.last.fm/music/Ben/_/Linked");
   assert_eq!(activity["state_url"], "https://www.last.fm/music/Ben");
   assert_eq!(activity["assets"]["large_url"], "https://www.last.fm/music/Ben/Gold");
   assert!(!activity.to_string().contains("youtu"), "{activity}");
   app.setting("links").switch(false);
   until("off", 8, || last()["activity"].get("details_url").is_none());
   let off = last()["activity"].clone();
   assert!(off.get("state_url").is_none() && off["assets"].get("large_url").is_none(), "{off}");
   assert_eq!(off["details"], "Linked");
   app.setting("links").switch(true);
   until("on", 8, || last()["activity"]["details_url"].is_string());
});

scenario!(listenbrainz_links, |app| {
   app.web(LB, 200, &json!({"payload":{"count":1,"playing_now":true,"listens":[{"track_metadata":{
      "track_name":"With Ids","artist_name":"Band",
      "additional_info":{"recording_mbid":RECORDING,"artist_mbids":[ARTIST],"release_group_mbid":GROUP,"origin_url":"https://youtu.be/x"},
      "mbid_mapping":{"caa_id":1,"caa_release_mbid":GROUP}}}]}}));
   app.setting("appId").text("123456789012345678");
   app.setting("source").pick("listenbrainz");
   app.setting("lbUser").text("rob");
   until("track", 10, || last()["activity"]["details"] == "With Ids");
   let activity = last()["activity"].clone();
   assert_eq!(activity["details_url"], format!("https://musicbrainz.org/recording/{RECORDING}"));
   assert_eq!(activity["state_url"], format!("https://listenbrainz.org/artist/{ARTIST}/"));
   assert_eq!(activity["assets"]["large_url"], format!("https://listenbrainz.org/album/{GROUP}/"));
   assert!(!activity.to_string().contains("youtu"), "{activity}");
});

scenario!(web_scrobbler_is_unchanged, |app| {
   app.setting("appId").text("123456789012345678");
   until("server", 5, || log().iter().any(|l| l.starts_with("start ") && l.contains("5757")));
   web_event("Stand By Me");
   until("track", 8, || last()["activity"]["details"] == "Stand By Me");
   let sent = last();
   assert!(sent["activity"].get("buttons").is_none(), "{sent}");
   assert!(sent["activity"].get("details_url").is_none() && sent["activity"].get("state_url").is_none(), "{sent}");
   assert!(sent["activity"]["timestamps"]["end"].is_u64(), "{sent}");
   assert!(app.fetched().is_empty());
   app.setting("profileService").pick("librefm");
   app.setting("profileUser").text("djp");
   until("button", 8, || last()["activity"]["buttons"][0]["url"] == "https://libre.fm/user/djp");
   assert_eq!(last()["activity"]["buttons"][0]["label"], "Perfil no Libre.fm");
   app.setting("language").pick("en");
   until("english", 25, || last()["activity"]["buttons"][0]["label"] == "Libre.fm profile");
});

scenario!(listenbrainz_end_to_end, |app| {
   app.web(LB, 200, &lb("From LB"));
   app.setting("appId").text("123456789012345678");
   app.setting("source").pick("listenbrainz");
   app.setting("lbUser").text("rob");
   until("track", 10, || last()["activity"]["details"] == "From LB");
   assert!(last()["activity"].get("timestamps").is_none());
   assert_eq!(app.fetched(), [LB]);
   web_event("Ignored");
   sleep(Duration::from_secs(1));
   assert_eq!(last()["activity"]["details"], "From LB");
   let lines = state(app);
   assert!(lines.iter().any(|l| l == "Consulta: funcionando"), "{lines:?}");
   assert!(lines.iter().any(|l| l == "Tocando: From LB — Band"), "{lines:?}");
   app.web(LB, 200, &json!({"payload":{"count":0,"playing_now":true,"listens":[]}}));
   until("cleared", 15, || last()["activity"].is_null());
   assert_eq!(app.fetched().len(), 2, "one request per 10 s");
   let before = log().iter().filter(|l| l.starts_with("start ")).count();
   app.setting("source").pick("webscrobbler");
   until("server again", 5, || log().iter().filter(|l| l.starts_with("start ")).count() > before);
   web_event("Back to WS");
   until("ws", 15, || last()["activity"]["details"] == "Back to WS");
});

scenario!(lastfm_end_to_end, |app| {
   app.web(FM, 200, &json!({"recenttracks":{"track":[{"name":"From FM","url":"www.last.fm/music/Cher/_/From+FM","artist":{"name":"Cher","url":"https://www.last.fm/music/Cher"},"album":{"#text":"Alb"},"image":[{"size":"large","#text":"https://example.com/l.png"}],"@attr":{"nowplaying":"true"}}]}}));
   app.setting("appId").text("123456789012345678");
   app.setting("source").pick("lastfm");
   app.setting("lastfmUser").text("rj");
   app.setting("lastfmKey").text("abc123");
   until("track", 10, || last()["activity"]["details"] == "From FM");
   assert_eq!(last()["activity"]["assets"]["large_image"], "https://example.com/l.png");
   assert_eq!(last()["activity"]["details_url"], "https://www.last.fm/music/Cher/_/From+FM");
   assert_eq!(last()["activity"]["state_url"], "https://www.last.fm/music/Cher");
   assert!(last()["activity"]["assets"].get("large_url").is_none());
   assert_eq!(app.fetched(), [FM]);
   sleep(Duration::from_secs(5));
   assert_eq!(app.fetched().len(), 1, "30 s between requests");
});

scenario!(unknown_user_is_reported_once, |app| {
   app.web(LB, 404, &json!({"code":404,"error":"x"}));
   app.setting("appId").text("123456789012345678");
   app.setting("source").pick("listenbrainz");
   app.setting("lbUser").text("rob");
   until("asked", 10, || !app.fetched().is_empty());
   sleep(Duration::from_secs(18));
   assert_eq!(app.fetched().len(), 1);
   let lines = state(app);
   assert!(lines.iter().any(|l| l == "Consulta: usuário não encontrado"), "{lines:?}");
});

scenario!(nothing_is_asked_without_an_application_id, |app| {
   app.setting("source").pick("listenbrainz");
   app.setting("lbUser").text("rob");
   sleep(Duration::from_secs(4));
   assert!(app.fetched().is_empty());
});
