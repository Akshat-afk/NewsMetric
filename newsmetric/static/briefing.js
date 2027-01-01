/** The briefing: one story at a time over the turning planet, and then an end. */
import { keepButton, scoreBar } from "./cards.js";
import { $, el } from "./dom.js";
import { Globe } from "./globe.js";
import { heat } from "./heat.js";
import { tick } from "./native.js";
import { state } from "./reader.js";
import { saved } from "./saved.js";
import { because, reasons, size, summary } from "./words.js";

let globe;
let stories = [];
let at = 0;
let mine = false;
let done;

const slide = (story) => el("article", { style: { "--heat": heat(mine ? story.field * 0.9 : story.score), "--size": size(story, mine).toFixed(3) } },
  el("div", { className: "scale" }, el("b", { className: "score", "aria-label": `Scores ${Math.round(mine ? story.field : story.score)} out of 100` }, String(Math.round(mine ? story.field : story.score))),
    scoreBar(mine ? story.field : story.score, mine ? story.field_bar : story.bar)),
  el("h2", {}, story.title),
  story.summary ? el("p", { className: "summary" }, summary(story)) : null,
  el("p", { className: "why" }, mine ? because(story) || reasons(story) : reasons(story)),
  el("div", { className: "story-actions" }, el("a", { className: "button", href: `#story/${story.id}` }, "More about this"), keepButton(story, { text: true })));

const ending = () => el("article", { className: "finish" },
  el("h2", {}, mine ? "That’s your news for now." : "That’s the news that mattered."),
  el("p", { className: "summary" }, mine ? "You’re done. Tomorrow there is a new page." : "You’re done. Nothing else today scored higher than these."),
  el("ol", {}, ...stories.slice(0, 20).map((s, i) => el("li", {}, el("button", { type: "button", style: { "--heat": heat(mine ? s.field * 0.9 : s.score) }, onclick: () => go(i) }, s.title)))));

function go(to, direction = Math.sign(to - at)) {
  if (to < 0) return;
  if (to > stories.length) { done(); return; }
  at = to;
  const story = stories[at];
  const card = $("card");
  card.replaceChildren(story ? slide(story) : ending());
  card.scrollTop = 0;
  if (direction) card.firstChild.classList.add(direction > 0 ? "from-right" : "from-left");
  [...$("ticks").children].forEach((mark, i) => mark.classList.toggle("on", i <= at));
  $("previous").disabled = at === 0;
  $("next").textContent = story ? (at === stories.length - 1 ? "Finish" : "Next") : "Close";
  if (story) {
    state.seenNow.add(story.id);
    globe.focus(story.countries[0], story.id, story.score);
  } else {
    globe.focus(null);
    saved.set("briefed", state.digest.generated_at);
  }
}

export function showBriefing(list, forReader) {
  const box = $("briefing");
  if (box.open) return;
  [stories, mine] = [list, forReader];
  $("ticks").replaceChildren(...stories.map((s) => el("i", { style: { "--heat": heat(mine ? s.field * 0.9 : s.score) } })));
  box.showModal();
  globe ??= new Globe($("briefing-globe"), { tilt: -8, fit: (w, h) => (w / h > 1.2 ? { x: w * 0.28, y: h / 2, r: Math.min(h * 0.4, w * 0.26) } : { x: w / 2, y: h * 0.24, r: Math.min(w * 0.4, h * 0.165) }) });
  globe.resize();
  globe.show(stories);
  go(0, 0);
  $("next").focus({ preventScroll: true });
}

export function wireBriefing(close) {
  done = close;
  const box = $("briefing");
  const step = (by) => { tick(); go(at + by); };
  $("next").addEventListener("click", () => step(1));
  $("previous").addEventListener("click", () => step(-1));
  box.addEventListener("keydown", (event) => {
    if (event.key === "ArrowRight" && at < stories.length) step(1);
    if (event.key === "ArrowLeft") step(-1);
  });
  let from = null;
  box.addEventListener("touchstart", (event) => { from = event.touches.length === 1 ? [event.touches[0].clientX, event.touches[0].clientY] : null; }, { passive: true });
  box.addEventListener("touchend", (event) => {
    if (!from) return;
    const [x, y] = [event.changedTouches[0].clientX - from[0], event.changedTouches[0].clientY - from[1]];
    from = null;
    if (Math.abs(x) > 50 && Math.abs(x) > 1.6 * Math.abs(y) && !(x < 0 && at >= stories.length)) step(x < 0 ? 1 : -1);
  }, { passive: true });
}
