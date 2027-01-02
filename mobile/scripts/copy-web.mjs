/** Copies the site's own files into the app, so that there is only one version of every screen.
 * NEWSMETRIC_SERVER=https://news.example npm run sync   builds in the address of a server. Without it the app ranks the news
 * itself. Readers can choose either in Settings. */
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(dirname(fileURLToPath(import.meta.url)));
const from = join(here, "..", "newsmetric", "static");
const to = join(here, "www");
const server = (process.env.NEWSMETRIC_SERVER ?? "").replace(/\/+$/, "");
if (server && !/^https?:\/\//.test(server)) throw new Error("NEWSMETRIC_SERVER must start with http:// or https://");

rmSync(to, { recursive: true, force: true });
mkdirSync(to);
cpSync(from, join(to, "static"), { recursive: true });
rmSync(join(to, "static", "sw.js")); // the app carries its files, it needs no offline copy
writeFileSync(join(to, "index.html"), readFileSync(join(from, "index.html")));
rmSync(join(to, "static", "index.html"));
writeFileSync(join(to, "static", "config.js"), `/** Written by scripts/copy-web.mjs. */\nexport const SERVER = ${JSON.stringify(server)};\n`);
console.log(`Copied the site into www. ${server ? `News comes from ${server}` : "The app ranks the news itself."}`);
