// Desktop bridge: runs before every page script and gives the game the desktop API it expects
// (window.__aimDesktop and window.aimDesktop), as the Electron preload did, on top of Tauri IPC.
// Only the game's own origin gets it. Community Workshop and the GitHub updater are not part of
// this build; the game hides those features when their API is absent.
(() => {
  const SHELL = "__AIM_SHELL_INFO__";
  if (location.origin !== SHELL.origin) return;
  const invoke = (cmd, args) => window.__TAURI_INTERNALS__.invoke(cmd, args);
  const send = (cmd, args) => { invoke(cmd, args).catch((err) => console.warn(cmd + ":", err)); };
  const log = (level, message) => send("page_log", { level, message: String(message) });

  // Defaults once per player (as upstream): pre-aim aids off for a new player, default skins.
  try {
    if (localStorage.length === 0) {
      const aidsOff = { headLines: false, killOrder: false, aimLine: false, minimapBots: false };
      localStorage.setItem("al-aim-aids-v1", JSON.stringify({ easy: aidsOff, other: aidsOff }));
      localStorage.setItem("al-preaim-assist-v1", JSON.stringify({ line: false, easyLine: false, spots: false }));
    }
    if (!localStorage.getItem("ov-skin-defaults-v1")) {
      localStorage.setItem("es-melee-skin", "kuronami");
      localStorage.setItem("es-vandal-skin", "champions-vandal");
      localStorage.setItem("es-phantom-skin", "recon-phantom-red");
      localStorage.setItem("es-sheriff-skin", "arcane-sheriff");
      localStorage.setItem("ov-skin-defaults-v1", "1");
    }
  } catch (error) { console.warn("New player defaults:", error); }

  const api = (map) => Object.freeze(map);
  let displayMode = SHELL.displayMode;

  // Messages from Rust arrive through __aimEmit(channel, message) (src-tauri/src/page.rs).
  const listeners = new Map(); // channel -> Set of listeners
  const on = (channel, listener) => {
    if (!listeners.has(channel)) listeners.set(channel, new Set());
    listeners.get(channel).add(listener);
    return () => listeners.get(channel).delete(listener);
  };
  Object.defineProperty(window, "__aimEmit", {
    value: (channel, message) => {
      for (const listener of listeners.get(channel) || []) {
        try { listener(message); } catch (error) { console.warn(channel + " event:", error); }
      }
    },
  });
  const nativeCmd = (kind, storage) => send("native_cmd", { kind, storage: storage ?? null });
  const desktop = api({
    valorant: api({
      choose: () => invoke("valorant_choose"),
      // VSync is always off (upstream video-rows-v1); the imported VALORANT value is not used.
      setVsync: async () => {},
    }),
    fullscreen: () => send("set_fullscreen"),
    quit: () => send("app_quit"),
    backups: api({
      list: () => invoke("backups_list"),
      create: () => invoke("backups_create"),
      restore: (id) => invoke("backups_restore", { id: String(id) }),
      exportTo: (id) => invoke("backups_export", { id: id ? String(id) : null }),
      importFrom: () => invoke("backups_import"),
      openFolder: () => invoke("backups_open"),
    }),
    studio: api({
      list: () => invoke("studio_list"),
      get: (code) => invoke("studio_get", { code: String(code) }),
      save: (payload) => invoke("studio_save", { payload }),
      remove: (code) => invoke("studio_remove", { code: String(code) }),
      record: (payload) => invoke("studio_record", { payload }),
      clearRecording: () => invoke("studio_clear_recording"),
      runs: () => invoke("studio_runs"),
      saveRun: (payload) => invoke("studio_save_run", { payload }),
      renameRun: (payload) => invoke("studio_rename_run", { payload }),
      removeRun: (id) => invoke("studio_remove_run", { id: String(id) }),
      bots: () => invoke("studio_bots"),
      saveBot: (payload) => invoke("studio_save_bot", { payload }),
      renameBot: (payload) => invoke("studio_rename_bot", { payload }),
      removeBot: (id) => invoke("studio_remove_bot", { id: String(id) }),
    }),
    hitSound: api({
      pick: () => invoke("hitsound_pick"),
      read: () => invoke("hitsound_read"),
    }),
    frameLog: (report) => send("frame_log", { report }),
    logPreparationError: (report) => invoke("preparation_error", { report }),
    // The detailed performance recorder is a source-checkout test tool upstream; not in this build.
    performance: api({
      start: async () => null, append: async () => null, last() {}, stop: async () => null,
      profile: async () => null, onFlush() {},
    }),
    restart: () => send("app_restart"),
    // Custom skins for the native engine (Collection); downloads come from upstream's GitHub skin catalog.
    skins: api({
      list: (retry) => invoke("skins_list", { retry: retry === true }),
      preview: (id) => invoke("skins_preview", { id: String(id) }).then((bytes) => (bytes && bytes.byteLength ? new Uint8Array(bytes) : null)),
      download: (id) => invoke("skins_change", { action: "download", id: String(id) }),
      delete: (id) => invoke("skins_change", { action: "delete", id: String(id) }),
      cancel: (id) => send("skins_cancel", { id: String(id) }),
      onProgress: (listener) => on("skins-progress", listener),
    }),
    // Optional native engine (Settings > Video > 3D engine); the game's engine slot is
    // site/local/native-game-bridge.mjs. state().available is false until it is installed.
    native: api({
      state: () => invoke("native_state"),
      warm: () => invoke("native_warm"),
      load: (doc, brief, storage) => invoke("native_load", { doc, brief: brief ?? null, storage: storage ?? {} }),
      start: () => nativeCmd("start"),
      resume: (storage) => nativeCmd("resume", storage),
      replay: (storage) => nativeCmd("replay", storage),
      restart: () => nativeCmd("restart"),
      quit: () => nativeCmd("quit-round"),
      handback: () => nativeCmd("handback"),
      watch: () => invoke("native_watch"),
      watchControl: (control) => nativeCmd("watch-control", control),
      prepareSkin: (weapon, storage) => invoke("native_prepare_skin", { weapon: String(weapon), storage }),
      onEvent: (listener) => on("native", listener),
      install: () => invoke("native_install"),
      cancelInstall: () => invoke("native_install_cancel"),
      uninstall: () => invoke("native_uninstall"),
    }),
    // Settings > Video > Display mode: 0 Fullscreen, 1 Windowed fullscreen, 2 Windowed.
    display: api({
      get: () => displayMode,
      set: (mode) => {
        mode = Number(mode);
        if (![0, 1, 2].includes(mode) || mode === displayMode) return;
        displayMode = mode;
        send("set_display_mode", { mode });
      },
    }),
  });
  Object.defineProperty(window, "__aimDesktop", { value: desktop, enumerable: false });

  // The game shows its desktop-only video settings when it finds window.aimDesktop.
  window.aimDesktop = {
    shell: "tauri",
    version: SHELL.version,
    vsync: false,
    vsyncSaved: false,
    installed: true,
    displays: SHELL.displays,
    setVsync() {},
    restart() { desktop.restart(); },
    pageReady() {},
    pointerLock() {},
  };

  // Browser fullscreen always ends on Esc; window fullscreen (F11 only) keeps Esc for the game.
  const requestFullscreen = function () { desktop.fullscreen(); return Promise.resolve(); };
  Element.prototype.requestFullscreen = requestFullscreen;
  if (Element.prototype.webkitRequestFullscreen) Element.prototype.webkitRequestFullscreen = requestFullscreen;
  window.addEventListener("keydown", (event) => {
    if (event.key !== "F11" || event.repeat) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    send("toggle_fullscreen");
  }, true);

  // Game pages (e.g. the Creator opened "in a new tab") replace this page; other links open in the
  // player's browser. The Creator shows its loading cover first (at most 600 ms).
  window.open = (target) => {
    let url;
    try { url = new URL(String(target ?? ""), location.href); } catch { return null; }
    if (url.origin === location.origin) {
      const toCreator = /^\/(studio(\/|$)|aim\/studio(\/|$))/.test(url.pathname);
      const cover = toCreator && window.__aimLoadingCover ? Promise.resolve(window.__aimLoadingCover()) : Promise.resolve();
      Promise.race([cover, new Promise((r) => setTimeout(r, 600))]).catch(() => {}).finally(() => location.assign(url.href));
    } else if (/^https?:$/.test(url.protocol)) {
      send("open_external", { url: url.href });
    }
    return null;
  };

  // Startup check and uncaught errors go to the app log (visible when run from a terminal).
  if (window.top === window) {
    window.addEventListener("error", (e) => log("error", `${e.message} @ ${e.filename}:${e.lineno}`));
    window.addEventListener("unhandledrejection", (e) => log("warn", `unhandled: ${e.reason && (e.reason.stack || e.reason)}`));
    window.addEventListener("load", () => log("info",
      `${location.pathname} loaded; SharedArrayBuffer=${typeof SharedArrayBuffer !== "undefined"} isolated=${self.crossOriginIsolated}`));
  }
})();
