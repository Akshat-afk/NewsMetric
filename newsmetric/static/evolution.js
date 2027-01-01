/** The public record of every attempt to improve the ranking. */
import { $, el } from "./dom.js";

const percent = (value) => `${(100 * value).toFixed(1)}%`;
const day = (seconds) => new Intl.DateTimeFormat(undefined, { day: "numeric", month: "long", year: "numeric", hour: "numeric", minute: "2-digit" })
  .format(new Date(seconds * 1000));
const PARTS = {
  severity: "Severity", scope: "Reach", coverage: "Coverage", novelty: "Rarity", persistence: "Lasting effect", cascading: "Knock-on effects",
  pickup: "Newsroom interest", reach: "Reach", stakes: "What is at stake", substance: "Something happened", rarity: "Rarity",
};

function changes(now, before, topics) {
  const moved = [];
  for (const [group, weights] of Object.entries(now)) {
    for (const [part, weight] of Object.entries(weights)) {
      const old = before?.[group]?.[part];
      if (old !== undefined && Math.abs(weight - old) >= 0.005) {
        moved.push(`${group === "world" ? "World ranking" : topics[group]}: ${PARTS[part]} ${weight > old ? "up" : "down"} from ${percent(old)} to ${percent(weight)}`);
      }
    }
  }
  return moved;
}

function attempt(record, parent, live, topics) {
  const e = record.evidence;
  const moved = changes(record.weights, parent, topics);
  return el("li", { className: "attempt" },
    el("h2", {}, `Version ${record.version} ${record.accepted ? "went live" : "was rejected"}${live ? " and is in use now" : ""}`),
    el("p", { className: "note" }, day(record.tried_at)),
    el("p", {}, `Shown one story that a hidden newsroom ran and one that it did not, it ranked the right one higher ${percent(e.newsroom_after)} of the time. The version before it managed ${percent(e.newsroom_before)}. Guessing gives 50%. `
      + `Tested on ${e.test_events} events it had not learned from.`
      + (e.lasting ? ` At telling stories that last from stories that fade, it went from ${percent(e.lasting.before)} to ${percent(e.lasting.after)}.` : "")),
    el("ul", { className: "gates" }, ...Object.entries(record.gates).map(([name, passed]) =>
      el("li", { "data-passed": passed }, el("b", {}, passed ? "Passed:" : "Failed:"), ` ${name}`))),
    el("details", {}, el("summary", {}, "What changed"),
      el("p", {}, "It relearned which kinds of story newsrooms pick up."),
      moved.length ? el("ul", {}, ...moved.map((line) => el("li", {}, line))) : el("p", {}, "No weights moved.")));
}

const date = (seconds) => new Intl.DateTimeFormat(undefined, { day: "numeric", month: "long" }).format(new Date(seconds * 1000));

function drawTrack(track) {
  const rule = "A story lasted if two or more outlets still published on it 3 to 7 days later.";
  $("track-now").textContent = track.judged
    ? `${rule} Over ${track.judged} ${track.judged === 1 ? "day" : "days"}, ${track.top} of our top 10 lasted on average. Simply picking the 10 with the most outlets gives ${track.most_outlets}. Any 10 stories give ${track.all}.`
    : `${rule} The first answer comes on ${date(track.next)}, if the app keeps running until then.`;
  $("track").replaceChildren(...track.days.slice(0, 14).map((d) => el("li", { className: "attempt" },
    el("h3", {}, `${date(Date.parse(d.day) / 1000)}: ${d.top} of 10 lasted`),
    el("p", { className: "note" }, `The 10 with the most outlets: ${d.most_outlets}. Any 10: ${d.all}.${d.missed ? ` The biggest lasting story we left out of the top 10: ${d.missed}` : ""}`),
    el("details", {}, el("summary", {}, "See the ten stories"),
      el("ul", { className: "gates" }, ...d.top_stories.map((s) => el("li", { "data-passed": s.lasted }, el("b", {}, s.lasted ? "Lasted:" : "Faded:"), ` ${s.title}`)))))));
}

/** Volunteers pick the events, so this is an exam the app did not write. */
function drawExam(exam) {
  const rule = "Volunteers list each day’s events on Wikipedia by hand. We count how many were in our top 20.";
  $("exam-now").textContent = exam.settled
    ? `${rule} Over ${exam.settled} ${exam.settled === 1 ? "day" : "days"}: ${exam.hits} of ${exam.events}. Anywhere in our ranking: ${exam.in_app}.`
    : `${rule} A day counts two days after it ends, when the list has settled. No day has counted yet.`;
  $("exam").replaceChildren(...exam.days.slice(0, 14).map((d) => el("li", { className: "attempt" },
    el("h3", {}, `${date(Date.parse(d.day) / 1000)}: ${d.hits} of ${d.total} in our top 20${d.final ? "" : " so far"}`),
    el("p", { className: "note" }, `Anywhere in our ranking: ${d.in_app}.`
      + Object.entries(d.rivals).map(([name, r]) => ` ${name}: ${r.hits} in ${r.of} headlines.`).join("")),
    el("details", {}, el("summary", {}, "See the events"),
      el("ul", { className: "gates" }, ...d.events.map((e) => el("li", { "data-passed": e.rank !== null },
        el("b", {}, e.rank !== null ? `Number ${e.rank}:` : e.in_app ? "Too low:" : "Not found:"), ` ${e.text}`))),
      el("p", { className: "note" }, "Text from ", el("a", { href: d.page, target: "_blank", rel: "noopener noreferrer" }, "Wikipedia’s current events"), ", under CC BY-SA 4.0. Matching is automatic and misses some.")))));
}

export async function drawEvolution(topics) {
  const box = $("attempts");
  box.replaceChildren(el("li", {}, "Loading"));
  try {
    const response = await fetch("/api/evolution");
    if (!response.ok) throw new Error(response.status);
    const history = await response.json();
    drawTrack(history.track);
    drawExam(history.exam);
    const weights = { 1: history.starting_weights, ...Object.fromEntries(history.attempts.map((a) => [a.version, a.weights])) };
    $("evolution-now").textContent = `Version ${history.active.version} is in use. It learns from ${history.examples.events.toLocaleString()} recent events and tries to improve once a day.`;
    box.replaceChildren(...history.attempts.map((a) => attempt(a, weights[a.parent], a.version === history.active.version, topics)),
      el("li", { className: "attempt" }, el("h2", {}, `Version 1 was written by hand${history.active.version === 1 ? " and is in use now" : ""}`),
        el("p", {}, "The starting point, before the ranking had learned anything.")));
  } catch {
    box.replaceChildren(el("li", {}, "The record could not be loaded. Go back and try again."));
  }
}
