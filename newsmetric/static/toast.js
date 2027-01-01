import { $, el } from "./dom.js";

let timer;
/** A short message at the bottom. With an action it stays long enough to press it. */
export function toast(text, label, action) {
  const box = $("toast");
  const hide = () => { clearTimeout(timer); box.hidePopover?.(); };
  box.replaceChildren(el("span", {}, text), label ? el("button", { type: "button", onclick: () => { hide(); action(); } }, label) : "");
  box.hidePopover?.(); // shown again, it lies on top of whatever was opened since
  box.showPopover?.();
  clearTimeout(timer);
  timer = setTimeout(hide, label ? 7000 : 2600);
  return hide;
}
