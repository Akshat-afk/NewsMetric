const PAGE = 10;
const HOME_BONUS = 20; // points added in "For you" for stories about the chosen country
const $ = (id) => document.getElementById(id);

const saved = {
  get(key, fallback) {
    try { return JSON.parse(localStorage.getItem(`newsmetric.${key}`)) ?? fallback; } catch { return fallback; }
  },
  set(key, value) {
    try { localStorage.setItem(`newsmetric.${key}`, JSON.stringify(value)); } catch { /* private mode: works until reload */ }
  },
};

const state = {
  digest: null,
  view: saved.get("view", "world"),
  hidden: new Set(saved.get("hiddenTopics", ["sport", "culture"])),
  country: saved.get("country", ""),
  votes: saved.get("votes", {}),
  shown: PAGE,
  open: new Set(),
};

/** Build an element. Text always goes in as text, never as HTML: headlines come from outside. */
function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (key === "style") for (const [name, v] of Object.entries(value)) node.style.setProperty(name, v);
    else if (key.startsWith("on")) node.addEventListener(key.slice(2), value);
    else if (key in node) node[key] = value;
    else node.setAttribute(key, value);
  }
  node.append(...children.filter((child) => child !== null && child !== undefined));
  return node;
}

const webLink = (url) => (/^https?:\/\//i.test(url) ? url : "#");
const link = (text, url) => el("a", { href: webLink(url), target: "_blank", rel: "noopener noreferrer" }, text);

function ago(seconds) {
  const minutes = Math.max(0, Math.round((Date.now() / 1000 - seconds) / 60));
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.round(minutes / 60);
  return hours < 48 ? `${hours} hr ago` : `${Math.round(hours / 24)} days ago`;
}

function why(story) {
  const part = Object.fromEntries(story.parts.map((p) => [p.key, p]));
  const reasons = [];
  if (part.severity.level > 0) reasons.push(part.severity.reason);
  reasons.push(part.scope.reason);
  for (const key of ["novelty", "persistence"]) if (part[key].level >= 2) reasons.push(part[key].reason);
  reasons.push(`Covered by ${story.outlet_count} ${story.outlet_count === 1 ? "outlet" : "outlets"}`);
  return `${reasons.slice(0, 4).join(". ")}.`;
}

function rankedStories() {
  const { stories } = state.digest;
  if (state.view === "world") return stories;
  return stories
    .filter((s) => !state.hidden.has(s.topic))
    .map((s) => ({ ...s, rank: s.score + (state.country && s.countries.includes(state.country) ? HOME_BONUS : 0) }))
    .sort((a, b) => b.rank - a.rank);
}

function voter() {
  let id = saved.get("voter", null);
  if (!id) {
    const bytes = crypto.getRandomValues(new Uint8Array(16));
    id = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
    saved.set("voter", id);
  }
  return id;
}

function votePanel(story) {
  const output = el("output");
  const buttons = [[1, "Should rank higher"], [-1, "Should rank lower"]].map(([direction, label]) => {
    const button = el("button", { type: "button", "aria-pressed": String(state.votes[story.id] === direction) }, label);
    button.addEventListener("click", async () => {
      const next = state.votes[story.id] === direction ? 0 : direction;
      output.textContent = "";
      try {
        const response = await fetch("/api/votes", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ story_id: story.id, voter: voter(), direction: next }),
        });
        if (!response.ok) throw new Error(response.status);
        if (next) state.votes[story.id] = next; else delete state.votes[story.id];
        saved.set("votes", state.votes);
        buttons.forEach((b, i) => b.setAttribute("aria-pressed", String(next === [1, -1][i])));
        output.textContent = next ? "Vote saved" : "Vote removed";
      } catch {
        output.textContent = "Your vote was not saved. Check your connection and try again.";
      }
    });
    return button;
  });
  return el("div", { className: "vote" }, el("p", {}, "Is this in the right place?"), ...buttons, output);
}

function storyItem(story) {
  const size = Math.min(1, Math.max(0, (story.score - 47) / 27));
  const points = story.parts.filter((p) => p.points > 0);
  const details = el("details", { className: "more", open: state.open.has(story.id) },
    el("summary", {}, "Why it ranks here and where to read it"));
  const fill = () => {
    if (details.querySelector(".panel")) return;
    const factor = { sport: "Sport", culture: "Culture", crime: "Crime" }[story.topic];
    details.append(el("div", { className: "panel" },
      el("section", {},
        el("h3", {}, `Scores ${Math.round(story.score)} out of 100`),
        el("ul", {}, ...story.parts.map((p) => el("li", { className: "part" },
          el("b", {}, p.name),
          el("span", { className: "meter", role: "img", "aria-label": `${p.level.toFixed(1)} out of 3` },
            el("i", { style: { "--level": p.level } })),
          el("small", {}, p.reason)))),
        factor ? el("p", { className: "note" }, `${factor} stories count for less in the world ranking.`) : null),
      el("section", { className: "sources" },
        el("h3", {}, "Read it at"),
        el("ul", {}, ...story.sources.map((s) => el("li", {},
          el("b", {}, s.outlet), " ", link(s.title, s.url), " ", el("time", {}, ago(s.published))))),
        story.related.length ? el("div", { className: "related" },
          el("h3", {}, "Part of the same story"),
          el("ul", {}, ...story.related.map((s) => el("li", {}, el("b", {}, s.outlet), " ", link(s.title, s.url))))) : null),
      votePanel(story)));
  };
  details.addEventListener("toggle", () => {
    if (details.open) { state.open.add(story.id); fill(); } else state.open.delete(story.id);
  });
  if (details.open) fill();
  return el("li", { className: "story", style: { "--size": size.toFixed(3), "--score": story.score } },
    el("div", { className: "scale" },
      el("span", { className: "bar", "aria-hidden": "true" },
        ...points.map((p) => el("span", { title: p.name, style: { "--points": p.points } }))),
      el("b", { title: "Importance out of 100", "aria-label": `Importance ${Math.round(story.score)} out of 100` },
        String(Math.round(story.score)))),
    el("h2", {}, link(story.title, story.sources[0].url)),
    story.summary ? el("p", { className: "summary" }, story.summary) : null,
    el("p", { className: "why" }, why(story)),
    details);
}

