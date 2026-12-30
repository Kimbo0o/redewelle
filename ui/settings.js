const TEXTS = {
  en: {
    hotkey: "Push-to-talk key",
    microphone: "Microphone",
    language: "Dictation language",
    german: "German",
    english: "English",
    model: "Speech recognition",
    autostart: "Start at login",
    notSet: "Not set yet",
    systemDialog: "The key is set in a system dialog.",
    howToSet: "Click, then press the desired key. Esc cancels.",
    pressKey: "Press a key …",
    defaultMicrophone: "System default microphone",
    missingMicrophone: "Chosen microphone (not connected)",
  },
  de: {
    hotkey: "Taste zum Sprechen",
    microphone: "Mikrofon",
    language: "Diktiersprache",
    german: "Deutsch",
    english: "Englisch",
    model: "Spracherkennung",
    autostart: "Beim Anmelden starten",
    notSet: "Noch nicht festgelegt",
    systemDialog: "Die Taste wird in einem Dialog des Systems festgelegt.",
    howToSet: "Anklicken, dann die gewünschte Taste drücken. Esc bricht ab.",
    pressKey: "Taste drücken …",
    defaultMicrophone: "Standardmikrofon des Systems",
    missingMicrophone: "Gewähltes Mikrofon (nicht angeschlossen)",
  },
};

// The app sets LANGUAGE before this script runs (ui.rs).
const texts = TEXTS[window.LANGUAGE];
document.documentElement.lang = window.LANGUAGE;
for (const element of document.querySelectorAll("[data-text]")) {
  element.textContent = texts[element.dataset.text];
}

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const byId = (id) => document.getElementById(id);
const hotkey = byId("hotkey");
const microphone = byId("microphone");

let systemDialog = false;
let capturing = false;
let current = "";

function showStatus({ kind, text }) {
  document.body.dataset.kind = kind;
  byId("status-text").textContent = text;
}

async function run(command, args) {
  byId("error").textContent = "";
  try {
    return await invoke(command, args);
  } catch (e) {
    byId("error").textContent = String(e);
  }
}

async function load() {
  const view = await run("settings");
  if (!view) return;
  systemDialog = view.system_hotkey_dialog;
  showStatus(view.status);
  current = view.hotkey || texts.notSet;
  if (!capturing) hotkey.textContent = current;
  byId("hotkey-hint").textContent = systemDialog
    ? texts.systemDialog
    : texts.howToSet;

  microphone.replaceChildren(new Option(texts.defaultMicrophone, ""));
  for (const { id, name } of view.microphones) microphone.add(new Option(name, id));
  const chosen = view.microphone ?? "";
  if (chosen && !view.microphones.some((m) => m.id === chosen)) {
    microphone.add(new Option(texts.missingMicrophone, chosen));
  }
  microphone.value = chosen;
  byId("language").value = view.language;
  byId("autostart").checked = view.autostart;
  byId("model").replaceChildren(...view.models.map(({ id, label }) => new Option(label, id)));
  byId("model").value = view.model;
}

microphone.addEventListener("change", () =>
  run("set_microphone", { id: microphone.value || null }),
);

byId("language").addEventListener("change", ({ target }) =>
  run("set_language", { language: target.value }),
);

byId("model").addEventListener("change", ({ target }) => run("set_model", { id: target.value }));

byId("autostart").addEventListener("change", async ({ target }) => {
  await run("set_autostart", { enabled: target.checked });
});

hotkey.addEventListener("click", () => {
  if (systemDialog) {
    run("change_hotkey", { hotkey: "" });
    return;
  }
  capturing = true;
  hotkey.textContent = texts.pressKey;
});

window.addEventListener("keydown", async (event) => {
  if (!capturing) return;
  event.preventDefault();
  if (["Control", "Shift", "Alt", "Meta"].includes(event.key)) return;
  capturing = false;
  const held = event.ctrlKey || event.shiftKey || event.altKey || event.metaKey;
  if (event.key === "Escape" && !held) {
    hotkey.textContent = current;
    return;
  }
  const keys = [
    event.ctrlKey && "Ctrl",
    event.altKey && "Alt",
    event.shiftKey && "Shift",
    event.metaKey && "Super",
    event.code,
  ];
  await run("change_hotkey", { hotkey: keys.filter(Boolean).join("+") });
  const error = byId("error").textContent;
  await load();
  byId("error").textContent = error;
});

listen("status", ({ payload }) => showStatus(payload));
// The key may have changed after the system dialog.
window.addEventListener("focus", load);
load();
