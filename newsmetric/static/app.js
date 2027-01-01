import { historyLine, visitStart, whatChanged } from "./changes.js";
import { $, el } from "./dom.js";
import { drawEvolution } from "./evolution.js";
import { describe, normalise, personalise } from "./personal.js";
import { openSetup, wireSetup } from "./setup.js";
import { comparisons, learnOpen, learnPress, learnSkip, learnShown, normaliseTaste } from "./taste.js";

const PAGE = 10;
const SETUP = "#personalise";
const SCREENS = { [SETUP]: "personalise", "#evolution": "evolution" };
const list = new Intl.ListFormat("en", { type: "conjunction" });

const saved = {
  get(key, fallback) {
    try { return JSON.parse(localStorage.getItem(`newsmetric.${key}`)) ?? fallback; } catch { return fallback; }
  },
  set(key, value) {
    try { localStorage.setItem(`newsmetric.${key}`, JSON.stringify(value)); } catch { /* private mode: works until reload */ }
  },
};

const state = {
  digest: null,
  view: saved.get("view", "world"),
  profile: null, // the reader's answers, or null until they have given some
  votes: saved.get("votes", {}),
  shown: PAGE,
  open: new Set(),
  taste: normaliseTaste(saved.get("taste", null)),
  presses: saved.get("presses", {}),
  lastVisit: visitStart(saved.get("visit", { last: saved.get("lastVisit", 0) }), Date.now() / 1000),
  ranked: [],
  seenNow: new Set(),
  openedNow: new Set(),
  reported: new Set(),
  counted: new Set(),
};
// The page keeps the order it had when it was opened: stories must not jump while someone is reading.
state.tasteAtLoad = { ...structuredClone(state.taste), openedBefore: new Set(Object.keys(state.taste.opened)) };
if (saved.get("profile", null)) state.profile = normalise(saved.get("profile", null));
else state.view = "world";
state.shown = firstPage();

const webLink = (url) => (/^https?:\/\//i.test(url) ? url : "#");
const link = (text, url, onopen) => el("a", {
  href: webLink(url), target: "_blank", rel: "noopener noreferrer", onclick: onopen, onauxclick: (event) => { if (event.button === 1) onopen(); },
}, text);

function ago(seconds) {
  const minutes = Math.max(0, Math.round((Date.now() / 1000 - seconds) / 60));
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.round(minutes / 60);
  return hours < 48 ? `${hours} hr ago` : `${Math.round(hours / 24)} days ago`;
}

const covered = (story) => {
  const count = (n, word) => `${n} ${word}${n === 1 ? "" : "s"}`;
  const copied = story.report_count < story.outlet_count ? `, ${count(story.report_count, "separate report")}` : "";
  return `Covered by ${count(story.outlet_count, "outlet")}${copied}`;
};
const why = (story) => `${[...story.why, covered(story)].join(". ")}.`;

/** A claim that few reported something grave, with the reports we did find as proof. */
function claimItem(claim) {
  const some = `${claim.separate} separate ${claim.separate === 1 ? "report" : "reports"}`;
  return el("li", { className: "story" },
    el("h2", { style: "--size: 1.25rem; --weight: 700" }, link(claim.title, claim.url)),
    el("p", { className: "why" }, `${claim.reason}. We checked ${claim.sites.toLocaleString("en")} sites over ${claim.days} days and found ${some}${claim.carried > claim.separate ? `, carried by ${claim.carried} sites` : ""}:`),
    el("ul", { className: "proof" }, ...claim.reports.map((r) => el("li", {}, el("b", {}, r.outlet), " ", link(r.title, r.url), " ", el("time", {}, ago(r.published))))));
}

function rankedStories() {
  const { stories, world_count: count } = state.digest;
  if (state.view === "missed") return state.digest.under_reported;
  return state.view === "world" ? stories.slice(0, count) : personalise(state.digest, state.profile, state.tasteAtLoad);
}

function firstPage() {
  return state.view === "mine" ? state.profile.length : PAGE;
}

function voter() {
  let id = saved.get("voter", null);
  if (!id) {
    const bytes = crypto.getRandomValues(new Uint8Array(16));
    id = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
    saved.set("voter", id);
  }
  return id;
}

/** Two buttons of which at most one is on. `send` gets the new direction and the old one, 0 for off. */
function twoWay(question, labels, chosen, send) {
  const output = el("output");
  let current = chosen;
  const buttons = [1, -1].map((direction, i) => el("button", {
    type: "button", "aria-pressed": String(current === direction),
    onclick: async () => {
      const next = current === direction ? 0 : direction;
      output.textContent = "";
      try {
        output.textContent = await send(next, current);
        current = next;
        buttons.forEach((b, j) => b.setAttribute("aria-pressed", String(next === [1, -1][j])));
      } catch (error) {
        output.textContent = error.message;
      }
    },
  }, labels[i]));
  return el("div", { className: "vote" }, el("p", {}, question), ...buttons, output);
}

const votePanel = (story) => twoWay("Is this in the right place for the world?", ["Should rank higher", "Should rank lower"],
  state.votes[story.id] ?? 0, async (next) => {
    const response = await fetch("/api/votes", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ story_id: story.id, voter: voter(), direction: next }),
    }).catch(() => null);
    if (!response?.ok) {
      throw new Error(response?.status === 429 ? "You have voted a lot this hour. Try again later."
        : "Your vote was not saved. Check your connection and try again.");
    }
    if (next) state.votes[story.id] = next; else delete state.votes[story.id];
    saved.set("votes", state.votes);
    return next ? "Vote saved" : "Vote removed";
  });

