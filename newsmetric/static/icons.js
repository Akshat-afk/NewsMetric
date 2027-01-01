/** One set of line icons, drawn on a 24 by 24 grid. */
const SHAPES = {
  today: "M4 6.5h16M4 12h10.5M4 17.5h5.5",
  you: "M12 12.5a4.25 4.25 0 1 0 0-8.5 4.25 4.25 0 0 0 0 8.5ZM4.5 20.5c.8-3.4 3.7-5.2 7.500-5.200s6.700 1.800 7.500 5.200",
  explore: "M10.750 17.500a6.750 6.750 0 1 0 0-13.500 6.750 6.750 0 0 0 0 13.500ZM20 20l-4.400-4.400",
  save: "M6.500 4h11v16l-5.500-4.200L6.500 20Z",
  settings: "M4 7.500h9M18.500 7.500H20M4 16.500h1.500M11 16.500h9M15.750 10.200a2.700 2.700 0 1 0 0-5.400 2.700 2.700 0 0 0 0 5.400ZM8.250 19.200a2.700 2.700 0 1 0 0-5.400 2.700 2.700 0 0 0 0 5.400Z",
  close: "M6 6l12 12M18 6 6 18",
  back: "M14.500 5.500 8 12l6.500 6.500",
  next: "M9.500 5.500 16 12l-6.500 6.500",
  share: "M12 15V4M8 7.500 12 3.700l4 3.800M6.500 11H5v9h14v-9h-1.500",
  out: "M9 5.500H5v13.500h13.500v-4M13 4.500h6.500V11M19 5l-8 8",
  play: "M8 5.200v13.600L18.800 12Z",
  closer: "M12 5.500v13M5.500 12h13",
  further: "M5.500 12h13",
  check: "M5 12.500 10 17.500 19.500 7",
};
const SVG = "http://www.w3.org/2000/svg";
export function icon(name) {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("class", `icon icon-${name}`);
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(SVG, "path");
  path.setAttribute("d", SHAPES[name]);
  svg.append(path);
  return svg;
}
/** Puts icons into the page's own markup: <i data-icon="save"></i> */
export const drawIcons = () => document.querySelectorAll("i[data-icon]").forEach((spot) => spot.replaceWith(icon(spot.dataset.icon)));
