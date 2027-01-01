import assert from "node:assert/strict";
import test from "node:test";
import { find } from "../newsmetric/static/explore.js";
import { heat } from "../newsmetric/static/heat.js";

const story = (id, score, title, topic = "world", countries = []) => ({ id, score, title, topic, countries, summary: "" });
const stories = [
  story("low", 20, "Talks on trade in Bogotá", "business", ["Colombia"]),
  story("high", 60, "Floods in Iran, then trade stops", "world", ["Iran"]),
  story("other", 40, "Stranded ship", "world", ["Iran"]),
];
const ids = (query) => find(stories, query).map((s) => s.id);

test("search finds every word at the start of a word, without accents, most important first", () => {
  assert.deepEqual(ids({ text: "trade" }), ["high", "low"]);
  assert.deepEqual(ids({ text: "trade bogota" }), ["low"]);
  assert.deepEqual(ids({ text: "rand" }), []); // not inside "Stranded"
  assert.deepEqual(ids({ text: "colombia" }), ["low"]);
  assert.deepEqual(ids({ text: "(.*" }), ["high", "other", "low"]); // signs only: nothing to search for
});

test("topic and place narrow the search", () => {
  assert.deepEqual(ids({ place: "Iran" }), ["high", "other"]);
  assert.deepEqual(ids({ text: "trade", topic: "business" }), ["low"]);
});

test("heat stays within its scale", () => {
  assert.equal(heat(-5, true), heat(30, true));
  assert.equal(heat(100, true), heat(76, true));
  assert.match(heat(52.3, false), /^#[0-9a-f]{6}$/);
});
