/** "For you": turns a reader's answers into a page. No page code here, so it can be tested alone.
 *
 * Answers reserve places. The page is shared out the way some parliaments share out seats (Sainte-Laguë):
 * each place goes to the group with the largest claim per place it already has. A reader who wants more sport
 * therefore gets sport in proportion, whatever else happened that day, and some places always go to the biggest
 * stories in the world.
 */
import { habits, promise, tasteFor, topicTaste } from "./taste.js";

export const TOPIC_LEVELS = [["Hide", 0], ["Some", 1], ["More", 2]];
const CLAIM = { 1: 1, 2: 8 };
const HOME_CLAIM = 4;
const FOLLOW_CLAIM = 3;
const WORDS_CLAIM = 6;
const INTEREST_CLAIM = 5; // inside the topic it belongs to, whose own places it uses up
const HABIT_CLAIM = 3;    // the same, for an interest the reader never chose but keeps opening
const TRY_PLACE = 6;      // the seventh place of every ten tries out something the reader has not asked for

// What the reader sees, and the sectors in engine/rules.json it stands for.
export const TOUCHES = {
  money: ["Money and prices", ["the economy", "energy"]],
  health: ["Health", ["health"]],
  travel: ["Travel", ["transport"]],
  climate: ["Climate and food", ["climate", "food and water"]],
  rights: ["Laws and rights", ["law and rights"]],
  migration: ["Migration", ["migration"]],
  safety: ["Safety and defence", ["security"]],
};

// Share of the page that always goes to the top world stories.
export const MIXES = {
  world: ["Mostly what matters to the world", 0.6],
  even: ["A mix of both", 0.3],
  mine: ["Mostly what matters to me", 0.1],
};
export const LENGTHS = [5, 10, 20];
export const MAX_WORDS = 20;

// Points a match adds to a story's field score (0 to 100) when stories compete for the same place.
const POINTS = { interest: 35, word: 35, home: 15, follow: 10, touch: 6, opened: -30 };
const MAX_TOUCH = 12;
// Severity above this means deaths, armed conflict or an emergency, not just disruption (engine/src/score.rs).
const UPSETTING = 1.2;
const MAJOR = 60;

export const defaults = () => ({
  topics: { sport: 0, culture: 0 }, interests: [], words: [], home: "", follow: [], touches: [],
  mix: "even", upsetting: "all", length: 10, learn: true, share: true,
});

/** Saved answers may be old or damaged: keep what makes sense and use the default for the rest. */
export function normalise(saved) {
  const base = defaults();
  if (!saved || typeof saved !== "object") return base;
  const strings = (value) => (Array.isArray(value) ? [...new Set(value.filter((v) => typeof v === "string" && v.trim()).map((v) => v.trim()))] : []);
  const topics = { ...base.topics };
  for (const [key, level] of Object.entries(saved.topics ?? {})) if ([0, 1, 2].includes(level)) topics[key] = level;
  const home = typeof saved.home === "string" ? saved.home : "";
  return {
    topics,
    interests: strings(saved.interests),
    words: strings(saved.words).map((w) => w.slice(0, 40)).slice(0, MAX_WORDS),
    home,
    follow: strings(saved.follow).filter((name) => name !== home),
    touches: strings(saved.touches).filter((key) => Object.hasOwn(TOUCHES, key)),
    mix: typeof saved.mix === "string" && Object.hasOwn(MIXES, saved.mix) ? saved.mix : base.mix,
    upsetting: saved.upsetting === "major" ? "major" : "all",
    length: LENGTHS.includes(saved.length) ? saved.length : base.length,
    learn: saved.learn !== false,
    share: saved.share !== false,
  };
}

const levelOf = (profile, topic) => profile.topics[topic] ?? 1;

const mentions = (story, words) => words.filter(([, pattern]) => pattern.test(story.title) || pattern.test(story.summary)).map(([word]) => word);

function wanted(story, profile, words) {
  // A typed name is the clearest wish there is: it gets through even when its topic is hidden.
  if (levelOf(profile, story.topic) === 0 && !mentions(story, words).length) return false;
  if (profile.upsetting === "all" || story.score >= MAJOR) return true;
  if (profile.home && story.countries.includes(profile.home)) return true; // an emergency at home is worth knowing
  return story.severity <= UPSETTING;
}

const escape = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const finder = (word) => new RegExp(`(?<![\\p{L}\\p{N}])${escape(word)}(?![\\p{L}\\p{N}])`, "iu");

/** How well one story fits this reader, and the answers that made it so. */
function match(story, profile, words, digest, taste, now) {
  const because = [];
  let fit = story.field;
  const interests = story.interests.filter((key) => profile.interests.includes(`${story.topic}/${key}`));
  if (interests.length) fit += POINTS.interest;
  because.push(...interests.map((key) => digest.interests[story.topic][key]));
  const mentioned = mentions(story, words);
  if (mentioned.length) fit += POINTS.word;
  because.push(...mentioned);
  const atHome = profile.home !== "" && story.countries.includes(profile.home);
  const followed = profile.follow.filter((name) => story.countries.includes(name));
  if (atHome) fit += POINTS.home; else if (followed.length) fit += POINTS.follow;
  because.push(...(atHome ? [profile.home] : []), ...followed);
  const touched = profile.touches.filter((key) => TOUCHES[key][1].some((sector) => story.touches.includes(sector)));
  fit += Math.min(MAX_TOUCH, POINTS.touch * touched.length);
  because.push(...touched.map((key) => TOUCHES[key][0]));
  let habit = false;
  if (profile.learn && taste) {
    fit += tasteFor(taste, story, now);
    const usual = habits(taste, story, now).filter((key) => !interests.includes(key));
    habit = usual.length > 0;
    because.push(...usual.map((key) => `${digest.interests[story.topic][key]}, which you seem to like`));
  }
  if (taste?.openedBefore?.has(story.id)) fit += POINTS.opened;
  return { ...story, fit, because, interested: interests.length > 0 || habit, mentioned: mentioned.length > 0, atHome, followed: followed.length > 0 };
}

