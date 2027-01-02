/** Settings: appearance, what was learned, where the news comes from. */
import { onPhone, server, setServer } from "./api.js";
import { $, el } from "./dom.js";
import { native, tick } from "./native.js";
import { describe } from "./personal.js";
import { choice, setChoice, setTaste, state } from "./reader.js";
import { saved } from "./saved.js";
import { empty, forget, learned } from "./taste.js";
import { ago } from "./words.js";

let installer = null;
let reload;
addEventListener("beforeinstallprompt", (event) => { event.preventDefault(); installer = event; if (state.digest) drawInstall(); });

function nameOf(key) {
  const [kind, name] = [key.slice(0, key.indexOf(":")), key.slice(key.indexOf(":") + 1)];
  const { topics, interests } = state.digest;
  if (kind === "topic") return topics[name];
  if (kind === "interest") return interests?.[name.split("/")[0]]?.[name.split("/")[1]];
  return name;
}

function drawLearned() {
  const items = learned(state.taste, Date.now() / 1000).filter(({ key }) => nameOf(key)).slice(0, 12);
  $("learned").replaceChildren(...items.map(({ key, value }) => el("li", {}, el("button", {
    type: "button", className: "chip gone", "aria-label": `Forget ${nameOf(key)}`,
    onclick: () => { tick(); forget(state.taste, key); setTaste(state.taste); drawLearned(); },
  }, `${value > 0 ? "More" : "Less"} ${nameOf(key)}`, el("span", { "aria-hidden": "true" }, "×")))));
  $("learned").hidden = !items.length;
  $("learned-none").hidden = items.length > 0;
  $("forget-all").hidden = !items.length;
}

const toggle = (key, label, note) => el("label", { className: "switch" },
  el("span", {}, el("b", {}, label), el("small", {}, note)),
  el("input", { type: "checkbox", role: "switch", checked: choice(key), onchange: (event) => { tick(); setChoice(key, event.target.checked); } }));

function drawInstall() {
  const installed = native || matchMedia("(display-mode: standalone)").matches || navigator.standalone;
  const apple = /iPhone|iPad/.test(navigator.userAgent) || (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1);
  $("install-box").hidden = installed || !(installer || apple);
  $("install").hidden = !installer;
  $("install-text").textContent = installer ? "It opens like any other app, and shows the last news without a connection."
    : "Press the share button in Safari, then “Add to Home Screen”.";
}

export function drawStatus() {
  const { digest, offline } = state;
  const box = $("status");
  box.textContent = `${offline ? "No connection. This is the news from" : "Updated"} ${ago(digest.generated_at)}, from ${digest.outlets.length} outlets.`;
  $("outlets").textContent = `In this ranking: ${digest.outlets.join(", ")}.${digest.outlets_failed.length ? ` Could not be reached this time: ${digest.outlets_failed.join(", ")}.` : ""}`;
}

export function drawSettings() {
  $("answers").textContent = state.profile ? describe(state.profile, state.digest) : "You have not chosen anything yet. Say what you follow, and “For you” makes a page from it.";
  $("answers-link").textContent = state.profile ? "Change your answers" : "Choose what you follow";
  const theme = saved.get("theme", "auto");
  $("theme").replaceChildren(...[["Like my device", "auto"], ["Light", "light"], ["Dark", "dark"]].map(([label, value]) => el("label", { className: "level" },
    el("input", { type: "radio", name: "theme", checked: theme === value, onchange: () => { tick(); saved.set("theme", value); globalThis.applyTheme(); } }), el("span", {}, label))));
  drawLearned();
  $("switches").replaceChildren(
    toggle("learn", "Learn from what I open", "Shapes only your own page, on this device."),
    toggle("share", "Help improve the ranking", onPhone() ? "Counts only “this story was opened, the one above it was not”. It stays on this phone."
      : "Sends only “this story was opened, the one above it was not”. No name, no id, no history."));
  drawInstall();
  $("server-box").hidden = !native;
  $("server").value = server();
  drawStatus();
}

export function wireSettings(load) {
  reload = load;
  $("forget-all").addEventListener("click", () => { setTaste(empty()); drawLearned(); });
  $("install").addEventListener("click", async () => { installer.prompt(); await installer.userChoice; installer = null; drawInstall(); });
  $("server-form").addEventListener("submit", async (event) => {
    event.preventDefault();
    $("server").blur();
    if (setServer($("server").value) === null) { $("server-status").textContent = "That is not an address. Try something like 192.168.1.5:8000."; return; }
    $("server").value = server();
    $("server-status").textContent = onPhone() ? "Collecting the news" : "Connecting";
    const fine = await reload();
    $("server-status").textContent = onPhone() ? (fine ? "This phone now ranks the news itself." : "The news could not be collected. Check your connection.")
      : fine ? "Connected." : "No answer from this address. Check that the server is running and that the phone is on the same network.";
    drawSettings();
  });
}
