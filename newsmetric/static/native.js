/** What a phone can do that a web page cannot. Every function also works, or quietly does nothing, in a browser. */
const bridge = globalThis.Capacitor;
export const native = bridge?.isNativePlatform?.() ?? false;
export const call = (plugin, method, options = {}) => bridge.nativePromise(plugin, method, options);

/** A light tick under the finger when something was chosen. */
export function tick(style = "LIGHT") {
  if (native) call("Haptics", "impact", { style }).catch(() => {});
}

/** Articles open on top of the app, so that closing them leads back to the same place. */
export function catchLinks() {
  if (!native) return;
  document.addEventListener("click", (event) => {
    const link = event.target.closest?.('a[target="_blank"]');
    if (!link || !/^https?:/.test(link.href)) return;
    event.preventDefault();
    call("Browser", "open", { url: link.href }).catch(() => window.open(link.href, "_blank"));
  });
}

/** True when shared, "copied" when the link is on the clipboard, false when the reader changed their mind. */
export async function share(title, url) {
  try {
    if (native) await call("Share", "share", { title, text: title, url });
    else if (navigator.share) await navigator.share({ title, url });
    else { await navigator.clipboard.writeText(`${title}\n${url}`); return "copied"; }
    return true;
  } catch { return false; }
}

/** The clock and battery at the top of a phone must stay readable, on the app's own background. */
export async function matchStatusBar(mode) {
  if (!native) return;
  await call("SystemBars", "setStyle", { style: mode === "dark" ? "DARK" : "LIGHT" }).catch(() => {});
  if (bridge.getPlatform() === "android") call("Page", "paint", { color: document.querySelector('meta[name="theme-color"]').content }).catch(() => {});
}
