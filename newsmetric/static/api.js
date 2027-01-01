/** Everything that goes to or comes from the server. */
import { SERVER } from "./config.js";
import { native } from "./native.js";
import { keep, kept, saved } from "./saved.js";

const details = new Map();
let stamp;

export const server = () => (native ? saved.get("server", "") || SERVER : "");
/** Accepts "192.168.1.5:8000" as well as a full address. Gives null when it is not an address. */
export function setServer(text) {
  const typed = text.trim().replace(/\/+$/, "");
  const url = typed && !/^https?:\/\//i.test(typed) ? `${/^(localhost|[\d.]+|[^/]+\.local)(:\d+)?$/i.test(typed) ? "http" : "https"}://${typed}` : typed;
  if (url && !URL.canParse(url)) return null;
  saved.set("server", url);
  details.clear();
  return url || SERVER;
}

const get = (path, options = {}) => fetch(server() + path, { signal: AbortSignal.timeout(15_000), ...options });
const post = (path, body, options = {}) => fetch(server() + path, {
  method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body), ...options,
});

/** {digest}, {collecting: true} or {digest, offline: true} from the last visit. Throws when there is nothing to show. */
export async function fetchDigest() {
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
