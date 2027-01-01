// Which upstream UI files this build injects into game pages, in upstream's order (app/main.js UI_SCRIPTS).
// scripts/sync-upstream.mjs copies exactly these into resources/upstream.
//
// Left out on purpose (online-only, or replaced by AimPro's own):
//   aimval-card.js            promo card for a separate app, loads clips from the internet
//   leaderboards.js           online leaderboards (Discord sign-in)
//   native-round-ui.js        replaced by shell/native-engine.js (the native engine is an optional download here)
//   discord-status-setting.js Discord rich presence
//   community-workshop.js, workshop-layout.js/.css, workshop-3d-covers.js   online Community Workshop
//   release-updates-ui.js/.css  the Electron installer's updater
//   frame-log.js, performance-meter   diagnostic tools

export const LANG_CODES = ["en", "ko", "ja", "zh", "ru", "pt-BR"];

/** Styles, in cascade order. The theme is several files upstream joins into one. */
export const STYLES = [
  "hide.css", "ui.css",
  "theme-esports.css", "match-lobby.css", "playlist.css", "movement-hud.css",
  "offline.css", "valorant-import.css",
];

export const STARTUP_SCRIPT = ["STARTUP SCREEN", "startup-screen.js"];

/** [label for errors, file or files]. Each entry runs in its own try/catch. */
export const UI_SCRIPTS = [
  ["PAGE WATCH", "page-watch.js"],
  ["HAS CLASSES", "has-classes.js"],
  ["AUDIO MIX", "audio-mix.js"],
  ["LANGUAGE", "language.js"],
  ["SNIPER SCOPES", "sniper-scopes.js"],
  ["FAN AUDIO", "fan-audio.js"],
  ["ADVANCED TRACERS", "advanced-tracers.js"],
  ["LOCAL CUSTOMIZATION", "local-customization.js"],
  ["HIT SOUND", "hit-sound.js"],
  ["ANGLE AIDS", "angle-aids.js"],
  ["PLAYER TOOLS", "player-tools.js"],
  ["INTERFACE MODE", "interface-mode.js"],
  ["EXIT BUTTON", "exit-button.js"],
  ["FRAME METER", "frame-meter.js"],
  ["VIDEO SETTINGS", "video-settings.js"],
  ["LOBBY BAR", "lobby-bar.js"],
  ["COLLECTION", "collection.js"],
  ["TARGET WORKSHOP", "target-workshop.js"],
  ["ENEMY RANK CARDS", "enemy-rank-cards.js"],
  ["KEY LAYOUT", "key-layout.js"],
  ["BUDDY COLLECTION", "buddy-collection.js"],
  ["AIM RUSH BOTS", "aim-rush-bots-ui.js"],
  ["MATCH LOBBY", "match-lobby.js"],
  ["PLAYLIST", "playlist.js"],
  ["AGENT PICKER", "agent-picker.js"],
  ["SCOPE ZOOM SETTING", "scope-zoom-setting.js"],
  ["NATIVE VIDEO SETTING", "native-video-setting.js"],
  ["AUTO EQUIP SETTING", "auto-equip-setting.js"],
  ["SKIP DEATH SETTING", "skip-death-setting.js"],
  ["STUDIO LAUNCH", "studio-launch.js"],
  ["SHOT GRAPH", "shooting-error.js"],
  ["MOVEMENT HUD", "movement-hud.js"],
  ["VALORANT IMPORT", ["valorant-import.js", "valorant-import-ui.js"]],
];

/** Language files: translations, the page-side translator, and the CSS label extractor. */
export const I18N_FILES = [
  ...LANG_CODES.filter((c) => c !== "en").map((c) => `i18n/${c}.json`),
  "i18n/runtime.js", "i18n/css-content.cjs",
];

/** Server-side upstream modules the Rust code is ported from, kept for reference when syncing. */
export const PORTED_FILES = [
  "enemy-rank.js", "drill-shuffle.js", "drill-tweaks.js", "aim-rush-room.js", "drill-plan.js",
];

/** Every upstream file the build reads (hide.css is extracted from main.js by the sync). */
export const UPSTREAM_FILES = [
  ...STYLES.filter((f) => f !== "hide.css"),
  STARTUP_SCRIPT[1],
  ...UI_SCRIPTS.flatMap(([, files]) => [].concat(files)),
  ...I18N_FILES,
  ...PORTED_FILES,
];
