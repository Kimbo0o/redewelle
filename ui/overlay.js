document.documentElement.lang = window.LANGUAGE;

// Height and rhythm of the 21 bars are in overlay.css.
document.querySelector(".wave").append(...Array.from({ length: 21 }, () => document.createElement("i")));

window.__TAURI__.event.listen("status", ({ payload }) => {
  // "Ready" hides the window, the last status should not change while that happens.
  if (payload.kind === "ready") return;
  document.body.dataset.kind = payload.kind;
  document.querySelector(".text").textContent = payload.text;
});
