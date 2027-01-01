import assert from "node:assert/strict";
import { test } from "node:test";
import { historyLine, visitStart, whatChanged } from "../newsmetric/static/changes.js";

const story = { title: "Avalanche buries village", first: 100, changes: [
  { at: 110, kind: "deaths", value: 42 }, { at: 120, kind: "outlets", value: 4 }, { at: 200, kind: "deaths", value: 50 },
  { at: 300, kind: "deaths", value: 65 }, { at: 310, kind: "event", text: "Child found alive" }, { at: 320, kind: "outlets", value: 12 }] };

test("a returning reader sees only what changed, from what they last saw", () => {
  assert.deepEqual(whatChanged(story, 150), ["Deaths reported rose from 42 to 65", "New development: Child found alive", "Now covered by 12 outlets, up from 4"]);
  assert.deepEqual(whatChanged(story, 250)[0], "Deaths reported rose from 50 to 65");
  assert.deepEqual(whatChanged(story, 400), []);
});

test("nothing is claimed on a first visit or for a story that is new itself", () => {
  assert.deepEqual(whatChanged(story, 0), []);
  assert.deepEqual(whatChanged(story, 50), []);
  assert.deepEqual(whatChanged({ title: "x", first: 1 }, 50), []);
});

test("deaths that were not reported before are not called a rise", () => {
  assert.deepEqual(whatChanged({ title: "x", first: 1, changes: [{ at: 90, kind: "deaths", value: 1 }] }, 50), ["1 death now reported"]);
});

test("reloading the page does not wipe what is new", () => {
  assert.equal(visitStart({ last: 10_000, before: 500 }, 10_060), 500);
  assert.equal(visitStart({ last: 10_000, before: 500 }, 20_000), 10_000);
  assert.equal(visitStart(null, 20_000), 0);
});

test("history reads well", () => {
  assert.equal(historyLine({ kind: "deaths", value: 7000 }), "7,000 deaths reported");
  assert.equal(historyLine({ kind: "outlets", value: 1 }), "Covered by 1 outlet");
});
