// The TV player against a made-up AVPlay that refuses links which redirect to another server, as
// Samsung's does: `node platform/tests/redirects.mjs` (in samsung/). No browser, no internet;
// the login and addresses are made up.
import { build } from "esbuild";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const SAMSUNG = resolve(dirname(fileURLToPath(import.meta.url)), "..", "..");
const out = await build({ absWorkingDir: SAMSUNG, entryPoints: ["platform/tv/player.ts"], bundle: true, format: "esm", write: false });
const { createTvPlayer } = await import("data:text/javascript;base64," + Buffer.from(out.outputFiles[0].text).toString("base64"));

globalThis.window = globalThis;
globalThis.document = {
  hidden: false, addEventListener() {}, getElementById: () => null,
  createElement: () => ({ style: {}, setAttribute() {} }), body: { insertBefore() {}, firstChild: null },
};
const LINK = "http://provider.test:8080/movie/tester/made-up-pass/12.m3u8";
const FINAL = "http://edge.test/token-abc/12.m3u8";
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = 0, passed = 0;
function check(name, ok, got) {
  if (ok) passed++; else failed++;
  console.log((ok ? "ok    " : "FAIL  ") + name + (ok ? "" : "  got: " + JSON.stringify(got)));
}

/** One stream: `accepts` says which addresses AVPlay takes, `answer` what the link look-up gives. */
async function run({ live = false, start = 0, accepts, answer, during }) {
  const opened = [], events = [], asked = [], sought = [];
  let current = "", listener, aborted = 0;
  globalThis.fetch = (url, o) => {
    asked.push(o.headers);
    o.signal.addEventListener("abort", () => aborted++);
    return answer(url);
  };
  const refuse = { name: "InvalidValuesError", message: LINK };
  const p = createTvPlayer({
    open(u) { current = u; opened.push(u); }, close() {}, stop() {}, setListener(l) { listener = l; },
    setDisplayRect() {}, setDisplayMethod() {}, setSilentSubtitle() {}, play() {}, pause() {},
    getDuration: () => 60000, getState: () => "PLAYING", getTotalTrackInfo: () => [], getCurrentStreamInfo: () => [],
    seekTo(ms, ok) { sought.push(ms); ok(); },
    // both ways of telling, as a TV may do
    prepareAsync(ok, bad) { setTimeout(() => { if (accepts(current)) ok(); else { listener.onerror("PLAYER_ERROR_INVALID_URI"); bad(refuse); } }, 2); },
  });
  p.on((e) => events.push(e));
  const opening = p.open(LINK, { live, startSeconds: start });
  if (during) during(p);
  await Promise.race([opening, wait(6000)]);
  await wait(10);
  const ends = events.filter((e) => e.type === "ended");
  const message = ends.length && ends[0].reason.message || "";
  return { opened, asked, sought, aborted, ends, message, loaded: events.some((e) => e.type === "loaded"), secret: /tester|made-up-pass|provider\.test|edge\.test|token-abc/.test(JSON.stringify(events)) };
}
const redirects = async () => ({ ok: true, status: 206, redirected: true, url: FINAL });
const direct = async (url) => ({ ok: true, status: 206, redirected: false, url });
const onlyFinal = (u) => u === FINAL;

let r = await run({ accepts: onlyFinal, answer: redirects, start: 30 });
check("a movie whose link redirects plays from the final address", r.loaded && r.opened.join() === FINAL, r);
check("it starts where it was left", r.sought.join() === "30000", r.sought);
check("the look-up asks for two bytes and is dropped", r.asked[0].Range === "bytes=0-1" && r.aborted === 1, r);

r = await run({ accepts: () => true, answer: direct });
check("a movie without a redirect plays from its link", r.loaded && r.opened.join() === LINK, r);

r = await run({ accepts: () => true, answer: async () => { throw new TypeError("Failed to fetch"); } });
check("a failed look-up plays the link itself", r.loaded && r.opened.join() === LINK, r);

r = await run({ accepts: () => true, answer: () => new Promise(() => {}) });
check("a look-up without an answer gives up after 5 s", r.loaded && r.opened.join() === LINK && r.aborted === 1, r);

r = await run({ accepts: () => false, answer: redirects });
check("a refused final address ends once, saying so", r.ends.length === 1 && /did not accept the stream's address\. \(preparing · PLAYER_ERROR_INVALID_URI · link redirected\)/.test(r.message), r);
check("the reason has no login or address", !r.secret, r.message);

r = await run({ live: true, accepts: () => true, answer: redirects });
check("a live channel opens directly, with no look-up", r.loaded && r.opened.join() === LINK && !r.asked.length, r);

r = await run({ live: true, accepts: onlyFinal, answer: redirects });
check("a refused live link is tried once more at its final address", r.loaded && !r.ends.length && r.opened.join() === [LINK, FINAL].join(), r);

r = await run({ live: true, accepts: () => false, answer: redirects });
check("a live channel is tried twice at most", r.ends.length === 1 && r.opened.length === 2, r);

r = await run({ live: true, accepts: () => false, answer: direct });
check("a refused live link without a redirect ends once", r.ends.length === 1 && r.opened.length === 1 && /no redirect/.test(r.message), r);

r = await run({ accepts: () => true, answer: redirects, during: (p) => p.stop() });
check("leaving during the look-up opens nothing", !r.opened.length && !r.loaded, r);

console.log(`\n${passed} passed, ${failed} failed.`);
process.exit(failed ? 1 : 0);
