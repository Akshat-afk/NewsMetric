/** Lets the app open without a connection. It asks the network first, so nobody is left with an old version;
 * the news itself is kept by saved.js. */
const CACHE = "newsmetric-1";
const SHELL = ["/", "/static/style.css", "/static/theme.js", "/static/app.js", "/static/world.json", "/static/coasts.json", "/static/icon.svg", "/static/manifest.webmanifest",
  "/static/fonts/archivo-latin-standard-normal.woff2",
  ...["api", "briefing", "cards", "changes", "config", "detail", "dom", "evolution", "explore", "globe", "heat", "icons", "native", "personal", "reader", "saved", "settings", "setup", "taste", "toast", "words"].map((name) => `/static/${name}.js`)];

self.addEventListener("install", (event) => {
  event.waitUntil(caches.open(CACHE).then((cache) => cache.addAll(SHELL)).then(() => self.skipWaiting()));
});
self.addEventListener("activate", (event) => {
  event.waitUntil(caches.keys().then((keys) => Promise.all(keys.filter((key) => key !== CACHE).map((key) => caches.delete(key)))).then(() => self.clients.claim()));
});
self.addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  if (event.request.method !== "GET" || url.origin !== location.origin || url.pathname.startsWith("/api/")) return;
  const key = url.pathname; // without the query, so that every address of the page finds the same copy
  event.respondWith(fetch(event.request).then((response) => {
    if (response.ok && (key === "/" || key.startsWith("/static/"))) { const copy = response.clone(); event.waitUntil(caches.open(CACHE).then((cache) => cache.put(key, copy))); }
    return response;
  }).catch(async () => (await caches.match(key)) ?? Response.error()));
});
