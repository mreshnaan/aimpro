// Lobby branding and window title.
(() => {
  if (window.__aimBrandName) return;
  window.__aimBrandName = true;
  const NAME = "AimPro";
  // AimPro wordmark (7 Dec 2026), drawn as SVG so it stays sharp at any height; the CSS sets the height
  // and the width follows the 5:1 viewBox. Old picture: /local/openvaim-logo.png.
  const WORDMARK =
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 150 30" width="150" height="30">' +
    '<text x="0" y="24" font-family="Segoe UI, Arial, sans-serif" font-size="26" font-weight="800" letter-spacing="0.5">' +
    '<tspan fill="#ffffff">Aim</tspan><tspan fill="#ff4655">Pro</tspan></text></svg>';

  function fix() {
    if (/open-aim/i.test(document.title)) document.title = document.title.replace(/open-aim/gi, NAME);
    const brand = document.querySelector(".hall-topnav .hall-brand");
    if (!brand || brand.querySelector(".hall-brand-logo")) return;

    const logo = new Image();
    logo.className = "hall-brand-logo";
    logo.alt = NAME;
    logo.onload = () => {
      if (!brand.querySelector(".hall-brand-logo")) brand.append(logo);
    };
    logo.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(WORDMARK);
  }

  fix();
  const title = document.querySelector("head > title");
  if (title) new MutationObserver(fix).observe(title, { childList: true, characterData: true, subtree: true });
  setInterval(fix, 1000);
})();
