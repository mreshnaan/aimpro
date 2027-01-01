// Watch: a button next to the match lobby's "Start training" (upstream match-lobby.js) that plays back the
// player's own best native run of the selected drill. Upstream watches online leaderboard runs; AimPro is offline,
// so the engine plays the best run it recorded on this PC (src-tauri/src/native/runs.rs).
(() => {
  const native = window.__aimDesktop && window.__aimDesktop.native;
  if (!native || window.__aimNativeWatch) return;
  window.__aimNativeWatch = true;
  const wantNative = () => { try { return localStorage.getItem("aim-3d-engine-v1") === "native"; } catch { return false; } };
  let usable = false;
  let missing = false; // the last Watch found no run of its drill

  function paint(button) {
    button.hidden = !usable || !wantNative();
    button.querySelector("b").textContent = missing ? "No run yet" : "Watch";
    button.title = missing
      ? "This drill has no recorded native run yet. Play it once on Native, then Watch plays your best run."
      : "Watch your best run of this drill, played back in the native engine";
  }

  function refresh() {
    native.state().then((st) => {
      usable = !!(st && st.available && st.bestRuns > 0);
      document.querySelectorAll(".aim-watch-run").forEach(paint);
    }).catch(() => {});
  }

  function addButton(start) {
    // Same look as the lobby's own two-line switches (Mirror); no data-act, so the lobby ignores its clicks.
    const button = document.createElement("button");
    button.type = "button";
    button.className = "es-ml-flag aim-watch-run";
    button.append(document.createElement("b"), Object.assign(document.createElement("small"), { textContent: "Best run" }));
    for (const attr of start.attributes) if (attr.name.startsWith("data-v-")) button.setAttribute(attr.name, "");
    button.onclick = () => {
      missing = false;
      native.watch().then(() => start.click()).catch(() => {});
    };
    start.after(button);
    paint(button);
  }

  native.onEvent((m) => {
    if (m.type === "watch-missing") missing = true;
    if (m.type === "result") refresh(); // a new best run may be there now
  });
  new MutationObserver(() => {
    for (const start of document.querySelectorAll(".es-ml-go")) {
      if (!start.nextElementSibling || !start.nextElementSibling.classList.contains("aim-watch-run")) addButton(start);
    }
  }).observe(document.documentElement, { childList: true, subtree: true });
  window.addEventListener("aim-3d-engine-change", () => document.querySelectorAll(".aim-watch-run").forEach(paint));
  refresh();
})();
