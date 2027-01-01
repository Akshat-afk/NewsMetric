/** One story in full: where it happened, why it ranks where it does, who reported it and how it developed. */
import { fetchStory, sendVote } from "./api.js";
import { historyLine } from "./changes.js";
import { keepButton, scoreBar } from "./cards.js";
import { $, el } from "./dom.js";
import { Globe } from "./globe.js";
import { heat } from "./heat.js";
import { icon } from "./icons.js";
import { share, tick } from "./native.js";
import { isKept, keepDetails, opened, state, voter } from "./reader.js";
import { saved } from "./saved.js";
import { learnPress } from "./taste.js";
import { toast } from "./toast.js";
import { ago, because, covered, size, webLink, summary } from "./words.js";

const COUNTS_LESS = { sport: "Sport", culture: "Culture", crime: "Crime" };
let globe;

const link = (text, url, className = "") => el("a", { href: webLink(url), target: "_blank", rel: "noopener noreferrer", className }, text);

/** Two buttons of which at most one is on. `send` gets the new direction and the old one, 0 for off. */
function twoWay(question, labels, chosen, send) {
  const output = el("output");
  let current = chosen;
  let busy = false;
  const buttons = [1, -1].map((direction, i) => el("button", {
    type: "button", className: "button", "aria-pressed": String(current === direction),
    onclick: async () => {
      if (busy) return;
      busy = true;
      tick();
      const next = current === direction ? 0 : direction;
      const draw = (value) => buttons.forEach((b, j) => b.setAttribute("aria-pressed", String(value === [1, -1][j])));
      draw(next); // at once; taken back if it fails
      try { output.textContent = await send(next, current); current = next; } catch (error) { draw(current); output.textContent = error.message; }
      busy = false;
    },
  }, labels[i]));
  return el("section", { className: "vote" }, el("h3", {}, question), el("div", {}, ...buttons), output);
}

const votePanel = (story) => twoWay("Is this in the right place for the world?", ["Should rank higher", "Should rank lower"],
  state.votes[story.id] ?? 0, async (next) => {
    await sendVote(story.id, voter(), next);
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
    return next ? "Saved on this device. Your page changes the next time you open it." : "Taken back";
  });

function parts(list, score) {
  return el("ul", { className: "parts" }, ...[...list].sort((a, b) => b.points - a.points).map((p) => el("li", {},
    el("b", {}, p.name),
    el("span", { className: "meter", role: "img", "aria-label": `${p.level.toFixed(1)} out of 3`, style: { "--level": p.level, "--heat": heat(score) } }, el("i", {})),
    el("small", {}, p.reason))));
}

const reports = (list) => el("ul", { className: "reports" }, ...list.map((s) => el("li", {},
  link(s.title, s.url), el("p", {}, el("b", {}, s.outlet), s.published ? ` ${ago(s.published)}` : "", s.language ? `, translated from ${s.language}` : ""))));

function longer(story, more, mine) {
  const score = Math.round(mine ? story.field : story.score);
  const topic = state.digest?.topics[story.topic];
  return [
    el("section", {},
      el("h3", {}, mine ? `Why it scores ${score} in ${topic}` : `Why it scores ${score}`),
      parts(mine ? more.field.parts : more.parts, mine ? story.field * 0.9 : story.score),
      mine ? el("p", { className: "hint" }, `Its importance to the whole world is ${Math.round(story.score)} out of 100.`)
        : COUNTS_LESS[story.topic] ? el("p", { className: "hint" }, `${COUNTS_LESS[story.topic]} stories count for less in the world ranking.`) : null),
    more.sources.length > 1 ? el("section", {}, el("h3", {}, "Read it elsewhere"), reports(more.sources.slice(1))) : null,
    more.developments.length > 1 ? el("section", {}, el("h3", {}, "How it developed"),
      el("ol", { className: "timeline" }, ...[...more.developments].reverse().map((d) => el("li", {}, el("time", {}, ago(d.at)),
        historyLine(d) ?? (d.url ? link(d.text, d.url) : d.text))))) : null,
    more.related.length ? el("section", {}, el("h3", {}, "Part of the same story"), reports(more.related)) : null,
    state.offline ? null : mine ? tastePanel(story) : votePanel(story),
  ].filter(Boolean);
}

