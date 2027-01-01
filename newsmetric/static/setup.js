/** The questions, in three steps. They edit a copy of the answers and hand it back when the reader saves. */
import { $, el } from "./dom.js";
import { heat } from "./heat.js";
import { tick } from "./native.js";
import { LENGTHS, MAX_WORDS, MIXES, TOPIC_LEVELS, TOUCHES, defaults, normalise, personalise } from "./personal.js";

const PREVIEW = 5;
const STEPS = ["Topics", "Names", "Balance"];
let digest;
let draft;
let taste;
let step = 0;

const choice = (type, name, label, checked, onchange, className = "chip") => el("label", { className },
  el("input", { type, name, checked, onchange: (event) => { tick(); onchange(event); } }), el("span", {}, label));

function places() {
  const known = digest.places ?? digest.stories.flatMap((s) => s.countries);
  return [...new Set([...known, draft.home, ...draft.follow])].filter(Boolean).sort();
}

const options = (first, names) => [el("option", { value: "" }, first), ...names.map((name) => el("option", { value: name }, name))];

function drawTopics() {
  $("q-topics").replaceChildren(...Object.entries(digest.topics).map(([key, label]) => {
    const level = draft.topics[key] ?? 1;
    const name = el("span", { className: "topic-name", id: `topic-${key}` }, label);
    const picks = el("div", { className: "chips interests", role: "group", "aria-label": `Within ${label}`, hidden: level !== 2 },
      ...Object.entries(digest.interests?.[key] ?? {}).map(([interest, text]) => {
        const path = `${key}/${interest}`;
        return choice("checkbox", "interests", text, draft.interests.includes(path), (event) => {
          draft.interests = event.target.checked ? [...draft.interests, path] : draft.interests.filter((other) => other !== path);
          preview();
        });
      }));
    const row = el("div", { className: "topic", role: "radiogroup", "aria-labelledby": name.id, "data-level": level }, name,
      el("div", { className: "levels" }, ...TOPIC_LEVELS.map(([text, value]) =>
        choice("radio", `topic-${key}`, text, value === level, () => {
          draft.topics[key] = value;
          row.dataset.level = value;
          picks.hidden = value !== 2;
          preview();
        }, "level"))));
    return el("div", {}, row, picks);
  }));
}

const chips = (box, names, remove) => {
  box.replaceChildren(...names.map((name) => el("li", {}, el("button", {
    type: "button", className: "chip gone", "aria-label": `Remove ${name}`, onclick: () => remove(name),
  }, name, el("span", { "aria-hidden": "true" }, "×")))));
  box.hidden = !names.length;
};

function drawWords() {
  chips($("words"), draft.words, (word) => {
    draft.words = draft.words.filter((other) => other !== word);
    drawWords();
    $("q-word").focus();
    preview();
  });
}

function addWord() {
  const word = $("q-word").value.trim().slice(0, 40);
  $("q-word").value = "";
  if (word.length < 2 || draft.words.some((w) => w.toLowerCase() === word.toLowerCase()) || draft.words.length >= MAX_WORDS) return;
  draft.words = [...draft.words, word];
  drawWords();
  preview();
}

function drawPlaces() {
  $("q-home").replaceChildren(...options("Choose a country", places().filter((name) => name !== "Antarctica")));
  $("q-home").value = draft.home;
  const free = places().filter((name) => name !== draft.home && !draft.follow.includes(name));
  $("q-follow").replaceChildren(...options("Add a country", free));
  chips($("followed"), draft.follow, (name) => {
    draft.follow = draft.follow.filter((other) => other !== name);
    drawPlaces();
    $("q-follow").focus();
    preview();
  });
}

function drawChoices() {
  $("q-touches").replaceChildren(...Object.entries(TOUCHES).map(([key, [label]]) =>
    choice("checkbox", "touches", label, draft.touches.includes(key), (event) => {
      draft.touches = event.target.checked ? [...draft.touches, key] : draft.touches.filter((other) => other !== key);
      preview();
    })));
  const single = (box, field, entries) => $(box).replaceChildren(...entries.map(([value, label]) =>
    choice("radio", field, label, draft[field] === value, () => { draft[field] = value; preview(); }, "option")));
  single("q-mix", "mix", Object.entries(MIXES).map(([key, [label]]) => [key, label]));
  single("q-upsetting", "upsetting", [["all", "Show me all of it"], ["major", "Only when it is major, or in my country"]]);
  single("q-length", "length", LENGTHS.map((count) => [count, `${count} stories`]));
}

