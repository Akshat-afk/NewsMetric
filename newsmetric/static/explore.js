/** Everything in the digest, by topic, place or word. */
import { claimItem, row } from "./cards.js";
import { $, el } from "./dom.js";
import { heat } from "./heat.js";
import { tick } from "./native.js";
import { state } from "./reader.js";
import { count } from "./words.js";

const MANY = 30;
const MISSED = "under-reported";
const query = { text: "", topic: "", place: "" };
let shown = MANY;
let goTo;

const plain = (text) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** Every word must be there, at the start of a word in the headline, the summary or a country's name. */
export function find(stories, { text = "", topic = "", place = "" }) {
  const words = plain(text).split(/\s+/).filter(Boolean);
  return stories.filter((s) => {
    if ((topic && s.topic !== topic) || (place && !s.countries.includes(place))) return false;
    if (!words.length) return true;
    const where = ` ${plain([s.title, s.summary, ...s.countries].join(" ")).replace(/[^\p{L}\p{N}]+/gu, " ")}`;
    return words.every((word) => where.includes(` ${word.replace(/[^\p{L}\p{N}]+/gu, " ").trim()}`));
  }).sort((a, b) => b.score - a.score);
}

const chip = (label, on, action, style) => el("button", { type: "button", className: "chip", "aria-pressed": String(on), onclick: () => { tick(); action(); }, style }, label);

export function drawExplore(globe, place = query.place) {
  if (place !== query.place) { query.place = place; shown = MANY; }
  const { digest } = state;
  const again = () => drawExplore(globe);
  const set = (key, value) => { query[key] = value; shown = MANY; again(); };
  $("topics").replaceChildren(
    ...(query.place ? [el("button", { type: "button", className: "chip gone", "aria-label": `Remove ${query.place}`, onclick: () => goTo("") }, query.place, el("span", { "aria-hidden": "true" }, "×"))] : []),
    chip("All topics", !query.topic, () => set("topic", "")),
    ...Object.entries(digest.topics).filter(([key]) => digest.stories.some((s) => s.topic === key)).map(([key, label]) => chip(label, query.topic === key, () => set("topic", key))),
    ...(digest.under_reported_ready ? [chip("Under-reported", query.topic === MISSED, () => set("topic", MISSED))] : []));
  const missed = query.topic === MISSED;
  const found = missed ? digest.under_reported : find(digest.stories, query);
  const resting = !query.text && !query.topic && !query.place;
  const best = new Map();
  for (const s of digest.stories) for (const name of s.countries.slice(0, 1)) best.set(name, Math.max(best.get(name) ?? 0, s.score));
  $("places").hidden = !resting;
  $("place-chips").replaceChildren(...[...best].sort((a, b) => b[1] - a[1]).slice(0, 12).map(([name, score]) => chip(name, false, () => goTo(name), { "--heat": heat(score) })));
  $("found").textContent = missed ? "Grave news that we found in very few places, with every report we found. With so few sources, read it with extra care."
    : found.length ? `${count(found.length, "story", "stories")}${query.place ? ` about ${query.place}` : ""}, most important first` : "";
  $("stories").className = "stories rows-list";
  $("stories").replaceChildren(...found.slice(0, shown).map((s) => (missed ? claimItem(s) : row(s))));
  state.ranked = [];
  const left = found.length - shown;
  $("end").hidden = left <= 0;
  $("done").textContent = "";
  $("invite").hidden = true;
  $("more").textContent = `Show ${Math.min(MANY, left)} more`;
  $("more").onclick = () => { const first = shown; shown += MANY; again(); $("stories").children[first]?.querySelector("a")?.focus({ preventScroll: true }); };
  $("message").hidden = found.length > 0;
  if (!found.length) {
    const quiet = query.place && !query.text && !query.topic;
    $("message").replaceChildren(el("h2", {}, missed ? "Nothing found right now" : quiet ? `No news about ${query.place} today` : "No story fits"), el("p", {}, missed ? "Every grave story we know of was widely reported, or we could not check it well enough to say."
      : query.text ? `Nothing in today’s ${digest.stories.length} stories matches “${query.text}”${query.topic || query.place ? " with these filters" : ""}.` : quiet ? `None of the ${digest.stories.length} stories we have right now is about it. Turn the planet to try another place.` : "No stories here today."),
    el("button", { type: "button", className: "button", onclick: () => { query.text = ""; query.topic = ""; $("search").value = ""; if (query.place) goTo(""); else again(); } }, "Show all stories"));
  }
  const top = query.place ? found.find((s) => s.countries[0] === query.place) : null;
  globe.show(missed || !found.length ? digest.stories : found);
  globe.focus(query.place || null, null, top?.score ?? found[0]?.score);
  return found;
}

export function wireExplore(globe, go) {
  goTo = (place) => go(place ? `#explore/${encodeURIComponent(place)}` : "#explore");
  let wait;
  $("search").addEventListener("input", (event) => {
    clearTimeout(wait);
    wait = setTimeout(() => { query.text = event.target.value.trim(); shown = MANY; drawExplore(globe); }, 120);
  });
  $("search").addEventListener("keydown", (event) => { if (event.key === "Enter") event.target.blur(); }); // puts a phone's keyboard away
}
