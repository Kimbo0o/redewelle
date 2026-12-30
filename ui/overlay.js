window.__TAURI__.event.listen("status", ({ payload }) => {
  document.body.dataset.kind = payload.kind;
  document.getElementById("status-text").textContent = payload.text;
});