/** The reader's stories in page order. Each says which group gave it its place, in `via`, and why, in `because`. */
export function personalise(digest, profile, taste = null, now = Date.now() / 1000) {
  const words = profile.words.map((word) => [word, finder(word)]);
  const stories = digest.stories.filter((story) => wanted(story, profile, words))
    .map((story) => match(story, profile, words, digest, taste, now));
  const worldShare = MIXES[profile.mix][1];
  const best = (list) => list.sort((a, b) => b.fit - a.fit);
  const group = (key, claim, has) => ({ key, claim, has, queue: best(stories.filter(has)) });
  const own = [
    ...Object.keys(digest.topics).filter((key) => levelOf(profile, key) > 0).flatMap((key) => [
      group(key, CLAIM[levelOf(profile, key)] * (profile.learn && taste ? topicTaste(taste, key, now) : 1), (s) => s.topic === key),
      group(`${key}/interests`, profile.interests.some((path) => path.startsWith(`${key}/`)) ? INTEREST_CLAIM : HABIT_CLAIM, (s) => s.topic === key && s.interested),
    ]),
    group("words", WORDS_CLAIM, (s) => s.mentioned),
    group("home", HOME_CLAIM, (s) => s.atHome),
    group("follow", FOLLOW_CLAIM, (s) => s.followed),
  ].filter(({ queue }) => queue.length);
  const total = own.reduce((sum, { claim }) => sum + claim, 0) || 1;
  const worldStories = [...stories].sort((a, b) => b.score - a.score);
  // Something untried from the topics the reader wants most. Most promising first, then best.
  const tries = profile.learn && taste
    ? stories.filter((s) => levelOf(profile, s.topic) === 2 && s.interests.length && !s.interested)
      .map((s) => [promise(taste, s, now), s]).sort(([m, a], [n, b]) => n - m || b.fit - a.fit).map(([, s]) => s)
    : [];
  const groups = [{ key: "world-top", claim: worldShare, has: () => false, queue: worldStories },
    ...own.map((one) => ({ ...one, claim: (one.claim / total) * (1 - worldShare) }))]
    .map((one) => ({ ...one, places: 0, next: 0 }));
  const placed = new Set();
  const page = [];
  while (page.length < stories.length) {
    const trial = page.length % 10 === TRY_PLACE ? tries.find((s) => !placed.has(s.id)) : null;
    let winner = null;
    let strongest = -1;
    for (const one of groups) {
      while (one.next < one.queue.length && placed.has(one.queue[one.next].id)) one.next += 1;
      if (one.next >= one.queue.length) continue;
      const front = one.queue[one.next];
      const quality = one.key === "world-top" ? front.score : front.fit;
      // A group with little worth reading today gives way a little, but keeps its claim.
      const strength = (one.claim / (2 * one.places + 1)) * Math.sqrt(Math.min(1, Math.max(0.05, quality / 70)));
      if (strength > strongest) { strongest = strength; winner = one; }
    }
    if (!trial && !winner) break; // every story has its place
    const story = trial ?? winner.queue[winner.next];
    placed.add(story.id);
    // A story uses up a place in every group it belongs to: cricket news from India counts as sport, cricket and India.
    for (const one of groups) if ((one === winner && !trial) || one.has(story)) one.places += 1;
    page.push({ ...story, via: trial ? "try" : winner.key });
  }
  for (const story of page) {
    if (levelOf(profile, story.topic) === 2) story.because.unshift(digest.topics[story.topic]);
    if (story.via === "try") story.note = "Something different to try";
    if (story.via === "world-top" && !story.because.length) story.note = "One of the biggest stories in the world today";
  }
  return page;
}

const list = new Intl.ListFormat("en", { type: "unit" });

/** One or two plain sentences that say what the reader asked for. */
export function describe(profile, digest) {
  const { topics, interests } = digest;
  const at = (level) => Object.keys(topics).filter((key) => levelOf(profile, key) === level).map((key) => topics[key]);
  const picked = profile.interests.map((path) => path.split("/")).filter(([topic]) => levelOf(profile, topic) > 0)
    .map(([topic, key]) => interests?.[topic]?.[key]).filter(Boolean);
  const more = [...at(2), ...picked, ...profile.words, ...[profile.home, ...profile.follow].filter(Boolean),
    ...profile.touches.map((key) => TOUCHES[key][0])];
  const hidden = at(0);
  return [
    more.length ? `More of: ${list.format(more)}.` : "An even spread of topics.",
    hidden.length ? `Hidden: ${list.format(hidden)}.` : "",
    profile.upsetting === "major" ? "Upsetting news only when it is major or in your country." : "",
  ].filter(Boolean).join(" ");
}