function message(title, text, label, action) {
  $("message").replaceChildren(el("h2", {}, title), el("p", {}, text),
    label ? el("button", { type: "button", onclick: action }, label) : "");
  $("message").hidden = false;
  $("stories").replaceChildren();
  $("end").hidden = true;
}

function renderControls() {
  const { topics, stories } = state.digest;
  document.querySelectorAll("[data-view]").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.view === state.view)));
  $("mix").hidden = state.view !== "mine";
  if (!$("topics").childElementCount) {
    $("topics").append(...Object.entries(topics).map(([key, label]) => el("label", {},
      el("input", {
        type: "checkbox", checked: !state.hidden.has(key),
        onchange: (event) => {
          if (event.target.checked) state.hidden.delete(key); else state.hidden.add(key);
          saved.set("hiddenTopics", [...state.hidden]);
          state.shown = PAGE;
          render();
        },
      }), label)));
  }
  const countries = new Set(stories.flatMap((s) => s.countries));
  if (state.country) countries.add(state.country);
  $("country").replaceChildren(el("option", { value: "" }, "no particular country"),
    ...[...countries].sort().map((name) => el("option", { value: name }, name)));
  $("country").value = state.country;
}

function renderStatus() {
  const { generated_at: at, outlets, outlets_failed: failed } = state.digest;
  const old = Date.now() / 1000 - at > 3 * 3600;
  $("status").textContent = old
    ? `Last updated ${ago(at)}. Newer stories may be missing.`
    : `Updated ${ago(at)} from ${outlets.length} outlets`;
  $("outlets").textContent = `Outlets in this ranking: ${outlets.join(", ")}.`
    + (failed.length ? ` Could not be reached this time: ${failed.join(", ")}.` : "");
  $("day").textContent = new Intl.DateTimeFormat(undefined, { weekday: "long", day: "numeric", month: "long" }).format(new Date(at * 1000));
}

function render() {
  renderStatus();
  renderControls();
  const stories = rankedStories();
  $("lede").textContent = state.view === "world"
    ? "The ten stories that mattered most in the last 24 hours. The bigger the headline, the more it matters."
    : "The top stories in the topics you chose. Headline size still shows how much each matters to the world.";
  if (!stories.length) {
    if (state.view === "mine") message("Nothing in your topics right now", "Turn on another topic above to see more stories.");
    else message("No stories in the last 24 hours", "The outlets have not published anything new. Try again later.", "Try again", load);
    return;
  }
  $("message").hidden = true;
  const visible = stories.slice(0, state.shown);
  $("stories").replaceChildren(...visible.map(storyItem));
  const left = stories.length - visible.length;
  $("end").hidden = false;
  $("done").textContent = state.shown === PAGE ? "That’s the news that mattered. You’re done." : `${visible.length} stories shown.`;
  $("more").hidden = left <= 0;
  $("more").textContent = `Show ${Math.min(PAGE, left)} more`;
}

let timer;
async function load() {
  clearTimeout(timer);
  let wait = 5 * 60_000;
  try {
    const response = await fetch("/api/digest");
    if (response.status === 202) {
      if (!state.digest) message("Collecting today’s news", "The first ranking takes about a minute. This page will update by itself.");
      wait = 3000;
    } else if (!response.ok) {
      throw new Error(response.status);
    } else {
      const digest = await response.json();
      const changed = digest.generated_at !== state.digest?.generated_at;
      state.digest = digest;
      if (changed) render(); else renderStatus();
    }
  } catch {
    if (!state.digest) message("The news could not be loaded", "Check your connection, then try again.", "Try again", load);
    wait = 30_000;
  }
  timer = setTimeout(load, wait);
}

document.querySelectorAll("[data-view]").forEach((button) => button.addEventListener("click", () => {
  state.view = button.dataset.view;
  state.shown = PAGE;
  saved.set("view", state.view);
  if (state.digest) render();
}));
$("country").addEventListener("change", (event) => {
  state.country = event.target.value;
  saved.set("country", state.country);
  render();
});
$("mix").addEventListener("submit", (event) => event.preventDefault());
$("more").addEventListener("click", () => {
  const before = state.shown;
  state.shown += PAGE;
  render();
  $("stories").children[before]?.querySelector("a")?.focus();
});
load();
