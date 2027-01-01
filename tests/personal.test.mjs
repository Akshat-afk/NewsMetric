import assert from "node:assert/strict";
import test from "node:test";
import { defaults, describe, normalise, personalise } from "../newsmetric/static/personal.js";
import { empty, learnOpen, learnPress, learnShown } from "../newsmetric/static/taste.js";

const NOW = 1e9;
const story = (id, topic, score, field, more = {}) => ({
  id, topic, score, field, title: id, summary: "", interests: [], countries: [], touches: [], severity: 0, ...more,
});
const many = (n, topic, score, field) => Array.from({ length: n }, (_, i) => story(`${topic}${i}`, topic, score - i, field - i));
const digest = {
  topics: { world: "World", politics: "Politics", business: "Business", technology: "Technology", science: "Science", sport: "Sport", culture: "Culture" },
  interests: { sport: { cricket: "Cricket", chess: "Chess" } },
  stories: [
    ...many(20, "world", 80, 80), ...many(12, "politics", 60, 60), ...many(12, "business", 50, 75), ...many(12, "technology", 30, 72),
    ...many(12, "science", 35, 72), ...many(20, "sport", 14, 78), ...many(12, "culture", 12, 70),
    story("batting", "sport", 5, 40, { interests: ["cricket"], countries: ["India"] }),
    story("Chelsea sign a striker", "sport", 4, 38),
    story("Chelsea's rivals, chelseafc", "sport", 3, 30),
    story("clash", "world", 50, 50, { countries: ["Kenya"], severity: 2 }),
  ],
};
const page = (answers, taste = null) => personalise(digest, normalise(answers), taste, NOW);
const top = (answers, taste) => page(answers, taste).slice(0, 10);
const count = (stories, topic) => stories.filter((s) => s.topic === topic).length;

test("asking for more sport gives at least three sport stories in ten, whatever the mix", () => {
  for (const mix of ["world", "even", "mine"]) assert.ok(count(top({ topics: { sport: 2 }, mix }), "sport") >= 3, mix);
  assert.ok(count(top({ topics: { sport: 2 }, mix: "mine" }), "sport") > count(top({ topics: { sport: 2 }, mix: "world" }), "sport"));
});

test("a topic on Some appears but does not take over, and a hidden one never appears", () => {
  const some = count(page({ topics: { sport: 1 } }).slice(0, 20), "sport");
  assert.ok(some >= 1 && some <= 5, String(some));
  assert.equal(count(page({}), "sport"), 0);
});

test("the biggest world stories always have a place", () => {
  for (const mix of ["world", "even", "mine"]) assert.ok(top({ topics: { sport: 2 }, mix }).some((s) => s.id === "world0"), mix);
});

test("every story appears once", () => {
  const ids = page({ topics: { sport: 2, culture: 1 }, words: ["Chelsea"], home: "India" }).map((s) => s.id);
  assert.equal(new Set(ids).size, ids.length);
  assert.equal(ids.length, digest.stories.length);
});

test("a chosen interest and a typed word reach the top ten and say why", () => {
  const interest = top({ topics: { sport: 2 }, interests: ["sport/cricket"] }).find((s) => s.id === "batting");
  assert.deepEqual(interest.because, ["Sport", "Cricket"]);
  const word = top({ topics: { sport: 1 }, words: ["chelsea"] }).find((s) => s.id === "Chelsea sign a striker");
  assert.deepEqual(word.because, ["chelsea"]);
});

test("a typed word matches whole words in any alphabet and is never read as a pattern", () => {
  const own = { ...digest, stories: [story("Überlingen wählt", "world", 50, 50), story("C++ (again)", "world", 40, 40), story("Iranian film", "world", 30, 30)] };
  const hits = (word) => personalise(own, normalise({ words: [word] }), null, NOW).filter((s) => s.mentioned).map((s) => s.id);
  assert.deepEqual(hits("überlingen"), ["Überlingen wählt"]);
  assert.deepEqual(hits("C++"), ["C++ (again)"]);
  assert.deepEqual(hits("Iran"), []);
  assert.deepEqual(hits(".*"), []);
});

test("news from home reaches the page", () => {
  assert.ok(top({ topics: { sport: 1 }, home: "India" }).some((s) => s.id === "batting"));
});

test("upsetting news can be limited to major stories and the home country", () => {
  const ids = (answers) => page(answers).map((s) => s.id);
  assert.ok(!ids({ upsetting: "major" }).includes("clash"));
  assert.ok(ids({ upsetting: "major", home: "Kenya" }).includes("clash"));
});

test("learned taste shifts the page, but cannot hide a topic, and counts for nothing when learning is off", () => {
  const taste = empty();
  for (let i = 0; i < 40; i += 1) learnPress(taste, digest.stories.find((s) => s.topic === "technology"), -1, NOW);
  const answers = { topics: { technology: 2 } };
  const turned = count(top(answers, taste), "technology");
  assert.ok(turned >= 1 && turned <= count(top(answers), "technology"));
  assert.deepEqual(top({ ...answers, learn: false }, taste).map((s) => s.id), top(answers).map((s) => s.id));
});

test("damaged answers fall back to the defaults", () => {
  for (const bad of [null, "x", 5, {}, { topics: { sport: 9 }, mix: "constructor", length: -1, follow: "India", touches: ["nope"], words: [3, " "] }]) {
    assert.deepEqual(normalise(bad), defaults());
  }
});

test("the summary names what is wanted and hidden", () => {
  assert.equal(describe(normalise({ topics: { sport: 2, culture: 0 }, interests: ["sport/cricket"], words: ["Chelsea"], home: "India" }), digest),
    "More of: Sport, Cricket, Chelsea, India. Hidden: Culture.");
});

test("one untried interest gets a place, rotates, and can be switched off", () => {
  const own = { ...digest, stories: [...digest.stories, story("gambit", "sport", 3, 20, { interests: ["chess"] })] };
  const answers = { topics: { sport: 2 } };
  const tried = (taste, more = {}) => personalise(own, normalise({ ...answers, ...more }), taste, NOW).slice(0, 10).filter((s) => s.via === "try");
  const taste = empty();
  const [first] = tried(taste);
  assert.equal(tried(taste).length, 1);
  learnShown(taste, first, NOW);
  assert.notEqual(tried(taste)[0].id, first.id);
  assert.deepEqual(tried(taste, { learn: false }), []);
});

test("an interest that is opened again and again earns its own place", () => {
  const taste = empty();
  const batting = digest.stories.find((s) => s.id === "batting");
  for (let i = 0; i < 6; i += 1) learnOpen(taste, { ...batting, id: `earlier${i}` }, NOW);
  const found = top({ topics: { sport: 2 } }, taste).find((s) => s.id === "batting");
  assert.ok(found.because.includes("Cricket, which you seem to like"));
});

test("a typed name is found even when its topic is hidden", () => {
  const ranked = page({ words: ["Chelsea"] });
  assert.deepEqual(ranked.filter((s) => s.topic === "sport").map((s) => s.id), ["Chelsea sign a striker", "Chelsea's rivals, chelseafc"]);
  assert.ok(ranked.slice(0, 10).some((s) => s.id === "Chelsea sign a striker"));
});

test("a digest that lists a story twice still gives a page", () => {
  const ids = personalise({ ...digest, stories: [...digest.stories, digest.stories[0]] }, normalise({}), null, NOW).map((s) => s.id);
  assert.equal(new Set(ids).size, ids.length);
});
