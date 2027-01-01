/** Who is reading: their answers, what they saved, opened and voted on. Kept on this device. */
import { sendOpens } from "./api.js";
import { visitStart } from "./changes.js";
import { normalise } from "./personal.js";
import { saved } from "./saved.js";
import { comparisons, learnOpen, learnSkip, learnShown, normaliseTaste } from "./taste.js";

export const PAGE = 10;
const now = () => Date.now() / 1000;

export const state = {
  digest: null,
  offline: false,
  tab: saved.get("view", "world") === "mine" && saved.get("profile", null) ? "for-you" : "today",
  profile: saved.get("profile", null) ? normalise(saved.get("profile", null)) : null, // null until they have given some answers
  choices: saved.get("choices", { learn: true, share: true }), // used until there is a profile to hold them
  votes: saved.get("votes", {}),
  presses: saved.get("presses", {}),
  kept: saved.get("kept", []), // saved stories, newest first: {at, story, more}
  taste: normaliseTaste(saved.get("taste", null)),
  lastVisit: visitStart(saved.get("visit", { last: saved.get("lastVisit", 0) }), now()),
  ranked: [],
  seenNow: new Set(),
  openedNow: new Set(),
};
// The page keeps the order it had when it was opened: stories must not jump while someone is reading.
state.tasteAtLoad = { ...structuredClone(state.taste), openedBefore: new Set(Object.keys(state.taste.opened)) };
const reported = new Set();
const counted = new Set();

const learns = () => (state.profile ?? state.choices).learn !== false;
const shares = () => !navigator.globalPrivacyControl && (state.profile ?? state.choices).share !== false;
export const choice = (key) => (state.profile ?? state.choices)[key] !== false;
export function setChoice(key, value) {
  state.choices = { ...state.choices, [key]: value };
  saved.set("choices", state.choices);
  if (state.profile) setProfile({ ...state.profile, [key]: value });
}

export function setProfile(profile) {
  state.profile = normalise(profile);
  saved.set("profile", state.profile);
}
export function setTaste(taste) {
  state.taste = taste;
  state.tasteAtLoad = { ...structuredClone(taste), openedBefore: state.tasteAtLoad.openedBefore };
  saved.set("taste", taste);
}

export function voter() {
  let id = saved.get("voter", null);
  if (!id) {
    id = Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, "0")).join("");
    saved.set("voter", id);
  }
  return id;
}

export const isKept = (id) => state.kept.some((one) => one.story.id === id);
/** Saves a story, or removes it. Returns what is needed to undo a removal. */
export function toggleKept(story) {
  const before = state.kept;
  state.kept = isKept(story.id) ? before.filter((one) => one.story.id !== story.id) : [{ at: now(), story }, ...before];
  saved.set("kept", state.kept);
  return before;
}
export function restoreKept(before) {
  state.kept = before;
  saved.set("kept", before);
}
/** A saved story can be read after it has left the ranking, so its details are kept too. */
export function keepDetails(id, more) {
  const one = state.kept.find((entry) => entry.story.id === id);
  if (!one) return;
  one.more = more;
  saved.set("kept", state.kept);
}

/** A reader opened a story: to read it, or to see why it ranks where it does. */
export function opened(story) {
  state.openedNow.add(story.id);
  state.seenNow.add(story.id);
  if (!learns()) return;
  learnOpen(state.taste, story, now());
  saved.set("taste", state.taste);
}

/** When the page is left: learn from what was skipped, and share the comparison without any id. */
export function leave() {
  const shown = state.ranked.filter((s) => state.seenNow.has(s.id));
  if (state.tab === "for-you" && learns()) {
    for (const story of shown.filter((s) => !counted.has(s.id))) {
      counted.add(story.id);
      learnShown(state.taste, story, now());
    }
    saved.set("taste", state.taste);
  }
  const fresh = new Set([...state.openedNow].filter((id) => !reported.has(id)));
  if (!fresh.size) return;
  const pairs = comparisons(shown, state.openedNow).filter(([id]) => fresh.has(id));
  fresh.forEach((id) => reported.add(id));
  if (learns()) {
    const byId = new Map(shown.map((s) => [s.id, s]));
    for (const [, skipped] of pairs) learnSkip(state.taste, byId.get(skipped), now());
    saved.set("taste", state.taste);
  }
  if (pairs.length && shares()) sendOpens(pairs);
}
export const endVisit = () => saved.set("visit", { last: now(), before: state.lastVisit });
/** An app on a phone stays open for days: coming back after a while is a new visit. */
export const beginVisit = () => { state.lastVisit = visitStart(saved.get("visit", { last: 0 }), now()); };
