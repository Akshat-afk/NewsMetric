/** Everything that goes to or comes from the server. In the phone app without a server, the engine on the phone answers the same questions. */
import { SERVER } from "./config.js";
import { call, native } from "./native.js";
import { keep, kept, saved } from "./saved.js";

const details = new Map();
let stamp;
const HALF_HOUR = 1800;

export const server = () => (native ? saved.get("server", "") || SERVER : "");
/** True when this phone collects and ranks the news itself. */
export const onPhone = () => native && !server();
/** Accepts "192.168.1.5:8000" as well as a full address. Gives null when it is not an address. */
export function setServer(text) {
  const typed = text.trim().replace(/\/+$/, "");
  const url = typed && !/^https?:\/\//i.test(typed) ? `${/^(localhost|[\d.]+|[^/]+\.local)(:\d+)?$/i.test(typed) ? "http" : "https"}://${typed}` : typed;
  if (url && !URL.canParse(url)) return null;
  saved.set("server", url);
  failed = null;
  details.clear();
  return url || SERVER;
}

/** Calls engine/src/phone.rs. Fails with the code UNAVAILABLE on a phone that cannot run it. */
async function engine(method, options) {
  const answer = JSON.parse((await call("Engine", method, options)).json);
  if (answer.error) throw new Error(answer.error);
  return answer;
}
async function askPhone(path, body = "") {
  const answer = await engine("request", { path, body });
  return { status: answer.status, ok: answer.status < 300, json: async () => answer.body };
}

const get = (path) => (onPhone() ? askPhone(path) : fetch(server() + path, { signal: AbortSignal.timeout(15_000) }));
const post = (path, body, options = {}) => (onPhone() ? askPhone(path, JSON.stringify(body)) : fetch(server() + path, {
  method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body), ...options,
}));

let ranking = null;
let failed = null;
/** The reader pressed a button, so do not wait. */
export const tryAgainNow = () => { failed = null; };
/** Ranks the news on this phone. Gives nothing when that is already going on, or went wrong in the last 20 seconds. */
function rankHere() {
  if (ranking || Date.now() - (failed?.at ?? 0) < 20_000) return undefined;
  if (!navigator.onLine) { failed = { at: Date.now(), error: new Error("No connection") }; return undefined; }
  ranking = engine("refresh").then(() => { failed = null; }, (error) => { failed = { at: Date.now(), error }; }).finally(() => { ranking = null; });
  return ranking;
}

/** As fetchDigest. `ranking` is there when a new ranking was started: ask again when it is done. */
async function digestHere() {
  const response = await get("/api/digest");
  const digest = response.ok && response.status !== 202 ? await response.json() : null;
  const old = !digest || Date.now() / 1000 - digest.generated_at > HALF_HOUR;
  const started = old ? rankHere() : undefined;
  if (!digest && !ranking) throw failed?.error ?? new Error("No news");
  if (digest && stamp !== digest.generated_at) { stamp = digest.generated_at; details.clear(); }
  return digest ? { digest, offline: Boolean(failed), ranking: started } : { collecting: true, ranking: started };
}

/** {digest}, {collecting: true} or {digest, offline: true} from the last visit. Throws when there is nothing to show. */
export async function fetchDigest() {
  if (onPhone()) return digestHere();
  try {
    const response = await get("/api/digest");
    if (response.status === 202) return { collecting: true };
    if (!response.ok) throw new Error(response.status);
    const digest = await response.json();
    if (stamp !== digest.generated_at) { stamp = digest.generated_at; details.clear(); keep("digest", digest); }
    return { digest };
  } catch (error) {
    const digest = await kept("digest");
    if (!digest) throw error;
    return { digest, offline: true };
  }
}

/** The long version of a story. Asked for once per digest. */
export function fetchStory(id) {
  if (!details.has(id)) {
    details.set(id, get(`/api/stories/${encodeURIComponent(id)}`).then((response) => {
      if (!response.ok) throw Object.assign(new Error("Story not available"), { gone: response.status === 404 });
      return response.json();
    }).catch((error) => { details.delete(id); throw error; }));
  }
  return details.get(id);
}

export async function fetchEvolution() {
  const response = await get("/api/evolution");
  if (!response.ok) throw new Error(response.status);
  return response.json();
}

export async function sendVote(storyId, voter, direction) {
  const response = await post("/api/votes", { story_id: storyId, voter, direction }).catch(() => null);
  if (response?.ok) return;
  throw new Error(response?.status === 429 ? "You have voted a lot this hour. Try again later."
    : response?.status === 404 ? "This story has left the ranking, so it can no longer be voted on."
    : "Your vote was not saved. Check your connection and try again.");
}
/** Sent while the page is closing, which is why nobody waits for an answer. */
export const sendOpens = (pairs) => post("/api/opens", { pairs }, { keepalive: true }).catch(() => {});
