/** Stories in a list: the big ranked ones, and the small rows of Explore and Saved. */
import { whatChanged } from "./changes.js";
import { el } from "./dom.js";
import { heat } from "./heat.js";
import { icon } from "./icons.js";
import { tick } from "./native.js";
import { isKept, restoreKept, state, toggleKept } from "./reader.js";
import { toast } from "./toast.js";
import { ago, because, count, covered, reasons, size, webLink, summary } from "./words.js";

const keptButtons = (id) => document.querySelectorAll(`.keep[data-id="${CSS.escape(id)}"]`);
function showKept(id) {
  const on = isKept(id);
  for (const button of keptButtons(id)) {
    button.setAttribute("aria-pressed", String(on));
    const text = button.querySelector("span");
    if (text) text.textContent = on ? "Saved" : "Save";
  }
}

/** The bookmark. Every copy of it on the page changes together. */
export function keepButton(story, { text = false, after } = {}) {
  const on = isKept(story.id);
  return el("button", {
    type: "button", className: text ? "button keep" : "round keep", "data-id": story.id, "aria-pressed": String(on), "aria-label": text ? null : `Save: ${story.title}`,
    onclick: () => {
      tick("MEDIUM");
      const before = toggleKept(story);
      showKept(story.id);
      after?.();
      if (isKept(story.id)) toast("Saved on this device");
      else toast("Removed from Saved", "Undo", () => { restoreKept(before); showKept(story.id); after?.(); });
    },
  }, icon("save"), text ? el("span", {}, on ? "Saved" : "Save") : null);
}

export const scoreBar = (score, parts) => el("span", { className: "bar", "aria-hidden": "true", style: { "--score": score } },
  ...parts.map(([name, points]) => el("i", { title: name, style: { "--points": points } })));

export function storyItem(story, mine) {
  const score = mine ? story.field : story.score;
  const changed = whatChanged(story, state.lastVisit);
  const isNew = state.lastVisit && story.first > state.lastVisit;
  const reason = mine ? because(story) : "";
  return el("li", { className: "story", "data-id": story.id, style: { "--size": size(story, mine).toFixed(3), "--heat": heat(mine ? story.field * 0.9 : story.score) } },
    el("div", { className: "scale" },
      el("b", { className: "score", "aria-label": `${mine ? "Scores" : "Importance"} ${Math.round(score)} out of 100` }, String(Math.round(score))),
      scoreBar(score, mine ? story.field_bar : story.bar),
      isNew ? el("span", { className: "new" }, "New") : null,
      keepButton(story)),
    el("h2", {}, el("a", { href: `#story/${story.id}` }, story.title)),
    story.summary ? el("p", { className: "summary" }, summary(story)) : null,
    changed.length ? el("div", { className: "changed" }, el("b", {}, "Since your last visit"), el("ul", {}, ...changed.map((line) => el("li", {}, line)))) : null,
    reason ? el("p", { className: "because" }, reason) : null,
    el("p", { className: "why" }, mine ? `${state.digest.topics[story.topic]}. ${covered(story)}. Updated ${ago(story.updated)}.` : reasons(story)));
}

export function row(story, { note, after } = {}) {
  const facts = [state.digest?.topics[story.topic], story.countries.slice(0, 2).join(" and "), count(story.outlet_count, "outlet")].filter(Boolean);
  return el("li", { className: "row", "data-id": story.id, style: { "--heat": heat(story.score) } },
    el("b", { className: "score", "aria-label": `Importance ${Math.round(story.score)} out of 100` }, String(Math.round(story.score))),
    el("div", {}, el("h2", {}, el("a", { href: `#story/${story.id}` }, story.title)), el("p", {}, note ?? `${facts.join(", ")}`)),
    keepButton(story, { after }));
}

/** A claim that few reported something grave, with the reports we did find as proof. */
export function claimItem(claim) {
  const link = (text, url) => el("a", { href: webLink(url), target: "_blank", rel: "noopener noreferrer" }, text);
  return el("li", { className: "claim" }, el("h2", {}, link(claim.title, claim.url)),
    el("p", {}, `${claim.reason}. We checked ${claim.sites.toLocaleString("en")} sites over ${claim.days} days and found ${count(claim.separate, "separate report")}${claim.carried > claim.separate ? `, carried by ${claim.carried} sites` : ""}:`),
    el("ul", {}, ...claim.reports.map((r) => el("li", {}, el("b", {}, r.outlet), " ", link(r.title, r.url), " ", el("time", {}, ago(r.published))))));
}