async function fill(story, mine, box) {
  box.replaceChildren(el("div", { className: "loading", role: "status" }, el("span", { className: "hidden" }, "Loading the details"), el("i", {}), el("i", {}), el("i", {})));
  const old = state.kept.find((one) => one.story.id === story.id)?.more;
  try {
    const more = await fetchStory(story.id);
    if (isKept(story.id)) keepDetails(story.id, more);
    box.replaceChildren(...longer(story, more, mine));
  } catch (error) {
    if (old) { box.replaceChildren(...longer(story, old, mine)); return; }
    box.replaceChildren(el("section", { className: "failed" },
      el("p", {}, error.gone ? "This story has left the ranking. You can still read it at the outlet." : "The details could not be loaded. Check your connection."),
      error.gone ? "" : el("button", { type: "button", className: "button", onclick: () => fill(story, mine, box) }, "Try again")));
  }
}

/** Shows the story. `mine`: judged within its topic, for this reader, instead of for the world. */
export function showStory(story, mine) {
  const sheet = $("story");
  const score = mine ? story.field : story.score;
  const more = el("div", { className: "more" });
  const colour = heat(mine ? story.field * 0.9 : story.score);
  const outlet = story.outlet ?? new URL(webLink(story.url), location.href).hostname.replace(/^www\./, "");
  const place = story.countries[0];
  sheet.style.setProperty("--heat", colour);
  $("story-body").replaceChildren(...[
    el("div", { className: "scale" }, el("b", { className: "score", "aria-label": `Scores ${Math.round(score)} out of 100` }, String(Math.round(score))), scoreBar(score, mine ? story.field_bar : story.bar)),
    el("h2", { id: "story-title", tabIndex: -1, style: { "--size": size(story, mine).toFixed(3) } }, story.title),
    el("p", { className: "facts" }, place ? el("a", { href: `#explore/${encodeURIComponent(place)}` }, place) : null,
      el("span", {}, covered(story)), el("span", {}, `Updated ${ago(story.updated)}`)),
    story.summary ? el("p", { className: "summary" }, summary(story)) : null,
    story.language ? el("p", { className: "hint" }, `Translated from ${story.language} by this app. The original may say it better.`) : null,
    mine && because(story) ? el("p", { className: "because" }, because(story)) : null,
    el("div", { className: "story-actions" },
      el("a", { className: "button primary", href: webLink(story.url), target: "_blank", rel: "noopener noreferrer" }, icon("out"), el("span", {}, `Read at ${outlet}`)),
      keepButton(story, { text: true, after: () => isKept(story.id) && fetchStory(story.id).then((m) => keepDetails(story.id, m)).catch(() => {}) }),
      el("button", { type: "button", className: "button", onclick: async () => { tick(); if (await share(story.title, story.url) === "copied") toast("Link copied"); } }, icon("share"), el("span", {}, "Share"))),
    more].filter(Boolean));
  if (!sheet.open) sheet.showModal();
  sheet.scrollTop = 0;
  $("story-title").focus({ preventScroll: true });
  opened(story);
  fill(story, mine, more);
  if (getComputedStyle($("sheet-hero")).display !== "none") {
    globe ??= new Globe($("sheet-globe"), { tilt: -38, fit: (w, h) => ({ x: w / 2, y: h * 0.17 + w * 0.6, r: w * 0.6 }) });
    globe.show([story]);
    globe.focus(place, story.id, story.score);
    globe.resize();
  }
}

/** On a phone the sheet can be pulled down to close it. */
export function wireSheet(close) {
  const sheet = $("story");
  const hero = $("sheet-hero");
  let from = null;
  hero.addEventListener("pointerdown", (event) => { from = event.clientY; hero.setPointerCapture(event.pointerId); sheet.classList.add("pulled"); });
  hero.addEventListener("pointermove", (event) => { if (from !== null) sheet.style.translate = `0 ${Math.max(0, event.clientY - from)}px`; });
  const end = (event) => {
    if (from === null) return;
    const far = event.clientY - from;
    from = null;
    sheet.classList.remove("pulled");
    sheet.style.translate = "";
    if (event.type === "pointerup" && far > 90) close();
  };
  hero.addEventListener("pointerup", end);
  hero.addEventListener("pointercancel", end);
}
