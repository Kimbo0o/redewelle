// Höhe und Takt der 21 Balken stehen in overlay.css.
document.querySelector(".wave").append(...Array.from({ length: 21 }, () => document.createElement("i")));

window.__TAURI__.event.listen("status", ({ payload }) => {
  // „Bereit“ blendet das Fenster aus, die letzte Anzeige soll dabei nicht umspringen.
  if (payload.kind === "ready") return;
  document.body.dataset.kind = payload.kind;
  document.querySelector(".text").textContent = payload.text;
});
