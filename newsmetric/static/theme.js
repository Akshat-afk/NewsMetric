// Runs before the page is drawn, so a reader who chose light or dark never sees the other one flash by.
(() => {
  const wanted = matchMedia("(prefers-color-scheme: dark)");
  const apply = () => {
    let choice = null;
    try { choice = JSON.parse(localStorage.getItem("newsmetric.theme")); } catch { /* private mode */ }
    const mode = choice === "light" || choice === "dark" ? choice : wanted.matches ? "dark" : "light";
    document.documentElement.dataset.mode = mode;
    document.querySelector('meta[name="theme-color"]').content = mode === "dark" ? "#160b21" : "#efebf6";
    dispatchEvent(new CustomEvent("themechange", { detail: mode }));
  };
  wanted.addEventListener("change", apply);
  globalThis.applyTheme = apply;
  apply();
})();
