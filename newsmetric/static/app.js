/** Ties it together: which screen is open, what it shows, and when the news is fetched again. */
import { fetchDigest, onPhone, server, setServer, tryAgainNow } from "./api.js";
import { showBriefing, wireBriefing } from "./briefing.js";
import { row, storyItem } from "./cards.js";
import { whatChanged } from "./changes.js";
import { showStory, wireSheet } from "./detail.js";
import { $, el } from "./dom.js";
import { drawEvolution } from "./evolution.js";
import { drawExplore, wireExplore } from "./explore.js";
import { Globe } from "./globe.js";
import { drawIcons } from "./icons.js";
import { catchLinks, matchStatusBar, native, tick } from "./native.js";
import { describe, personalise } from "./personal.js";
import { beginVisit, endVisit, leave, PAGE, setProfile, state } from "./reader.js";
import { saved } from "./saved.js";
import { drawSettings, drawStatus, wireSettings } from "./settings.js";
import { openSetup, wireSetup } from "./setup.js";
import { toast } from "./toast.js";
import { ago, count } from "./words.js";

const LISTS = ["today", "for-you", "explore", "saved"];
const PAGES = ["personalise", "settings", "evolution", "about"];
const TITLES = { today: "Today", "for-you": "For you", explore: "Explore", saved: "Saved", personalise: "Your answers", settings: "Settings", evolution: "How the ranking improves itself", about: "How the ranking works" };
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const wide = matchMedia("(min-width: 64rem)");

let screen = null;      // the tab or page that is showing now
let place = "";
let shown = PAGE;
let waiting = null;     // a newer digest that arrived while somebody was reading
const scrolls = new Map();

drawIcons();
catchLinks();
if (native) document.documentElement.classList.add("native");

const GLOW = 64; // the planet's glow runs on behind the first story (4rem in style.css)
const globe = new Globe($("globe"), {
  // Beside the stories the planet rises from below the window; on a phone, and for choosing a country, all of it is there.
  // From close by it fills the room between the words above it and the stories.
  fit: (w, h, dive = 0) => (wide.matches ? { x: w * 0.415, y: h * 0.74, r: Math.min(w * 0.42, h * 0.43), to: { x: w * 0.42, y: h * 0.58 }, fade: { top: under + (title - under) * dive, right: w * 0.24 } }
    : { ...(w >= 640 ? { x: w * 0.73, y: (h - GLOW) * 0.54, r: Math.min(w * 0.24, (h - GLOW) * 0.4) } : below(w, h - GLOW)), to: { x: w / 2, y: (title + h - GLOW) / 2 + 8 }, fade: { top: under + (title - under) * dive, bottom: GLOW + 40 } }),
  tilt: -10,
  onzoom: (zoom, most, dive) => { $("app").toggleAttribute("data-near", dive > 0.05); $("closer").disabled = zoom >= most; $("further").disabled = zoom <= 1; },
  onpick: (name) => { tick(); go(`#explore/${encodeURIComponent(name)}`); },
});

/* ---------- Going places. Every screen has an address, so the back button always does what it should. */