/** The reader's top stories under the current answers. Stories slide to their new place. */
function preview() {
  const list = $("preview");
  const before = new Map([...list.children].map((item) => [item.dataset.id, item]));
  const from = new Map([...before].map(([id, item]) => [id, item.getBoundingClientRect().top]));
  const stories = personalise(digest, draft, taste);
  const top = stories.slice(0, PREVIEW);
  list.replaceChildren(...top.map((story) => {
    const item = before.get(story.id) ?? el("li", { "data-id": story.id }, el("b", {}, story.title), el("small", {}));
    item.style.setProperty("--size", Math.min(1, Math.max(0, (story.field - 30) / 55)).toFixed(3));
    item.style.setProperty("--heat", heat(story.field * 0.9));
    item.lastChild.textContent = story.note ?? story.because.slice(0, 3).join(", ");
    return item;
  }));
  $("preview-empty").hidden = top.length > 0;
  $("preview-empty").textContent = Object.keys(digest.topics).every((key) => draft.topics[key] === 0)
    ? "Every topic is hidden. Choose Some or More for at least one."
    : "No story fits these answers today. Show more topics, or allow more upsetting news.";
  if (!from.size || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  for (const item of list.children) {
    const old = from.get(item.dataset.id);
    const moved = old === undefined ? 0 : old - item.getBoundingClientRect().top;
    if (old === undefined) item.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 350 });
    else if (moved) item.animate([{ transform: `translateY(${moved}px)` }, { transform: "none" }], { duration: 350, easing: "cubic-bezier(.2,.7,.2,1)" });
  }
}

function draw() {
  drawTopics();
  drawWords();
  drawPlaces();
  drawChoices();
  $("preview").replaceChildren();
  preview();
}

function showStep(next, focus = true) {
  step = next;
  document.querySelectorAll("[data-step]").forEach((part) => { part.hidden = Number(part.dataset.step) !== step; });
  $("steps").replaceChildren(...STEPS.map((name, i) => el("li", {}, el("button", {
    type: "button", "aria-current": i === step ? "step" : null, onclick: () => showStep(i),
  }, name))));
  const last = step === STEPS.length - 1;
  $("setup-next").hidden = last;
  $("setup-save").classList.toggle("primary", last);
  $("setup-back").textContent = step ? "Back" : "Cancel";
  if (!focus) return;
  scrollTo(0, 0);
  document.querySelector(`[data-step="${step}"] h1`).focus({ preventScroll: true });
}

export function openSetup(currentDigest, profile, currentTaste) {
  digest = currentDigest;
  draft = normalise(structuredClone(profile));
  taste = currentTaste;
  draw();
  showStep(0, false);
}

export function wireSetup({ onSave, onCancel }) {
  $("add-word").addEventListener("click", addWord);
  $("q-word").addEventListener("keydown", (event) => {
    if (event.key !== "Enter") return;
    event.preventDefault(); // Enter adds the word; it must not send the form
    addWord();
  });
  $("q-home").addEventListener("change", (event) => {
    draft.home = event.target.value;
    draft.follow = draft.follow.filter((name) => name !== draft.home);
    drawPlaces();
    preview();
  });
  $("q-follow").addEventListener("change", (event) => {
    if (!event.target.value) return;
    draft.follow = [...draft.follow, event.target.value];
    drawPlaces();
    preview();
  });
  $("setup").addEventListener("submit", (event) => {
    event.preventDefault();
    addWord(); // a word typed but not added yet still counts
    onSave(draft);
  });
  $("setup-next").addEventListener("click", () => { tick(); addWord(); showStep(step + 1); });
  $("setup-back").addEventListener("click", () => { if (step) showStep(step - 1); else onCancel(); });
  $("setup-reset").addEventListener("click", () => {
    draft = { ...defaults(), learn: draft.learn, share: draft.share };
    draw();
  });
}