const tastePanel = (story) => twoWay("Is this right for you?", ["More like this", "Less like this"],
  state.presses[story.id] ?? 0, async (next, old) => {
    const now = Date.now() / 1000;
    if (old) learnPress(state.taste, story, old, now, true);
    if (next) learnPress(state.taste, story, next, now);
    if (next) state.presses[story.id] = next; else delete state.presses[story.id];
    saved.set("presses", state.presses);
    saved.set("taste", state.taste);
    return next ? "Saved in this browser. Your page changes the next time you open it." : "Taken back";
  });

/** A reader opened a story: to read it, or to see why it ranks where it does. */
function opened(story) {
  state.openedNow.add(story.id);
  state.seenNow.add(story.id);
  if (state.profile?.learn === false) return;
  learnOpen(state.taste, story, Date.now() / 1000);
  saved.set("taste", state.taste);
}

/** When the page is left: learn from what was skipped, and share the comparison without any id. */
function leave() {
  const shown = state.ranked.filter((s) => state.seenNow.has(s.id));
  if (state.view === "mine" && state.profile?.learn !== false) {
    for (const story of shown.filter((s) => !state.counted.has(s.id))) {
      state.counted.add(story.id);
      learnShown(state.taste, story, Date.now() / 1000);
    }
    saved.set("taste", state.taste);
  }
  const fresh = new Set([...state.openedNow].filter((id) => !state.reported.has(id)));
  if (!fresh.size) return;
  const pairs = comparisons(shown, state.openedNow).filter(([id]) => fresh.has(id));
  fresh.forEach((id) => state.reported.add(id));
  if (state.profile?.learn !== false) {
    const byId = new Map(shown.map((s) => [s.id, s]));
    for (const [, skipped] of pairs) learnSkip(state.taste, byId.get(skipped), Date.now() / 1000);
    saved.set("taste", state.taste);
  }
  if (pairs.length && sharing()) {
    navigator.sendBeacon?.("/api/opens", new Blob([JSON.stringify({ pairs })], { type: "application/json" }));
  }
}
const sharing = () => !navigator.globalPrivacyControl && state.profile?.share !== false;

const watcher = new IntersectionObserver((entries) => {
  for (const entry of entries) if (entry.isIntersecting) state.seenNow.add(entry.target.closest(".story").dataset.id);
}, { threshold: 0.6 }); // watches headlines: a whole story can be taller than a phone

function partsList(title, parts) {
  return [el("h3", {}, title), el("ul", {}, ...parts.map((p) => el("li", { className: "part" },
    el("b", {}, p.name),
    el("span", { className: "meter", role: "img", "aria-label": `${p.level.toFixed(1)} out of 3` },
      el("i", { style: { "--level": p.level } })),
    el("small", {}, p.reason))))];
}

function panel(story, more, mine) {
  const topic = state.digest.topics[story.topic];
  const factor = { sport: "Sport", culture: "Culture", crime: "Crime" }[story.topic];
  return el("div", { className: "panel" },
    el("section", {},
      ...(mine ? partsList(`Scores ${Math.round(story.field)} out of 100 in ${topic}`, more.field.parts)
        : partsList(`Scores ${Math.round(story.score)} out of 100`, more.parts)),
      mine ? el("p", { className: "note" }, `Its importance to the whole world is ${Math.round(story.score)} out of 100.`)
        : factor ? el("p", { className: "note" }, `${factor} stories count for less in the world ranking.`) : null),
    el("section", { className: "sources" },
      el("h3", {}, "Read it at"),
      el("ul", {}, ...more.sources.map((s) => el("li", {},
        el("b", {}, s.outlet), " ", link(s.title, s.url, () => opened(story)), " ",
        el("time", {}, `${s.language ? `translated from ${s.language}, ` : ""}${ago(s.published)}`)))),
      more.developments.length > 1 ? el("div", { className: "related" },
        el("h3", {}, "How it developed"),
        el("ul", {}, ...more.developments.map((d) => el("li", {}, el("time", {}, ago(d.at)), " ",
          historyLine(d) ?? link(d.text, d.url, () => opened(story)))))) : null,
      more.related.length ? el("div", { className: "related" },
        el("h3", {}, "Part of the same story"),
        el("ul", {}, ...more.related.map((s) => el("li", {}, el("b", {}, s.outlet), " ", link(s.title, s.url, () => opened(story)))))) : null),
    mine ? tastePanel(story) : votePanel(story));
}

