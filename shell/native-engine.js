// Native engine install row, under Settings > Video > 3D engine (upstream video-settings.js), and the
// early engine start upstream's native-round-ui.js does. The engine is optional in AimPro: Web stays the
// default, and Native can only be picked once it is installed (src-tauri/src/native).
(() => {
  const native = window.__aimDesktop && window.__aimDesktop.native;
  if (!native || window.__aimNativeEngineRow) return;
  window.__aimNativeEngineRow = true;
  const ENGINE_KEY = "aim-3d-engine-v1";
  const wantNative = () => { try { return localStorage.getItem(ENGINE_KEY) === "native"; } catch { return false; } };
  const gb = (bytes) => (bytes / 1073741824).toFixed(1) + " GB";
  let last = null;

  // Start the engine early (15-25 s), so Play only waits for the map.
  const warm = () => { if (wantNative() && last && last.available) native.warm().catch(() => {}); };

  function useWeb() {
    try { localStorage.setItem(ENGINE_KEY, "web"); } catch {}
    window.dispatchEvent(new Event("aim-3d-engine-change"));
  }

  function describe(st) {
    const i = st.install || {};
    if (i.installing) {
      const p = i.total ? Math.floor((i.done / i.total) * 100) : 0;
      return [`Downloading… ${p}% (${gb(i.done)} of ${gb(i.total)}). You can keep playing on Web.`, "Cancel", "cancel"];
    }
    if (st.available) return [`Installed, ${gb(i.diskBytes || 0)} used. Maps you have not played yet download on first play.`, "Uninstall", "uninstall"];
    const intro = "Faster rounds in upstream's native engine. Downloads about 4.5 GB from the official open-aim release, "
      + "then each map (about 300 MB) the first time you play it. Every file is checked.";
    return i.error ? [`Download stopped: ${i.error}. Everything downloaded so far is kept.`, "Try again", "install"] : [intro, "Install", "install"];
  }

  function render(row, st) {
    const [text, label, action] = describe(st);
    row.querySelector("small").textContent = text;
    const button = row.querySelector("button");
    button.textContent = label;
    button.dataset.action = action;
    const pick = row.previousElementSibling && row.previousElementSibling.querySelector('[data-engine="native"]');
    if (pick) { pick.disabled = !st.available; pick.title = st.available ? "" : "Install the native engine first"; }
  }

  let polling = null;
  async function refresh() {
    try { last = await native.state(); } catch { return; }
    if (!last.available && wantNative()) useWeb();
    document.querySelectorAll(".aim-native-install-row").forEach((row) => render(row, last));
    const busy = last.install && last.install.installing;
    if (busy && !polling) polling = setInterval(refresh, 500);
    if (!busy && polling) { clearInterval(polling); polling = null; warm(); }
  }

  async function act(action) {
    if (action === "install") await native.install();
    else if (action === "cancel") await native.cancelInstall();
    else if (action === "uninstall") {
      if (!confirm("Delete the native engine files? Rounds play on Web until you install it again.")) return;
      useWeb();
      try { await native.uninstall(); } catch (error) { alert(String(error)); }
    }
    refresh();
  }

  function addRow(engineRow) {
    const row = document.createElement("div");
    row.className = "hall-field hall-choice aim-native-install-row";
    row.innerHTML = '<span class="hall-field-text"><span class="hall-field-head"><b>Native engine</b></span><small></small></span>'
      + '<div class="hall-choice-options"><button type="button"></button></div>';
    const scope = [...engineRow.attributes].filter((a) => a.name.startsWith("data-v-")).map((a) => a.name);
    for (const el of [row, ...row.querySelectorAll("*")]) for (const attr of scope) el.setAttribute(attr, "");
    row.querySelector("button").onclick = (event) => act(event.currentTarget.dataset.action);
    engineRow.after(row);
    if (last) render(row, last);
    refresh();
  }

  new MutationObserver(() => {
    for (const engineRow of document.querySelectorAll(".aim-3d-engine-row")) {
      if (!engineRow.nextElementSibling || !engineRow.nextElementSibling.classList.contains("aim-native-install-row")) addRow(engineRow);
    }
  }).observe(document.documentElement, { childList: true, subtree: true });
  window.addEventListener("aim-3d-engine-change", warm);
  refresh().then(warm);
})();
