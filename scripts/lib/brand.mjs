// This build is AimPro; upstream is openVaim. The name is swapped in everything the build injects
// (styles, UI scripts, language packs), so resources/upstream stays an exact copy of upstream.
// Case-sensitive on purpose: lowercase "openvaim" is part of links and file names (ko-fi.com/openvaim,
// /local/openvaim-logo.png) and must stay as it is.
const NAMES = [[/\bopenVaim\b/g, "AimPro"], [/\bOPENVAIM\b/g, "AIMPRO"]];

export function rebrand(text) {
  return NAMES.reduce((out, [from, to]) => out.replace(from, to), text);
}
