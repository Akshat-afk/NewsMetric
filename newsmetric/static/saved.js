/** What this device remembers. Small things in localStorage, the last digest in IndexedDB, so the news opens without a connection. */
export const saved = {
  get(key, fallback) {
    try { return JSON.parse(localStorage.getItem(`newsmetric.${key}`)) ?? fallback; } catch { return fallback; }
  },
  set(key, value) {
    try { localStorage.setItem(`newsmetric.${key}`, JSON.stringify(value)); } catch { /* private mode: works until reload */ }
  },
};

const open = () => new Promise((resolve, reject) => {
  const request = indexedDB.open("newsmetric", 1);
  request.onupgradeneeded = () => request.result.createObjectStore("kept");
  request.onsuccess = () => resolve(request.result);
  request.onerror = () => reject(request.error);
});

async function run(mode, work) {
  try {
    const db = await open();
    return await new Promise((resolve, reject) => {
      const request = work(db.transaction("kept", mode).objectStore("kept"));
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error);
    }).finally(() => db.close());
  } catch { return undefined; } // no storage: the app then needs a connection, nothing more
}
export const keep = (key, value) => run("readwrite", (store) => store.put(value, key));
export const kept = (key) => run("readonly", (store) => store.get(key));
