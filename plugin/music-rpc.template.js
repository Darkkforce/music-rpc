// @description Mostra no Discord a música do Web Scrobbler, sem abrir outro app
// @version 0.2.0
// @author Darkkforce
// @permissions native
// @platform windows

const URL_DLL = "https://github.com/Darkkforce/music-rpc/releases/download/v0.5.0/music_rpc_sunbird.dll";
const SHA256 = "__SHA256__";

let library;
let stopped = false;

const settings = phoenix.settings.define({
  applicationId: { type: "text", title: "Application ID", default: "", onChange: () => start() },
  port: { type: "text", title: "Porta do webhook / Webhook port", default: "5757", onChange: () => start() },
  language: { type: "text", title: "Idioma / Language (pt, en)", default: "pt", onChange: () => start() },
});

async function start() {
  if (library === undefined) return;
  phoenix.native.call(library, "music_rpc_start", JSON.stringify({
    backend: "webscrobbler",
    application_id: String(settings.applicationId).trim(),
    webhook_port: Number(settings.port) || 5757,
    language: String(settings.language).trim().toLowerCase() === "en" ? "en" : "pt",
  }));
  await phoenix.sleep(5000);
  if (!stopped) phoenix.ui.toast("music-rpc: " + phoenix.native.call(library, "music_rpc_status"));
}

phoenix.onUnload(() => {
  stopped = true;
  if (library !== undefined) phoenix.native.call(library, "music_rpc_stop");
});

// Sem a permissão aceita, `native` não existe; aceitar recarrega o plugin.
if (phoenix.native) {
  phoenix.native.load(URL_DLL, SHA256).then((id) => {
    library = id;
    if (!stopped) return start();
  }).catch((error) => phoenix.ui.toast("music-rpc: " + error));
}
