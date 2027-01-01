import assert from "node:assert/strict";
import test from "node:test";
import { affinity, comparisons, empty, forget, learned, learnOpen, learnPress, learnSkip, normaliseTaste, tasteFor, topicTaste } from "../newsmetric/static/taste.js";

const NOW = 1e9;
const DAY = 86400;
const story = (id, topic = "sport", interests = ["cricket"]) => ({ id, topic, interests, countries: ["India"] });

test("one open proves little, many prove more, and opening twice counts once", () => {
  const taste = empty();
  learnOpen(taste, story("a"), NOW);
  learnOpen(taste, story("a"), NOW);
  const one = affinity(taste, "topic:sport", NOW);
  assert.ok(one > 0 && one < 0.25);
  for (let i = 0; i < 10; i += 1) learnOpen(taste, story(`b${i}`), NOW);
  assert.ok(affinity(taste, "topic:sport", NOW) > 2 * one);
});

test("taste fades", () => {
  const taste = empty();
  learnPress(taste, story("a"), 1, NOW);
  assert.ok(affinity(taste, "topic:sport", NOW + 90 * DAY) < affinity(taste, "topic:sport", NOW) / 3);
});

test("taste is bounded however much is pressed", () => {
  const taste = empty();
  for (let i = 0; i < 1000; i += 1) learnPress(taste, story("a"), 1, NOW);
  assert.ok(tasteFor(taste, story("a"), NOW) <= 15);
  assert.ok(topicTaste(taste, "sport", NOW) <= 1.5);
  for (let i = 0; i < 5000; i += 1) learnPress(taste, story("a"), -1, NOW);
  assert.ok(topicTaste(taste, "sport", NOW) >= 0.5);
});

test("a press can be taken back and a lesson forgotten", () => {
  const taste = empty();
  learnPress(taste, story("a"), 1, NOW);
  assert.ok(learned(taste, NOW).length);
  learnPress(taste, story("a"), 1, NOW, true);
  assert.deepEqual(learned(taste, NOW), []);
  learnPress(taste, story("a"), 1, NOW);
  forget(taste, "topic:sport");
  assert.equal(affinity(taste, "topic:sport", NOW), 0);
});

test("skipping counts against, but much less than opening counts for", () => {
  const taste = empty();
  learnSkip(taste, story("a"), NOW);
  const skip = affinity(taste, "topic:sport", NOW);
  assert.ok(skip < 0 && skip > -0.1);
});

test("only skipped stories of the same topic, higher up, are compared, and no more than five", () => {
  const shown = [story("s1"), story("t1", "technology", []), story("s2"), story("s3"), story("s4")];
  assert.deepEqual(comparisons(shown, new Set(["s3"])), [["s3", "s1"], ["s3", "s2"]]);
  assert.deepEqual(comparisons(shown, new Set(["s1"])), []);
  const long = Array.from({ length: 20 }, (_, i) => story(`x${i}`));
  assert.equal(comparisons(long, new Set(long.filter((_, i) => i % 3 === 2).map((s) => s.id))).length, 5);
});

test("damaged storage is repaired", () => {
  assert.deepEqual(normaliseTaste(null), empty());
  assert.deepEqual(normaliseTaste({ counts: { a: "x", b: [1, 2], c: [1, -2, 3] }, opened: { z: "no" } }), { counts: { c: [1, 0, 3] }, opened: {}, shown: {} });
});