function storyItem(story) {
  const mine = state.view === "mine";
  const changed = whatChanged(story, state.lastVisit);
  const score = mine ? story.field : story.score;
  const size = Math.min(1, Math.max(0, mine ? (score - 30) / 55 : (score - 47) / 27));
  const bar = mine ? story.field_bar : story.bar;
  const isNew = state.lastVisit && story.first > state.lastVisit;
  const details = el("details", { className: "more", open: state.open.has(story.id) },
    el("summary", {}, "Why it is here and where to read it"));
  const fill = async () => {
    if (details.querySelector(".panel, .loading")) return;
    const loading = el("p", { className: "loading note", role: "status" }, "Loading");
    details.append(loading);
    try {
      const response = await fetch(`/api/stories/${encodeURIComponent(story.id)}`);
      if (!response.ok) throw new Error(response.status);
      loading.replaceWith(panel(story, await response.json(), mine));
    } catch {
      loading.className = "failed note";
      loading.textContent = "The details could not be loaded. Close this and open it again.";
    }
  };
  details.addEventListener("toggle", () => {
    if (details.open) {
      details.querySelector(".failed")?.remove();
      if (!state.open.has(story.id)) opened(story);
      state.open.add(story.id);
      fill();
    } else state.open.delete(story.id);
  });
  if (details.open) fill();
  const label = mine ? `${Math.round(score)} in ${state.digest.topics[story.topic]}` : String(Math.round(score));
  const item = el("li", { className: "story", "data-id": story.id, style: { "--size": size.toFixed(3), "--score": score } },
    el("div", { className: "scale" },
      el("span", { className: "bar", "aria-hidden": "true" },
        ...bar.map(([name, points]) => el("span", { title: name, style: { "--points": points } }))),
      el("b", { "aria-label": mine ? `Scores ${label}, out of 100` : `Importance ${label} out of 100` }, label),
      isNew ? el("span", { className: "new" }, "New since your last visit") : null),
    el("h2", {}, link(story.title, story.url, () => opened(story))),
    story.summary ? el("p", { className: "summary" }, story.summary) : null,
    story.language ? el("p", { className: "because" }, `Translated from ${story.language} by this app. The original may say it better.`) : null,
    changed.length ? el("div", { className: "changed" }, el("b", {}, "Since your last visit"),
      el("ul", {}, ...changed.map((line) => el("li", {}, line)))) : null,
    el("p", { className: "why" }, mine ? `${covered(story)}${story.regions > 1 && story.report_count === story.outlet_count ? ` in ${story.regions} regions` : ""}. Updated ${ago(story.updated)}.` : why(story)),
    story.note || story.because?.length
      ? el("p", { className: "because" }, `${story.note ?? `Here because of ${list.format(story.because)}`}.`) : null,
    details);
  watcher.observe(item.querySelector("h2"));
  return item;
}

function message(title, text, label, action) {
  $("message").replaceChildren(el("h2", {}, title), el("p", {}, text),
    label ? el("button", { type: "button", onclick: action }, label) : "");
  $("message").hidden = false;
  $("stories").replaceChildren();
  $("end").hidden = true;
}

function renderControls() {
  document.querySelectorAll("[data-view]").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.view === state.view)));
  document.querySelectorAll("[data-needs-proof]").forEach((part) => { part.hidden = !state.digest.under_reported_ready; });
  $("mine").hidden = state.view !== "mine";
  if (state.view === "mine") $("answers").textContent = describe(state.profile, state.digest);
}

function renderStatus() {
  const { generated_at: at, outlets, outlets_failed: failed } = state.digest;
  const old = Date.now() / 1000 - at > 3 * 3600;
  $("status").textContent = old
    ? `Last updated ${ago(at)}. Newer stories may be missing.`
    : `Updated ${ago(at)} from ${outlets.length} outlets`;
  $("outlets").textContent = `Outlets in this ranking: ${outlets.join(", ")}.`
    + (failed.length ? ` Could not be reached this time: ${failed.join(", ")}.` : "");
  $("day").textContent = new Intl.DateTimeFormat(undefined, { weekday: "long", day: "numeric", month: "long" }).format(new Date(at * 1000));
}

