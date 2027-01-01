/** One colour scale for importance, everywhere: violet is quiet, amber is the biggest news there is. */
const RAMPS = {
  night: [[0, "#9b7bff"], [0.35, "#e94fa4"], [0.68, "#ff6d4d"], [1, "#ffc038"]],
  day: [[0, "#6246c6"], [0.35, "#a92a8c"], [0.68, "#c62a50"], [1, "#bd3d05"]], // dark enough to read on a light page
};
const parse = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));

/** A world score of 30 or less is the cold end, 76 or more the hot end. */
export function heat(score, night = document.documentElement.dataset.mode !== "light") {
  const t = Math.min(1, Math.max(0, (score - 30) / 46));
  const ramp = RAMPS[night ? "night" : "day"];
  const at = Math.max(1, ramp.findIndex(([stop]) => stop >= t));
  const [[low, from], [high, to]] = [ramp[at - 1], ramp[at]];
  const k = (t - low) / (high - low);
  const [a, b] = [parse(from), parse(to)];
  return `#${a.map((v, i) => Math.round(v + (b[i] - v) * k).toString(16).padStart(2, "0")).join("")}`;
}