function read(hash) {
  const [name, ...rest] = hash.replace(/^#/, "").split("/");
  let part = rest.join("/");
  try { part = decodeURIComponent(part); } catch { part = ""; }
  return { name, part };
}
function go(hash, { replace = false } = {}) {
  if (hash === location.hash) return;
  const depth = (history.state?.depth ?? 0) + (replace ? 0 : 1);
  history[replace ? "replaceState" : "pushState"]({ depth }, "", hash);
  route();
}
/** Leaves what is open: one step back when we came from inside the app, otherwise to the tab below it. */
function back(fallback = `#${LISTS.includes(screen) ? screen : state.tab}`) {
  if (history.state?.depth) history.back();
  else go(fallback, { replace: true });
}

function route() {
  if (!state.digest) return;
  const { name, part } = read(location.hash);
  const overlay = name === "story" || name === "briefing";
  if (!overlay) {
    closeAll();
    nameStart();
    const next = LISTS.includes(name) || PAGES.includes(name) ? name : state.tab;
    if (next === "for-you" && !state.profile) { go("#personalise", { replace: true }); return; }
    open(next, part);
    return;
  }
  if (!screen) open(state.tab, "");
  if (name === "briefing") {
    close("story");
    const list = state.ranked.length ? state.ranked : worldStories();
    const mine = screen === "for-you";
    showBriefing(list.slice(0, mine ? state.profile.length : PAGE), mine);
  } else {
    const story = [...(state.ranked ?? []), ...state.digest.stories].find((s) => s.id === part) ?? state.kept.find((one) => one.story.id === part)?.story;
    if (!story) { toast("That story has left the ranking"); go(`#${screen}`, { replace: true }); return; }
    showStory(story, screen === "for-you" && state.ranked.some((s) => s.id === part));
    if (wide.matches && !$("briefing").open) { globe.focus(story.countries[0], story.id, story.score); caption(story.countries[0]); }
  }
}

const close = (id) => { if ($(id).open) $(id).close(); };
function closeAll() { close("story"); close("briefing"); }

function open(next, part) {
  const changes = next !== screen || (next === "explore" && part !== place);
  if (!changes) return;
  const draw = () => {
    if (screen) scrolls.set(screen, scrollY);
    if (LISTS.includes(screen)) leave();
    const first = screen === null;
    const same = screen === next;
    screen = next;
    place = part;
    if (next === "today" || next === "for-you") { state.tab = next; shown = firstPage(); saved.set("view", next === "for-you" ? "mine" : "world"); }
    $("app").hidden = !LISTS.includes(next);
    for (const id of PAGES) $(id).hidden = id !== next;
    $("app").dataset.screen = next;
    document.body.dataset.screen = next;
    document.title = next === "today" ? "NewsMetric: the ten stories that mattered today" : `${TITLES[next]} | NewsMetric`;
    const tab = PAGES.includes(next) ? (next === "personalise" ? "for-you" : "settings") : next;
    document.querySelectorAll("[data-tab]").forEach((a) => { if (a.dataset.tab === tab) a.setAttribute("aria-current", "page"); else a.removeAttribute("aria-current"); });
    if (LISTS.includes(next)) drawList(part);
    if (next === "personalise") openSetup(state.digest, state.profile, state.tasteAtLoad);
    if (next === "settings") drawSettings();
    if (next === "evolution") drawEvolution(state.digest.topics);
    if (next === "about") drawStatus();
    scrollTo(0, same ? Math.min(scrollY, scrolls.get(`${next}-top`) ?? 0) : LISTS.includes(next) ? scrolls.get(next) ?? 0 : 0);
    if (!first) (PAGES.includes(next) ? $(next).querySelector("h1") : $("day")).focus({ preventScroll: true });
  };
  if (screen && next !== screen && document.startViewTransition && !calm.matches) document.startViewTransition(draw);
  else draw();
}

/* ---------- The words above the planet */

let under = 160; // where those words end
let title = 120;
const measure = () => {
  const { top } = $("globe").getBoundingClientRect();
  under = $("lede").getBoundingClientRect().bottom - top;
  title = $("day").getBoundingClientRect().bottom - top;
};

/** On a phone the planet takes the room the words leave it. */
function below(w, h) {
  const r = Math.min(w * 0.43, (h - under) / 2 - 8);
  return { x: w / 2, y: under + 10 + r, r };
}

function intro(title, text) {
  $("day").textContent = title;
  const lede = $("lede").cloneNode(); // a new one: Safari cuts new text off at the width of the old
  lede.textContent = text;
  $("lede").replaceWith(lede);
  measure();
}

/* ---------- The lists */

const worldStories = () => state.digest.stories.slice(0, state.digest.world_count);
const firstPage = () => (state.tab === "for-you" ? state.profile.length : PAGE);

const watchSeen = new IntersectionObserver((entries) => {
  for (const entry of entries) if (entry.isIntersecting) state.seenNow.add(entry.target.closest(".story").dataset.id);
}, { threshold: 0.6 }); // watches headlines: a whole story can be taller than a phone

// The planet follows the story at reading height.
const inView = new Set();
const watchPlace = new IntersectionObserver((entries) => {
  for (const { target, isIntersecting } of entries) if (isIntersecting) inView.add(target); else inView.delete(target);
  const top = [...$("stories").children].find((item) => inView.has(item));
  if (top) turnTo(top.dataset.id);
}, { rootMargin: "-32% 0px -67% 0px" });

let facing = null;
function turnTo(id) {
  if (facing === id) return;
  facing = id;
  for (const item of $("stories").children) item.classList.toggle("facing", item.dataset.id === id);
  const story = state.ranked.find((s) => s.id === id);
  globe.focus(story?.countries[0], id, story?.score);
  caption(story?.countries[0]);
}

function caption(name) {
  const number = name ? state.digest.stories.filter((s) => s.countries.includes(name)).length : 0;
  $("caption").hidden = !number;
  if (!number) return;
  $("caption").href = `#explore/${encodeURIComponent(name)}`;
  $("caption").replaceChildren(el("b", {}, name), el("span", {}, `${count(number, "story", "stories")} today`));
}

function say(title, text, ...actions) {
  $("message").replaceChildren(el("h2", {}, title), el("p", {}, text), ...actions);
  $("message").hidden = false;
  $("stories").replaceChildren();
  $("end").hidden = true;
  $("strip").hidden = true;
}
const button = (label, action, primary = true) => el("button", { type: "button", className: `button${primary ? " primary" : ""}`, onclick: action }, label);

/** One line for somebody who was here before. */
function drawStrip(stories) {
  const fresh = state.lastVisit ? stories.filter((s) => s.first > state.lastVisit).length : 0;
  const changed = stories.filter((s) => whatChanged(s, state.lastVisit).length).length;
  const facts = [fresh ? `${count(fresh, "story is", "stories are")} new` : "", changed ? `${changed} ${changed === 1 ? "has" : "have"} changed` : ""].filter(Boolean);
  $("strip").hidden = !facts.length && !state.offline;
  $("strip").textContent = state.offline ? `You are offline. This is the news from ${ago(state.digest.generated_at)}.` : `Since your last visit, ${facts.join(" and ")}.`;
}

function nameStart() {
  $("start").lastElementChild.textContent = saved.get("briefed", 0) === state.digest.generated_at ? "Read the briefing again" : "Start the briefing";
}

function drawList(part = place) {
  const { digest } = state;
  const at = new Date(digest.generated_at * 1000);
  const mine = screen === "for-you";
  watchSeen.disconnect();
  watchPlace.disconnect();
  inView.clear();
  facing = null;
  $("finder").hidden = screen !== "explore";
  $("start").hidden = screen !== "today" && !mine;
  $("change").hidden = !mine;
  $("message").hidden = true;
  $("strip").hidden = true;
  $("caption").hidden = true;
  document.querySelectorAll("[data-needs-proof]").forEach((one) => { one.hidden = !digest.under_reported_ready; });
  nameStart();

  if (screen === "explore") {
    intro(part || "Explore",
      part ? (digest.stories.some((s) => s.countries.includes(part)) ? "Everything we have from here today." : "A quiet day here, as far as we can see.") : "Turn the planet, zoom in and tap a country.");
    drawExplore(globe, part);
    return;
  }
  if (screen === "saved") {
    intro("Saved",
      "Kept on this device until you remove them.");
    const stories = state.kept.map((one) => one.story);
    globe.show(stories.length ? stories : digest.stories);
    globe.focus(stories[0]?.countries[0] ?? null, stories[0]?.id, stories[0]?.score);
    state.ranked = [];
    $("end").hidden = true;
    if (!stories.length) { say("Nothing saved yet", "Press the bookmark on a story to keep it here, also after it has left the ranking.", button("See today’s stories", () => go("#today"))); return; }
    $("stories").className = "stories rows-list";
    $("stories").replaceChildren(...state.kept.map(({ story, at: when }) => row(story, { note: `Saved ${ago(when)}`, after: () => { if (screen === "saved") drawList(); } })));
    return;
  }

  intro(mine ? "For you" : new Intl.DateTimeFormat("en-GB", { weekday: "long", day: "numeric", month: "long" }).format(at),
    mine ? describe(state.profile, digest) : "The last 24 hours in ten stories. The bigger the headline, the more it matters.");
  const stories = mine ? personalise(digest, state.profile, state.tasteAtLoad) : worldStories();
  state.ranked = stories;
  globe.show(stories);
  if (!stories.length) {
    if (mine) say("Nothing fits your answers right now", "Allow more topics to see more stories.", button("Change your answers", () => go("#personalise")));
    else say("No stories in the last 24 hours", "The outlets have not published anything new. Try again later.", button("Try again", load));
    return;
  }
  const visible = stories.slice(0, shown);
  $("stories").className = "stories";
  $("stories").replaceChildren(...visible.map((story) => storyItem(story, mine)));
  for (const item of $("stories").children) { watchSeen.observe(item.querySelector("h2")); watchPlace.observe(item); }
  drawStrip(visible);
  turnTo(stories[0].id);
  const left = stories.length - visible.length;
  $("end").hidden = false;
  $("done").textContent = shown > firstPage() ? `${visible.length} stories shown.` : mine ? "That’s your news for now. You’re done." : "That’s the news that mattered. You’re done.";
  $("invite").hidden = mine || Boolean(state.profile);
  $("more").hidden = left <= 0;
  $("more").textContent = `Show ${Math.min(PAGE, left)} more`;
  $("more").onclick = () => {
    const before = shown;
    shown += PAGE;
    drawList();
    $("stories").children[before]?.querySelector("a")?.focus({ preventScroll: true });
  };
}

/* ---------- Fetching */

function take(digest) {
  waiting = null;
  state.digest = digest;
  const now = screen;
  if (!now) { route(); return; }
  if (LISTS.includes(now)) { shown = Math.max(shown, state.profile || now !== "for-you" ? firstPage() : PAGE); drawList(); }
}

const busyReading = () => scrollY > 120 || $("story").open || $("briefing").open || screen === "personalise";

function starting(title, text, ...actions) {
  $("app").dataset.screen = "starting";
  document.body.dataset.screen = "starting";
  $("finder").hidden = true;
  $("start").hidden = true;
  intro("NewsMetric",
    "The stories that mattered today, and why.");
  say(title, text, ...actions);
}

/** An app that cannot rank the news itself, or never reached its server, has to be told where one is. */
function askForServer() {
  const input = el("input", { value: server(), inputMode: "url", autocapitalize: "none", spellcheck: false, autocomplete: "off", "aria-label": "Server address", placeholder: "192.168.1.5:8000" });
  const note = el("p", { className: "hint", role: "status" });
  starting("Connect to your news", "The news comes from a NewsMetric server here. Start one on your computer, then enter its address.",
    el("form", { className: "add", onsubmit: async (event) => {
      event.preventDefault();
      input.blur();
      if (setServer(input.value) === null) { note.textContent = "That is not an address. Try something like 192.168.1.5:8000."; return; }
      note.textContent = "Connecting";
      if (!await load()) $("message").querySelector(".hint").textContent = "No answer from this address. Check that the server is running and that the phone is on the same network.";
    } }, input, el("button", { className: "button primary" }, "Connect")), note);
}

let timer;
async function load() {
  clearTimeout(timer);
  let wait = 5 * 60_000;
  let fine = false;
  document.documentElement.classList.toggle("alone", onPhone());
  try {
    const { digest, collecting, offline, ranking } = await fetchDigest();
    ranking?.then(load);
    if (collecting) {
      if (!state.digest) starting("Collecting today’s news", "The first ranking takes about a minute. This page will update by itself.");
      wait = 3000;
      fine = true;
    } else {
      const turned = state.offline !== Boolean(offline);
      state.offline = Boolean(offline);
      fine = !offline;
      if (offline) wait = 30_000;
      if (digest.generated_at !== state.digest?.generated_at) {
        if (state.digest && busyReading()) {
          if (waiting?.generated_at !== digest.generated_at) toast("A newer ranking is ready", "Show it", () => { take(waiting); closeAll(); go(`#${state.tab}`); scrollTo(0, 0); });
          waiting = digest;
        } else take(digest);
      } else if (turned && (screen === "today" || screen === "for-you")) drawStrip(state.ranked.slice(0, shown));
      if (screen === "settings") drawStatus();
    }
  } catch (error) {
    const asking = native && (!onPhone() || error.code === "UNAVAILABLE"); // a few old phones cannot run the engine
    if (!state.digest) {
      if (asking) askForServer();
      else starting("The news could not be loaded", "Check your connection, then try again.", button("Try again", () => { tryAgainNow(); load(); }));
    }
    wait = asking && !state.digest ? 24 * 3600_000 : 30_000; // do not wipe an address while it is being typed
  }
  clearTimeout(timer); // of a load that overlapped with this one
  timer = setTimeout(load, wait);
  return fine;
}

/* ---------- Wiring */

document.addEventListener("click", (event) => {
  const link = event.target.closest?.('a[href^="#"]');
  if (!link || event.metaKey || event.ctrlKey || event.shiftKey || event.button) return;
  event.preventDefault();
  const hash = link.getAttribute("href");
  if (hash === "#skip") { $("stories").focus(); return; }
  if (!state.digest) return;
  const tab = link.closest(".tabs");
  if (tab) tick();
  if (tab && link.dataset.tab === screen && !place) { scrollTo({ top: 0, behavior: calm.matches ? "auto" : "smooth" }); return; }
  if (link.classList.contains("leave")) { back("#settings"); return; }
  go(hash);
});
addEventListener("popstate", route);
if ("scrollRestoration" in history) history.scrollRestoration = "manual";

for (const id of ["story", "briefing"]) {
  const box = $(id);
  box.querySelector("[data-close]").addEventListener("click", () => back());
  box.addEventListener("cancel", (event) => { event.preventDefault(); back(); }); // the Escape key
  box.addEventListener("click", (event) => { if (event.target === box && id === "story") back(); }); // beside the sheet
}
wireBriefing(() => back());
wireSheet(() => back());
wireExplore(globe, go);
$("closer").onclick = () => { tick(); globe.step(1.7); };
$("further").onclick = () => { tick(); globe.step(1 / 1.7); };
wireSettings(load);
wireSetup({
  onSave(profile) {
    setProfile({ ...profile, learn: profile.learn && state.choices.learn, share: profile.share && state.choices.share });
    state.tab = "for-you";
    scrolls.delete("for-you");
    go("#for-you", { replace: true });
  },
  onCancel: () => back("#today"),
});
addEventListener("pointerdown", ({ pointerType }) => { document.documentElement.toggleAttribute("data-touch", pointerType === "touch"); }, true);
addEventListener("keydown", () => document.documentElement.removeAttribute("data-touch"), true);
addEventListener("keydown", (event) => {
  if (event.key !== "/" || event.metaKey || event.ctrlKey || /^(INPUT|SELECT|TEXTAREA)$/.test(event.target.tagName) || !state.digest || document.querySelector("dialog[open]")) return;
  event.preventDefault();
  go("#explore");
  setTimeout(() => $("search").focus(), 60);
});
addEventListener("themechange", ({ detail }) => { matchStatusBar(detail); globe.draw(); if (state.digest && LISTS.includes(screen)) drawList(); });
matchStatusBar(document.documentElement.dataset.mode);
wide.addEventListener("change", () => { globe.resize(); });
addEventListener("resize", measure);
document.fonts.ready.then(() => { measure(); globe.draw(); });
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "hidden") { leave(); endVisit(); } else if (state.digest) { beginVisit(); load(); }
});
addEventListener("pagehide", () => { leave(); endVisit(); });
addEventListener("online", load);
if ("serviceWorker" in navigator && !native) navigator.serviceWorker.register("/sw.js").catch(() => {});
load();