function render() {
  if (state.view === "missed" && !state.digest.under_reported_ready) state.view = "world"; // shown only while its claims pass their test
  renderStatus();
  renderControls();
  const stories = rankedStories();
  $("lede").textContent = state.view === "missed"
    ? "Grave news that we found in very few places, with every report we found. With so few sources, read it with extra care."
    : state.view === "world"
    ? "The ten stories that mattered most in the last 24 hours. The bigger the headline, the more it matters."
    : "The biggest stories in what you follow, and some the whole world is watching. Headline size shows how big each one is in its own topic.";
  if (!stories.length) {
    if (state.view === "missed") message("Nothing found right now", "Every grave story we know of was widely reported, or we could not check it well enough to say.");
    else if (state.view === "mine") message("Nothing fits your answers right now", "Allow more topics to see more stories.", "Change your answers", () => { location.hash = SETUP; });
    else message("No stories in the last 24 hours", "The outlets have not published anything new. Try again later.", "Try again", load);
    return;
  }
  $("message").hidden = true;
  state.ranked = stories;
  const visible = stories.slice(0, state.shown);
  watcher.disconnect();
  $("stories").replaceChildren(...visible.map(state.view === "missed" ? claimItem : storyItem));
  const left = stories.length - visible.length;
  $("end").hidden = false;
  $("done").textContent = state.shown === firstPage() ? (state.view === "missed" ? "That’s everything we found." : state.view === "mine" ? "That’s your news for now. You’re done." : "That’s the news that mattered. You’re done.") : `${visible.length} stories shown.`;
  $("more").hidden = left <= 0;
  $("more").textContent = `Show ${Math.min(PAGE, left)} more`;
}

function show(view) {
  state.view = view;
  state.shown = firstPage();
  saved.set("view", view);
  if (state.digest) render();
}

/** Other screens have their own address, so the browser's back button leaves them. */
function route() {
  const wanted = state.digest ? SCREENS[location.hash] ?? "reading" : "reading";
  if (!$(wanted).hidden) return;
  for (const id of ["reading", ...Object.values(SCREENS)]) $(id).hidden = id !== wanted;
  if (wanted === "personalise") openSetup(state.digest, state.profile, state.taste);
  if (wanted === "evolution") drawEvolution(state.digest.topics);
  scrollTo(0, 0);
  $(wanted).querySelector("h1").focus({ preventScroll: true });
}

function leaveScreen() {
  history.replaceState(null, "", location.pathname);
  route();
}

let timer;
async function load() {
  clearTimeout(timer);
  let wait = 5 * 60_000;
  try {
    const response = await fetch("/api/digest");
    if (response.status === 202) {
      if (!state.digest) message("Collecting today’s news", "The first ranking takes about a minute. This page will update by itself.");
      wait = 3000;
    } else if (!response.ok) {
      throw new Error(response.status);
    } else {
      const digest = await response.json();
      const changed = digest.generated_at !== state.digest?.generated_at;
      state.digest = digest;
      if (changed) render(); else renderStatus();
      route();
    }
  } catch {
    if (!state.digest) message("The news could not be loaded", "Check your connection, then try again.", "Try again", load);
    wait = 30_000;
  }
  timer = setTimeout(load, wait);
}

document.querySelectorAll("[data-view]").forEach((button) => button.addEventListener("click", () => {
  if (button.dataset.view === "mine" && !state.profile) {
    location.hash = SETUP;
    return;
  }
  show(button.dataset.view);
}));
$("change").addEventListener("click", () => { location.hash = SETUP; });
$("more").addEventListener("click", () => {
  const before = state.shown;
  state.shown += PAGE;
  render();
  $("stories").children[before]?.querySelector("a")?.focus();
});
wireSetup({
  onSave(profile) {
    state.profile = normalise(profile);
    saved.set("profile", state.profile);
    show("mine");
    leaveScreen();
  },
  onCancel: leaveScreen,
  onForget(taste) {
    state.taste = taste;
    state.tasteAtLoad = { ...structuredClone(taste), openedBefore: state.tasteAtLoad.openedBefore };
    saved.set("taste", taste);
    if (state.digest) render();
  },
});
$("evolution-back").addEventListener("click", leaveScreen);
addEventListener("hashchange", route);
document.addEventListener("visibilitychange", () => { if (document.visibilityState === "hidden") leave(); });
addEventListener("pagehide", () => { leave(); saved.set("visit", { last: Date.now() / 1000, before: state.lastVisit }); });
load();
