/** The same few phrases, said the same way everywhere. */
const list = new Intl.ListFormat("en", { type: "conjunction" });

export function ago(seconds) {
  const minutes = Math.max(0, Math.round((Date.now() / 1000 - seconds) / 60));
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.round(minutes / 60);
  return hours < 48 ? `${hours} hr ago` : `${Math.round(hours / 24)} days ago`;
}
export const count = (n, one, many = `${one}s`) => `${n.toLocaleString("en")} ${n === 1 ? one : many}`;
export const covered = (story) => `Covered by ${count(story.outlet_count, "outlet")}${
  story.report_count < story.outlet_count ? `, ${count(story.report_count, "separate report")}` : ""}`;
export const reasons = (story) => `${[...story.why, covered(story)].join(". ")}.`;
export const because = (story) => (story.note ? `${story.note}.` : story.because?.length ? `Here because of ${list.format(story.because)}.` : "");
/** 0 to 1: how big a headline is. The headline is the measurement. */
export const size = (story, mine) => Math.min(1, Math.max(0, mine ? (story.field - 30) / 55 : (story.score - 47) / 27));
export const webLink = (url) => (/^https?:\/\//i.test(url) ? url : "#");
/** Some outlets start their summaries with a bullet. */
export const summary = (story) => story.summary.replace(/^[\s•·*-]+/, "");
