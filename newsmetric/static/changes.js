/** What a returning reader has not seen yet. Worked out here, so the site never learns when anyone visited. */
const QUIET = 30 * 60; // a reload within half an hour is the same visit

/** The visit to compare with: {last: when the page was last left, before: what that visit itself compared with}. */
export function visitStart(saved, now) {
  const last = Number(saved?.last) || 0;
  return last && now - last < QUIET ? Number(saved.before) || 0 : last;
}

const number = (n) => n.toLocaleString("en");

/** Plain sentences about what changed in a story after `since`, most important first. */
export function whatChanged(story, since) {
  if (!since || story.first > since) return [];
  const lines = [];
  const split = (kind) => {
    const all = (story.changes ?? []).filter((c) => c.kind === kind);
    return [all.filter((c) => c.at <= since).at(-1), all.filter((c) => c.at > since).at(-1)];
  };
  const [deathsThen, deathsNow] = split("deaths");
  if (deathsNow) {
    lines.push(deathsThen ? `Deaths reported rose from ${number(deathsThen.value)} to ${number(deathsNow.value)}`
      : `${number(deathsNow.value)} ${deathsNow.value === 1 ? "death" : "deaths"} now reported`);
  }
  const [, event] = split("event");
  if (event && event.text !== story.title) lines.push(`New development: ${event.text}`);
  const [outletsThen, outletsNow] = split("outlets");
  if (outletsThen && outletsNow) lines.push(`Now covered by ${outletsNow.value} outlets, up from ${outletsThen.value}`);
  return lines;
}

/** One line of a story's history, for its details. */
export function historyLine(change) {
  if (change.kind === "deaths") return `${number(change.value)} ${change.value === 1 ? "death" : "deaths"} reported`;
  if (change.kind === "outlets") return `Covered by ${change.value} ${change.value === 1 ? "outlet" : "outlets"}`;
  return null; // events are shown as links
}
