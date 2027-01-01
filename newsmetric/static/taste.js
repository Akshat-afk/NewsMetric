/** What a reader seems to like, learned in their own browser. It is never sent anywhere.
 *
 * For each topic, interest and country there are two running counts: for and against. Both fade, so old habits
 * stop counting, and both start from a few imaginary observations, so one click proves little.
 */
const HALF_LIFE = 30 * 86400;
const START = 3;
const KEEP_OPENED = 7 * 86400;
const WEIGHT = { open: 1, more: 4, less: 4, skip: 0.25 };
const MAX_POINTS = 15;
const SHARE = { interest: 1, topic: 0.4, country: 0.5 };

const HABIT = 0.45; // about three more opens than skips

export const empty = () => ({ counts: {}, opened: {}, shown: {} });

export function normaliseTaste(saved) {
  const taste = empty();
  for (const [key, value] of Object.entries(saved?.counts ?? {})) {
    if (Array.isArray(value) && value.length === 3 && value.every(Number.isFinite)) taste.counts[key] = value.map((v) => Math.max(0, v));
  }
  for (const [id, at] of Object.entries(saved?.opened ?? {})) if (Number.isFinite(at)) taste.opened[id] = at;
  for (const [key, value] of Object.entries(saved?.shown ?? {})) {
    if (Array.isArray(value) && value.length === 2 && value.every(Number.isFinite)) taste.shown[key] = value.map((v) => Math.max(0, v));
  }
  return taste;
}

const keysOf = (story) => [
  [`topic:${story.topic}`, SHARE.topic],
  ...story.interests.map((key) => [`interest:${story.topic}/${key}`, SHARE.interest]),
  ...story.countries.slice(0, 2).map((name) => [`country:${name}`, SHARE.country]),
];

function faded([up, down, at], now) {
  const left = 0.5 ** (Math.max(0, now - at) / HALF_LIFE);
  return [up * left, down * left];
}

/** -1 (avoids) to 1 (seeks out). 0 when nothing is known. */
export function affinity(taste, key, now) {
  const count = taste.counts[key];
  if (!count) return 0;
  const [up, down] = faded(count, now);
  return Math.tanh(0.7 * Math.log((up + START) / (down + START)));
}

function add(taste, story, side, weight, now) {
  for (const [key] of keysOf(story)) {
    const count = taste.counts[key] ? faded(taste.counts[key], now) : [0, 0];
    count[side] += weight;
    taste.counts[key] = [...count, now];
  }
}

export function learnOpen(taste, story, now) {
  if (taste.opened[story.id]) return;
  add(taste, story, 0, WEIGHT.open, now);
  taste.opened[story.id] = now;
  for (const [id, at] of Object.entries(taste.opened)) if (now - at > KEEP_OPENED) delete taste.opened[id];
}
export const learnSkip = (taste, story, now) => add(taste, story, 1, WEIGHT.skip, now);
/** direction 1: more like this, -1: less like this. `undo` takes the same press back. */
export function learnPress(taste, story, direction, now, undo = false) {
  add(taste, story, direction > 0 ? 0 : 1, (undo ? -1 : 1) * WEIGHT[direction > 0 ? "more" : "less"], now);
  for (const count of Object.values(taste.counts)) { count[0] = Math.max(0, count[0]); count[1] = Math.max(0, count[1]); }
}

/** Points, at most 15 either way, for one story. */
export function tasteFor(taste, story, now) {
  const sum = keysOf(story).reduce((total, [key, share]) => total + share * affinity(taste, key, now), 0);
  return Math.max(-1, Math.min(1, sum)) * MAX_POINTS;
}

/** A topic's claim on the page moves by at most half. Taste can turn a topic down, but only the reader can hide it. */
export const topicTaste = (taste, topic, now) => 1 + 0.5 * affinity(taste, `topic:${topic}`, now);

/** An interest the reader keeps coming back to without ever having chosen it. */
export const habits = (taste, story, now) =>
  story.interests.filter((key) => affinity(taste, `interest:${story.topic}/${key}`, now) >= HABIT);

/** How promising it is to try a story's interests on this reader: what was liked so far, plus a bonus for the unknown
 * that shrinks every time a story of that kind is on screen. Without trying, a taste for something the page never shows could not be found. */
export const promise = (taste, story, now) => Math.max(...story.interests.map((name) => {
  const key = `${story.topic}/${name}`;
  const [count, at] = taste.shown[key] ?? [0, now];
  const shown = count * 0.5 ** (Math.max(0, now - at) / HALF_LIFE);
  return 2.5 * affinity(taste, `interest:${key}`, now) + 1 / Math.sqrt(1 + shown);
}));
/** A story the reader had on screen, whether or not they opened it. */
export function learnShown(taste, story, now) {
  for (const key of story.interests) {
    const [count, at] = taste.shown[`${story.topic}/${key}`] ?? [0, now];
    taste.shown[`${story.topic}/${key}`] = [count * 0.5 ** (Math.max(0, now - at) / HALF_LIFE) + 1, now];
  }
}

/** What has been learned, strongest first, for the reader to check and delete. */
export function learned(taste, now) {
  return Object.keys(taste.counts).map((key) => ({ key, value: affinity(taste, key, now) }))
    .filter(({ value }) => Math.abs(value) >= 0.2)
    .sort((a, b) => Math.abs(b.value) - Math.abs(a.value));
}
export const forget = (taste, key) => { delete taste.counts[key]; };

/** For the shared ranking: each opened story against stories of its topic that were skipped higher up. */
export function comparisons(shown, opened, most = 5) {
  const pairs = [];
  shown.forEach((story, place) => {
    if (!opened.has(story.id)) return;
    const above = shown.slice(0, place).filter((s) => s.topic === story.topic && !opened.has(s.id));
    for (const skipped of above.slice(-2)) pairs.push([story.id, skipped.id]);
  });
  return pairs.slice(0, most);
}
