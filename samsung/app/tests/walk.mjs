// The joined TV app's walkthrough on a PC: `node app/tests/walk.mjs` (in samsung/, after
// `npm run build`). Runs dist/ in a hidden (headless) Edge, never on screen, on the PC
// stand-ins with the made-up recorded answers in core/tests/fixtures and a made-up login.
// Only the remote's keys are pressed (the keyboard stands in). TVmaze and Wikipedia are
// answered here with made-up replies: nothing goes out to the internet.
// Edge's profile, the exported settings file and the pictures go to the system's temporary
// folder (iptviewer-walk). Prints one line per check and a count at the end.
//
//   node app/tests/walk.mjs            every flow
//   node app/tests/walk.mjs live film  only some (first is always run)

import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import http from "node:http";
import net from "node:net";
import { tmpdir } from "node:os";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const SAMSUNG = resolve(dirname(fileURLToPath(import.meta.url)), "..", "..");
// WALK_DIST=<folder>: another build of the same app (the LG TV app: ../lg/dist)
const DIST = process.env.WALK_DIST ? resolve(process.env.WALK_DIST) : join(SAMSUNG, "dist");
const FIXTURES = resolve(SAMSUNG, "..", "core", "tests", "fixtures");
const ICON = resolve(SAMSUNG, "..", "brand", "icon.png");
// each run has its own folder (an Edge left open by a stopped run cannot block the next one)
const RUNS = join(tmpdir(), "iptviewer-walk");
const TEMP = join(RUNS, "run-" + Date.now());
const PROFILE = join(TEMP, "edge-profile");
const DOWNLOADS = join(TEMP, "downloads");
const SHOTS = join(TEMP, "shots");
const EDGE = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
// a free port for Edge's debugging, found for each run
const DEBUG_PORT = await new Promise((done) => { const t = net.createServer(); t.listen(0, "127.0.0.1", () => { const n = t.address().port; t.close(() => done(n)); }); });
// the whole run stops (closing its Edge) after this many seconds: WALK_LIMIT=1200 to change
const LIMIT_S = Number(process.env.WALK_LIMIT || 900);
// made up: the recorded answers ignore the login
const LOGIN = { name: "Test home", server: "http://provider.test:8080", user: "tester", pass: "made-up-pass-123" };

if (!existsSync(join(DIST, "app.js"))) {
  console.error("Build first: npm run build (dist/app.js is missing).");
  process.exit(1);
}
// older runs' folders go, unless an Edge still holds one
if (existsSync(RUNS)) for (const d of readdirSync(RUNS)) { try { rmSync(join(RUNS, d), { recursive: true, force: true }); } catch {} }
[DOWNLOADS, SHOTS].forEach((d) => mkdirSync(d, { recursive: true }));

// ------------------------------------------------------------------ the page's server
let accountMode = "active";
// the first sync: the series list arrives in two parts, 2 s apart (padded with spaces so its
// size shows), so the sync screen can be seen with Series still downloading
let holdSeries = false;
// a refresh: a title nobody had, first in each list; and how long the movies take to come
let frontLists = false, slowMovies = 0;
const FRONT = { get_vod_streams: ["Early Bird (2026)", "stream_id"], get_series: ["Morning Tide", "series_id"], get_live_streams: ["BRAND NEW CHANNEL HD", "stream_id"] };
// the title database, IMDb's file and Wikidata's answer (made up from the titles the walk names),
// 503 until there are any
let detailsFiles = null, detailsQuestions = [];
const TYPES = { ".js": "text/javascript", ".html": "text/html", ".css": "text/css", ".wasm": "application/wasm", ".json": "application/json", ".ttf": "font/ttf", ".png": "image/png" };
const server = http.createServer((req, res) => {
  const url = decodeURIComponent(req.url.split("?")[0]);
  if (url === "/fixtures/account.json" && accountMode === "expired") {
    const a = JSON.parse(readFileSync(join(FIXTURES, "account.json"), "utf8"));
    a.user_info.status = "Expired";
    a.user_info.exp_date = "1700000000";
    return res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(a));
  }
  const list = /^\/fixtures\/(get_vod_streams|get_series|get_live_streams)\.json$/.exec(url);
  if (list && (frontLists || slowMovies) && !holdSeries) {
    const v = JSON.parse(readFileSync(join(FIXTURES, list[1] + ".json"), "utf8"));
    if (frontLists) v.unshift({ ...v[0], name: FRONT[list[1]][0], [FRONT[list[1]][1]]: "990001" });
    return setTimeout(() => res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(v)), list[1] === "get_vod_streams" ? slowMovies : 0);
  }
  if (url === "/fixtures/get_series.json" && holdSeries) {
    res.writeHead(200, { "content-type": "application/json" });
    res.write(" ".repeat(300 * 1024));
    return setTimeout(() => res.end(readFileSync(join(FIXTURES, "get_series.json"))), 2000);
  }
  if (url.startsWith("/details/")) {
    const f = detailsFiles && detailsFiles[url.slice(9)];
    if (req.method === "POST") {
      let body = "";
      req.on("data", (d) => (body += d)).on("end", () => detailsQuestions.push(new URLSearchParams(body).get("query")));
    }
    return res.writeHead(f ? 200 : 503).end(f || "");
  }
  if (url === "/fixtures/series_info.json") {
    // every episode as .mkv, so the PC stand-in plays it on its fake clock (it tries to really
    // play .mp4 addresses, which do not exist)
    const s = JSON.parse(readFileSync(join(FIXTURES, "series_info.json"), "utf8"));
    Object.keys(s.episodes || {}).forEach((k) => s.episodes[k].forEach((e) => (e.container_extension = "mkv")));
    return res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(s));
  }
  const file = url.startsWith("/fixtures/") ? join(FIXTURES, url.slice(10).replace(/[^a-z0-9_.-]/gi, "")) : join(DIST, url === "/" ? "index.html" : url.replace(/\.\./g, ""));
  if (!existsSync(file)) return res.writeHead(404).end();
  res.writeHead(200, { "content-type": TYPES[extname(file)] || "application/octet-stream" }).end(readFileSync(file));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}/`;

// ------------------------------------------------------------------ hidden Edge
const edge = spawn(EDGE, ["--headless=new", `--remote-debugging-port=${DEBUG_PORT}`, `--user-data-dir=${PROFILE}`, "--no-first-run", "--window-size=1920,1080",
  // the page keeps full speed even if Windows counts the hidden window as covered
  "--disable-background-timer-throttling", "--disable-backgrounding-occluded-windows", "--disable-renderer-backgrounding",
  "--disable-features=CalculateNativeWinOcclusion", "about:blank"], { stdio: "ignore" });
edge.on("error", (e) => { console.error("Could not start Edge:", e.message); process.exit(1); });
let closed = false;
function closeEdge() {
  if (closed) return;
  closed = true;
  server.close();
  spawnSync("powershell", ["-NoProfile", "-Command", "Get-CimInstance Win32_Process -Filter \"Name='msedge.exe'\" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($env:EDGE_PROFILE) } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }"], { stdio: "ignore", env: { ...process.env, EDGE_PROFILE: PROFILE } });
}
process.on("exit", closeEdge);
process.on("SIGINT", () => process.exit(130));
process.on("SIGTERM", () => process.exit(143));
let now = "starting";
setTimeout(() => { console.log(`\nStopped after ${LIMIT_S} s, during: ${now}`); process.exit(2); }, LIMIT_S * 1000).unref();

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let targets;
for (let i = 0; i < 60 && !targets; i++) {
  try { targets = await (await fetch(`http://127.0.0.1:${DEBUG_PORT}/json`)).json(); } catch { await sleep(250); }
}
const ws = new WebSocket(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let nextId = 0;
const waiting = new Map();
const eventWaiters = [];
const errors = [];
ws.onmessage = async (e) => {
  const m = JSON.parse(e.data);
  if (m.id && waiting.has(m.id)) { waiting.get(m.id)(m.result || m); waiting.delete(m.id); return; }
  if (m.method === "Runtime.exceptionThrown") errors.push(m.params.exceptionDetails.exception ? m.params.exceptionDetails.exception.description : m.params.exceptionDetails.text);
  if (m.method === "Fetch.requestPaused") answerOutside(m.params);
  for (const w of eventWaiters.slice()) if (w.method === m.method) { eventWaiters.splice(eventWaiters.indexOf(w), 1); w.resolve(m.params); }
};
const send = (method, params = {}) => new Promise((r) => { const id = ++nextId; waiting.set(id, r); ws.send(JSON.stringify({ id, method, params })); });
const waitEvent = (method, ms = 5000) => Promise.race([new Promise((resolve) => eventWaiters.push({ method, resolve })), sleep(ms).then(() => null)]);
// as a user's action, as a remote's key is (the PC's file picker needs one)
const ev = async (expr) => {
  const r = await send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true, userGesture: true });
  return r.result ? r.result.value : undefined;
};

// TVmaze and Wikipedia, answered here (made-up replies); their pictures are the app's icon
const PNG = readFileSync(ICON).toString("base64");
function answerOutside(p) {
  const u = p.request.url;
  let body, type = "application/json";
  if (u.startsWith("https://api.tvmaze.com/")) {
    const q = decodeURIComponent((/[?&]q=([^&]*)/.exec(u) || [])[1] || "");
    body = JSON.stringify([{ score: 1, show: { name: q, premiered: "2025-01-01", image: { original: "https://static.tvmaze.com/made-up.png" } } }]);
  } else if (/wikipedia\.org\//.test(u)) {
    const q = decodeURIComponent(((/[?&]gsrsearch=([^&]*)/.exec(u) || [])[1] || "").replace(/\+/g, " "));
    body = JSON.stringify({ query: { pages: [{ index: 1, title: q, description: "made-up film", thumbnail: { source: "https://upload.wikimedia.org/made-up.png" } }] } });
  } else {
    type = "image/png";
  }
  const b64 = type === "image/png" ? PNG : Buffer.from(body).toString("base64");
  send("Fetch.fulfillRequest", { requestId: p.requestId, responseCode: 200, responseHeaders: [{ name: "Content-Type", value: type }, { name: "Access-Control-Allow-Origin", value: "*" }], body: b64 });
}

// ------------------------------------------------------------------ remote keys and reading
const KEYS = { up: "ArrowUp", down: "ArrowDown", left: "ArrowLeft", right: "ArrowRight", ok: "Enter", back: "Escape", play: " ", ff: ".", rw: ",", chup: "PageUp", chdown: "PageDown", stop: "s" };
async function key(k, holdMs = 0) {
  const name = JSON.stringify(KEYS[k] || k);
  await ev(`document.dispatchEvent(new KeyboardEvent('keydown',{key:${name},bubbles:true}))`);
  if (holdMs) await sleep(holdMs);
  await ev(`document.dispatchEvent(new KeyboardEvent('keyup',{key:${name},bubbles:true}))`);
  await sleep(140);
  // WALK_DEBUG=1: where the focus went after each key
  if (process.env.WALK_DEBUG) console.log(`      ${k}${holdMs ? " (held)" : ""} → ${await screen()} · ${await active()}`);
}
const hold = () => key("ok", 750);
const screen = () => ev(`(document.querySelector('#stage > .screen:not([hidden]), #stage > #player:not([hidden])')||{}).id||''`);
const active = () => ev(`(()=>{const a=document.activeElement;if(!a||a===document.body)return '';return (a.textContent||a.value||'').trim().replace(/\\s+/g,' ').slice(0,80)})()`);
const activeIn = (sel) => ev(`!!(document.activeElement && document.activeElement.closest(${JSON.stringify(sel)}))`);
const text = (sel) => ev(`(document.querySelector(${JSON.stringify(sel)})||{}).innerText||''`);
const count = (sel) => ev(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
const toastText = () => ev(`(()=>{const t=document.getElementById('toast');return t&&t.classList.contains('show')?t.textContent:''})()`);
async function until(fn, ms = 8000) {
  const s = Date.now();
  while (Date.now() - s < ms) { if (await fn()) return true; await sleep(150); }
  return false;
}
async function pressUntil(k, fn, max = 30) {
  for (let i = 0; i < max; i++) { if (await fn()) return true; await key(k); }
  return !!(await fn());
}
async function shot(name) {
  const r = await send("Page.captureScreenshot", { format: "png" });
  if (r.data) writeFileSync(join(SHOTS, name + ".png"), Buffer.from(r.data, "base64"));
}
/** a top-menu entry ("Live TV", "Movies", …) */
/** the player's Settings button, then one of its panel's entries */
async function playerSetting(label, press = true) {
  await key("down"); // brings the controls back if they hid
  await pressUntil("down", () => activeIn("#player .pbottom"), 6);
  await pressUntil("right", async () => (await active()) === "Settings", 10);
  await key("ok");
  await until(async () => (await active()) === "Audio and subtitles", 2000);
  await pressUntil("down", async () => (await active()) === label, 6);
  if (press) {
    await key("ok");
    await sleep(300);
  }
}
/** Live TV: from wherever the focus is to the channel list */
async function toChannels() {
  await pressUntil("down", () => activeIn("#live .cat, #live .chrow"), 4);
  await pressUntil("right", () => activeIn("#live .chrow"), 4);
}
async function nav(label) {
  await pressUntil("up", () => activeIn("#topbar"), 12);
  if (!(await pressUntil("right", async () => (await active()) === label, 8))) await pressUntil("left", async () => (await active()) === label, 8);
  await key("ok");
  await sleep(600);
}
/** the profile menu (the round button at the top right): "Settings", "Switch provider", … */
async function profile(label) {
  await pressUntil("up", () => activeIn("#topbar"), 12);
  await pressUntil("right", () => activeIn("#topbar .me"), 10);
  await key("ok");
  await sleep(250);
  await pressUntil("down", async () => (await active()) === label, 8);
  await key("ok");
  await sleep(600);
}
/** the refresh button (the round one before the profile button): refreshes in the background */
async function refreshButton() {
  await pressUntil("up", () => activeIn("#topbar"), 12);
  if (!(await pressUntil("right", () => activeIn("#topbar .rf"), 10))) await pressUntil("left", () => activeIn("#topbar .rf"), 3);
  await key("ok");
  await sleep(250);
}
/** a row of Settings by its start: its category first, then down its panel */
const rowStarts = (t) => async () => (await active()).startsWith(t);
const CATEGORY = {
  "Sync across devices": "Account", "Refresh catalogue now": "Provider", "Preferred audio": "Playback", "Clear watch history": "Library",
  "Clear skip marks": "Library", "Export settings": "Library", "Import settings": "Library", Diagnostics: "About",
};
async function settingsRow(t) {
  if (await rowStarts(t)()) return true;
  await pressUntil("left", () => activeIn("#settings .scats"), 2);
  await pressUntil("down", () => activeIn("#settings .scats"), 4);
  const there = rowStarts(CATEGORY[t]);
  if (!(await pressUntil("down", there, 8))) await pressUntil("up", there, 8);
  await key("right");
  return pressUntil("down", rowStarts(t), 8);
}
/** from anywhere on Settings to the screen before it: Back leaves the panel first */
async function leaveSettings() {
  if (await activeIn("#settings .spanel")) await key("back");
  await key("back");
}

let passed = 0, failed = 0;
function check(name, ok, detail = "") {
  if (ok) passed++; else failed++;
  console.log((ok ? "  ok   " : "  FAIL ") + name + (ok || !detail ? "" : "  (" + detail + ")"));
}
async function section(name, fn) {
  console.log(name);
  now = name;
  const before = failed;
  try { await fn(); } catch (e) { check(name + ": ran to its end", false, e && e.message); }
  // a failure is easier to judge knowing whether the page counted as visible (hidden pages run slower)
  if (failed > before) console.log(`       (page hidden: ${await ev("document.hidden")})`);
  await shot(name.replace(/[^a-z0-9]+/gi, "-").toLowerCase());
}

// ------------------------------------------------------------------ start
await send("Runtime.enable");
await send("Page.enable");
await send("Network.enable");
await send("Fetch.enable", { patterns: [{ urlPattern: "https://api.tvmaze.com/*" }, { urlPattern: "https://*.wikipedia.org/*" }, { urlPattern: "https://static.tvmaze.com/*" }, { urlPattern: "https://upload.wikimedia.org/*" }] });
await send("Page.setDownloadBehavior", { behavior: "allow", downloadPath: DOWNLOADS });
const only = process.argv.slice(2);
const want = (n) => !only.length || only.indexOf(n) >= 0;
const appUrl = base + "?recorded=/fixtures/&db=walk" + Date.now();
async function load(more = "") {
  await send("Page.navigate", { url: appUrl + more });
  await sleep(300);
  await until(() => ev("!!window.__ready"), 15000);
  await sleep(400);
}

async function signIn(l, expectSync = true) {
  await ev(`(()=>{const i=[...document.querySelectorAll('#signin input')];const v=${JSON.stringify([l.name, l.server, l.user, l.pass])};i.forEach((x,n)=>x.value=v[n]);})()`);
  await pressUntil("ok", async () => (await active()) === "Sign in", 6);
  // the sync of the small recorded lists is quick: a watcher notes the most rows it showed
  // and every row's words it showed, with how many rows were done at the time
  await ev(`window.__rows=0;window.__seen=[];new MutationObserver(()=>{const n=document.querySelectorAll('#sync .syncrow.done').length;if(n>window.__rows)window.__rows=n;const w=[...document.querySelectorAll('#sync .syncrow')].map(r=>r.querySelector('.slabel').textContent+': '+r.querySelector('.scount').textContent).join(' | ');if(w&&window.__seen[window.__seen.length-1]!==n+' done | '+w)window.__seen.push(n+' done | '+w);}).observe(document.getElementById('stage'),{subtree:true,childList:true})`);
  await key("ok");
  if (expectSync) {
    await until(async () => (await screen()) === "home", 20000);
    return (await ev("window.__rows")) === 4;
  }
  return false;
}

await section("First start: Sign in, sync, Home", async () => {
  await load();
  check("opens on Sign in with no provider saved", (await screen()) === "signin");
  await ev(`document.querySelectorAll('#signin input').forEach(x=>x.value='')`);
  await pressUntil("ok", async () => (await active()) === "Sign in", 6);
  await key("ok");
  await until(async () => (await text("#signin .err")) !== "", 3000);
  check("an empty form says what is missing", /address and username/.test(await text("#signin .err")), await text("#signin .err"));
  await pressUntil("up", async () => (await ev("document.activeElement && document.activeElement.tagName")) === "INPUT" && (await ev("document.activeElement.placeholder")) === "Home", 8);
  holdSeries = true;
  const sync = await signIn(LOGIN);
  holdSeries = false;
  check("the sync screen shows its four rows, each finished", sync, String(await ev("window.__rows")));
  const seen = (await ev("window.__seen")) || [];
  check("rows start as Waiting", seen.some((w) => /Channels: Waiting/.test(w) && /Series: Waiting/.test(w)), seen.join("\n"));
  check("Series shows Downloading · 0.3 MB while Channels and Movies are done",
    seen.some((w) => /Channels: \d+ \/ \d+/.test(w) && /Movies: \d+ \/ \d+/.test(w) && /Series: Downloading · 0\.3 MB/.test(w) && /Reading names and tags: Waiting/.test(w)), seen.join("\n"));
  check("each row ends on its count", seen.some((w) => /^4 done/.test(w) && /Channels: \d+ \/ \d+ \| Movies: \d+ \/ \d+ \| Series: \d+ \/ \d+/.test(w)), seen.join("\n"));
  check("Home after the first sync", (await screen()) === "home");
  const rows = await ev(`[...document.querySelectorAll('#home h2')].map(e=>e.textContent)`);
  check("Home has rows", rows && rows.length >= 3, JSON.stringify(rows));
  check("the password is nowhere on the page", !(await ev(`document.documentElement.outerHTML.indexOf(${JSON.stringify(LOGIN.pass)})>=0`)));
});

if (want("posters")) await section("Posters from TVmaze and Wikipedia (made-up answers)", async () => {
  const found = await until(() => ev(`!!document.querySelector('#stage .tile img[src*="static.tvmaze.com"], #stage .tile img[src*="upload.wikimedia.org"]')`), 15000);
  check("a title with no poster gets one found online", found);
});

if (want("details")) await section("Details and IMDb ratings (made-up files)", async () => {
  const tiles = () => ev(`[...document.querySelectorAll('#movies .tile[data-id]')].map(t=>[t.dataset.id,t.querySelector('.cap.name').textContent,(t.querySelector('.imdb')||{}).textContent||''])`);
  const focused = () => ev(`document.activeElement?document.activeElement.dataset.id||'':''`);
  await load("&details=" + encodeURIComponent(base + "details/files.json"));
  await profile("Settings");
  await pressUntil("down", async () => (await active()) === "About", 8);
  check("About says when it does not work", await until(async () => /Movie and series details\s*Couldn't download/.test(await text("#settings .spanel")), 6000), (await text("#settings .spanel")).slice(0, 200));
  await key("back");
  await nav("Movies");
  await pressUntil("down", () => activeIn("#movies .gridvp"), 4);
  await key("right");
  const before = await tiles(), at = await focused();
  check("no badge yet", before.length > 2 && before.every((t) => !t[2]), JSON.stringify(before.slice(0, 4)));
  // every title drawn that is written in Latin letters, from Japan, rated 8.8
  const crc = (b) => { let c = ~0; for (const x of b) { c ^= x; for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (c & 1 ? 0xedb88320 : 0); } return (~c >>> 0).toString(16).padStart(8, "0"); };
  const known = before.filter((t) => /^[A-Za-z ]{4,}$/.test(t[1]));
  // the film with a date of its own came after the database (of 2001): only Wikidata knows it
  known.sort((a, b) => (a[1] === "The Made Up Film") - (b[1] === "The Made Up Film"));
  const late = known[known.length - 1], packed = known.slice(0, -1);
  const file = gzipSync(["IPTViewer details file 1", ...packed.map((t, i) => [t[1].toLowerCase().replace(/ /g, ""), "m", i + 7, i + 7, "", "Japan", "", ""].join("\t")), "end\t" + packed.length, ""].join("\n"));
  const row = (f, p, vs) => ({ f: { value: "http://www.wikidata.org/entity/" + f }, p: { value: p }, vs: { value: vs } });
  const answer = [row("Q900", "name", late[1]), row("Q900", "imdb", "tt000000" + (known.length + 6)), row("Q900", "kind", "Q1"), row("Q900", "country", "Q2"), row("Q1", "label", "film"), row("Q2", "label", "Japan")];
  detailsFiles = { sparql: JSON.stringify({ results: { bindings: answer } }), "search/shows": "[]", "files.json": JSON.stringify({ wikidata: { sum: crc(file), made: "2001-01-01" } }), "wikidata.gz": file, "ratings.tsv.gz": gzipSync("tconst\taverageRating\tnumVotes\n" + known.map((_, i) => `tt000000${i + 7}\t8.8\t2100000\n`).join("")) };
  check("the badges come while Movies is open", await until(async () => (await tiles()).some((t) => /8\.8/.test(t[2])), 15000), JSON.stringify((await tiles()).slice(0, 4)));
  const after = await tiles();
  check("no title moved, and the focus stayed", JSON.stringify(after.map((t) => t[0])) === JSON.stringify(before.map((t) => t[0])) && (await focused()) === at && !!at, at + " " + (await focused()));
  await until(async () => (await tiles()).find((t) => t[0] === late[0])[2], 8000);
  check("a title newer than the database is asked about, and gets its badge too", /8\.8/.test((await tiles()).find((t) => t[0] === late[0])[2]) && detailsQuestions.some((q) => q.includes(late[1])), detailsQuestions.length + " questions");
  await shot("details-badges");
  await pressUntil("up", () => activeIn("#movies .ftabs"), 12);
  // no title had a country before: opening any filter puts the details in, and Country is there
  check("Country is no filter before that", !/Country/.test(await text("#movies .ftabs")));
  await key("ok");
  await until(async () => /Country/.test(await text("#movies .ftabs")), 4000);
  await key("up");
  await pressUntil("right", async () => (await active()) === "Country", 8);
  await pressUntil("left", async () => (await active()) === "Country", 8);
  await key("ok");
  check("opening a filter shows the new values", await until(async () => /Japan/.test(await text("#movies .fvalues")), 4000), await text("#movies .fvalues"));
  await pressUntil("right", async () => /^Japan/.test(await active()), 20);
  await key("ok");
  await sleep(400);
  const japan = await tiles();
  check("and choosing one lists them, with their badges", japan.length > 0 && japan.every((t) => /8\.8/.test(t[2])), JSON.stringify(japan.slice(0, 3)));
  await shot("details-filter");
  await profile("Settings");
  await pressUntil("down", async () => (await active()) === "About", 8);
  check("About says how many titles are known and rated", await until(async () => new RegExp(`Movie and series details\\s*${japan.length} of \\d+ titles\\s*IMDb ratings\\s*${japan.length} of`).test(await text("#settings .spanel")), 4000), (await text("#settings .spanel")).slice(0, 200));
  await shot("details-about");
  // the next start: there from the first moment
  detailsFiles = null;
  await load();
  await nav("Movies");
  check("the badges are there at the next start", await until(async () => (await tiles()).some((t) => /8\.8/.test(t[2])), 4000));
});

await section("Restart: Home from the saved catalogue", async () => {
  await load();
  check("starts on Home", (await screen()) === "home");
  await until(async () => (await count("#home h2")) > 0, 8000);
  check("Home is filled from the saved catalogue", (await count("#home h2")) >= 3);
  await profile("Settings");
  check("Settings opens from the profile menu", (await screen()) === "settings");
  await settingsRow("Refresh catalogue now");
  check("Settings shows the account line", /Active until|Checking/.test(await text("#settings")), (await text("#settings")).slice(0, 200));
  await settingsRow("Diagnostics");
  await key("ok");
  await until(async () => (await screen()) === "diagnostics", 3000);
  // only the rows near the view are drawn: read on the way down
  let d = "";
  for (let i = 0; i < 40; i++) { d += "\n" + (await text("#diagnostics")); await key("down"); }
  check("Diagnostics shows start-up times", /Saved catalogue ready/.test(d) && /First screen shown/.test(d), d.slice(0, 300));
  check("Diagnostics shows brain time next to the total", /brain \d+ ms of \d+ ms/.test(d));
  check("Diagnostics names the login storage", /The browser \(PC test only\)/.test(d));
  check("Diagnostics shows the last key", /Last key pressed\s+(ok|down)/.test(d), (d.match(/Last key pressed[^\n]*\n?[^\n]*/) || [""])[0]);
  check("Diagnostics has no login or address", d.indexOf(LOGIN.pass) < 0 && d.indexOf(LOGIN.user) < 0 && d.indexOf("provider.test") < 0);
  await key("back");
  await key("back");
});

if (want("live")) await section("Live TV", async () => {
  await nav("Live TV");
  check("Live TV opens", (await screen()) === "live");
  check("categories are listed", (await count("#live .cat")) >= 3, String(await count("#live .cat")));
  await toChannels();
  check("channels are listed", (await count("#live .chrow")) >= 1);
  // Live TV opens on Favourites (empty) and then shows All: its sentence must not stay behind
  check("no leftover \"No favourites yet\" over the channels", (await count("#live .chans .empty")) === 0);
  const ch = await active();
  await key("right");
  if (await activeIn("#live .favb")) {
    await key("ok");
    await until(async () => /favourites/.test(await toastText()), 2000);
    check("the star adds a favourite", /Added to favourites|Removed from favourites/.test(await toastText()), await toastText());
    // the focus goes back to the channel by itself
    if (!(await activeIn("#live .chrow"))) await key("left");
  } else check("the star is next to the channel", false);
  await key("ok");
  await until(async () => (await screen()) === "player", 4000);
  check("OK plays the channel", (await screen()) === "player", ch);
  check("the player says Live", /Live/.test(await text("#player")));
  const t1 = await text("#player h1");
  await key("chup");
  await sleep(900);
  const t2 = await text("#player h1");
  check("CH+ goes to another channel", t1 !== t2 || (await count("#live .chrow")) === 1, `${t1} → ${t2}`);
  await key("chdown");
  await sleep(900);
  check("CH− comes back", (await text("#player h1")) === t1, await text("#player h1"));
  check("the screen saver is off while playing", (await ev("document.documentElement.getAttribute('data-keep-screen-on')")) === "1");
  await key("back");
  await until(async () => (await screen()) === "live", 3000);
  check("Back leaves the player", (await screen()) === "live");
  check("the screen saver is allowed again", (await ev("document.documentElement.getAttribute('data-keep-screen-on')")) === "0");
});

if (want("movies")) await section("Movies: grid, holding OK, detail", async () => {
  await nav("Movies");
  check("Movies opens", (await screen()) === "movies");
  await until(async () => (await count("#movies .tile")) > 0, 4000);
  check("the grid has titles", (await count("#movies .tile.poster")) >= 2);
  await pressUntil("down", () => activeIn("#movies .tile"), 6);
  await hold();
  await sleep(300);
  const menu = await text(".menu");
  check("holding OK on a tile opens its menu", /my list/i.test(menu), menu);
  await key("ok");
  await sleep(400);
  check("the menu changes My list", /my list/i.test(await toastText()), await toastText());
  await key("ok");
  await until(async () => (await screen()) === "detail", 3000);
  check("OK on a tile opens its page", (await screen()) === "detail");
  check("the page has its title and Play", (await text("#detail")).length > 20 && /Play|Resume/.test(await text("#detail .btns")));
  await key("back");
});

if (want("film")) await section("A film: stream error, another version, pause, resume", async () => {
  await nav("Movies");
  await until(async () => (await count("#movies .tile")) > 0, 4000);
  await pressUntil("down", () => activeIn("#movies .tile"), 6);
  // the film with two copies: its first cannot play on a PC
  await pressUntil("right", async () => /Made Up Film/.test(await active()), 6);
  await key("ok");
  await until(async () => (await screen()) === "detail", 3000);
  await pressUntil("left", async () => /Play|Resume/.test(await active()), 4);
  await key("ok");
  await until(async () => (await screen()) === "player", 4000);
  const error = await until(async () => /isn’t playing/.test(await text("#player")), 15000);
  if (error) {
    check("a stream that fails shows the error with Try another version", /Try another version/.test(await text("#player")));
    await pressUntil("right", async () => (await active()) === "Try another version", 4);
    await key("ok");
  }
  const timeNow = () => ev(`(document.querySelector('#player .ptime span')||{}).textContent||''`);
  const playing = await until(async () => /^0:0[3-9]|^0:[1-5]\d/.test(await timeNow()), 15000);
  check("another version plays", playing, await timeNow());
  await key("ff");
  await sleep(300);
  check("+10 s moves on", /0:1\d|0:2\d/.test(await toastText()), await toastText());
  await key("play");
  await sleep(1200);
  const p1 = await ev(`window.__pos=(document.querySelector('#player .ptime span')||{}).textContent`);
  await sleep(1200);
  check("Play/Pause pauses the clock", !!p1 && (await ev(`(document.querySelector('#player .ptime span')||{}).textContent`)) === p1, p1);
  await key("play");
  await sleep(2500);
  check("Play/Pause plays again", (await ev(`(document.querySelector('#player .ptime span')||{}).textContent`)) !== p1);
  // the app goes to the background: the film pauses and its place is saved
  await ev(`Object.defineProperty(document,'hidden',{configurable:true,get:()=>true});document.dispatchEvent(new Event('visibilitychange'))`);
  await sleep(600);
  const h1 = await ev(`(document.querySelector('#player .ptime span')||{}).textContent`);
  await sleep(1500);
  const h2 = await ev(`(document.querySelector('#player .ptime span')||{}).textContent`);
  check("going to the background pauses the film", !!h1 && h1 === h2, `${h1} → ${h2}`);
  await ev(`Object.defineProperty(document,'hidden',{configurable:true,get:()=>false});document.dispatchEvent(new Event('visibilitychange'))`);
  await key("back");
  await until(async () => (await screen()) === "detail", 3000);
  await sleep(500);
  check("the page now offers Resume", /Resume from/.test(await text("#detail .btns")), await text("#detail .btns"));
  await key("back");
  await nav("Home");
  await until(async () => /Continue watching/.test(await text("#home")), 4000);
  check("Continue watching shows the film", /Continue watching/.test(await text("#home")));
  await pressUntil("down", () => activeIn("#home .tile.wide"), 6);
  await key("ok");
  await until(async () => (await screen()) === "player", 4000);
  await until(async () => /Resuming from/.test(await toastText()), 3000);
  check("playing it again resumes (5 s earlier)", /Resuming from/.test(await toastText()), await toastText());
  // holding seeks faster and faster, and the video jumps once, after the button is let go
  const secs = (t) => t.split(":").reduce((n, x) => n * 60 + Number(x), 0);
  const clockNow = async () => secs(await ev(`document.querySelector('#player .ptime span').textContent`));
  const press = (type, k, repeat = false) => ev(`document.dispatchEvent(new KeyboardEvent('${type}',{key:'${KEYS[k]}',repeat:${repeat},bubbles:true}))`);
  const holdFor = async (k, ms) => {
    const at = [await clockNow()];
    await press("keydown", k);
    await sleep(500);
    at.push(await clockNow());
    const t0 = Date.now(), seen = [];
    while (Date.now() - t0 < ms) {
      await sleep(80);
      await press("keydown", k, true);
      seen.push([Date.now(), await clockNow()]);
    }
    at.push(seen[seen.length - 1][1]);
    await press("keyup", k);
    // film seconds per second held, over the first and the last quarter
    const q = Math.floor(seen.length / 4), rate = (x, y) => Math.abs(y[1] - x[1]) / ((y[0] - x[0]) / 1000);
    at.rates = [rate(seen[0], seen[q]), rate(seen[seen.length - 1 - q], seen[seen.length - 1])];
    return at;
  };
  // it may open on the copy that cannot play on a PC: wait for the film's length or the error
  const known = () => ev(`!/^0:00$/.test(document.querySelector('#player .ptime span:last-child').textContent)`);
  const broken = () => ev(`!document.querySelector('#player .perror').hidden`);
  await until(async () => (await broken()) || (await known()), 45000);
  if (await broken()) {
    console.log("       (the first copy failed, as it does on a PC: trying the other)");
    await pressUntil("right", async () => (await active()) === "Try another version", 4);
    await key("ok");
    await until(async () => !(await broken()) && (await known()) && (await clockNow()) >= 2, 15000);
  }
  await key("down");
  await pressUntil("up", () => activeIn("#player .seek"), 3);
  const t1 = await clockNow();
  await key("right");
  await sleep(600);
  const t2 = await clockNow();
  check("a short press on the time bar moves 10 seconds", t2 - t1 >= 9 && t2 - t1 <= 13, `${t1} → ${t2}`);
  // the stand-in film is 10 minutes long: 20 seconds per second at first, 30 at full speed
  const f = await holdFor("right", 6000);
  await sleep(700);
  const landed = await clockNow();
  check("holding Right speeds up", f.rates[1] > f.rates[0] * 1.2 && f[2] - f[0] > 100, `${f.join(" → ")} · ${f.rates.map((r) => r.toFixed(1)).join(" → ")} s per second · length ${await ev(`document.querySelector('#player .ptime span:last-child').textContent`)}`);
  check("the film goes where the bar was let go", Math.abs(landed - f[2]) <= 4, `${f[2]} → ${landed}`);
  const b = await holdFor("left", 1200);
  await sleep(700);
  check("holding Left goes back", b[2] < b[0] - 20 && Math.abs((await clockNow()) - b[2]) <= 4, b.join(" → "));
  // from hidden controls: the hold must not walk along the buttons
  await until(() => ev(`document.getElementById('player').classList.contains('hideui')`), 6000);
  const hid = await holdFor("right", 800);
  check("a hold from hidden controls keeps seeking", hid[2] > hid[1] + 5 && await activeIn("#player .seek"), `${hid.join(" → ")} · ${await active()}`);
  await sleep(500);
  // holding OK on +10s
  await key("down");
  await pressUntil("right", async () => (await active()) === "+10s", 5);
  await pressUntil("left", async () => (await active()) === "+10s", 5);
  const o1 = await clockNow();
  await key("ok", 2000);
  await sleep(500);
  const o2 = await clockNow();
  await sleep(700);
  check("holding OK on +10s seeks until it is let go", o2 - o1 > 25 && (await clockNow()) - o2 <= 3, `${o1} → ${o2} → ${await clockNow()}`);
  await key("back");
  await sleep(500);
});

if (want("series")) await section("A series: episodes, marks, Skip, next episode", async () => {
  await nav("Series");
  await until(async () => (await count("#series .tile")) > 0, 4000);
  await pressUntil("down", () => activeIn("#series .tile"), 6);
  await pressUntil("right", async () => /Pretend Saga/.test(await active()), 6);
  await key("ok");
  await until(async () => (await screen()) === "detail", 3000);
  await until(async () => (await count("#detail .ep")) > 0, 6000);
  check("the series page lists episodes (read from the provider)", (await count("#detail .ep")) > 0);
  await pressUntil("left", async () => /Play|Resume/.test(await active()), 4);
  await key("ok");
  await until(async () => (await screen()) === "player", 4000);
  await sleep(1500);
  check("an episode plays", /Season \d+ · Episode \d+/.test(await text("#player")), (await text("#player")).slice(0, 120));
  const ep1 = await text("#player h1");
  await playerSetting("Mark intro");
  check("Mark intro asks for its end", /press again where it ends/.test(await toastText()), await toastText());
  await sleep(2200);
  await playerSetting("Mark intro end");
  check("the intro is marked", /Intro marked/.test(await toastText()), await toastText());
  await key("rw");
  await sleep(800);
  const skip = await until(async () => (await ev("!document.querySelector('#player .skip').hidden")) && /Skip intro/.test(await text("#player .skip")), 3000);
  check("Skip intro shows inside the intro", skip);
  // the time bar: Up from the buttons, then Right moves 10 seconds
  await pressUntil("down", () => activeIn("#player .pbottom .pcontrols"), 4);
  await key("up");
  const onBar = await activeIn("#player .seek");
  const before = await ev(`(document.querySelector('#player .ptime span')||{}).textContent`);
  await key("right");
  await sleep(300);
  const after = await ev(`(document.querySelector('#player .ptime span')||{}).textContent`);
  check("Up from the buttons reaches the time bar, and Right moves on", onBar && before !== after, `${await active()} ${before} → ${after}`);
  await playerSetting("Mark outro");
  check("the outro is marked", /Credits marked/.test(await toastText()), await toastText());
  const next = await until(async () => /Next episode/.test(await text("#player .skip")), 3000);
  check("Next episode shows in the outro", next);
  if (next) {
    // the Skip button sits above Settings, at the right
    await pressUntil("right", async () => (await active()) === "Settings", 8);
    // Up goes to the time bar first (as on the PC), then to the Skip button above it
    await pressUntil("up", () => activeIn("#player .pskip"), 3);
    check("the Skip button can be reached", await activeIn("#player .pskip"), await active());
    await key("ok");
    await sleep(1500);
    check("Next episode plays the next one", (await screen()) === "player" && (await text("#player h1")) !== ep1, await text("#player h1"));
  }
  await key("back");
  await sleep(400);
  await key("back");
});

if (want("refresh")) await section("A refresh in the background keeps the place", async () => {
  const id = () => ev(`document.activeElement?document.activeElement.dataset.id||'':''`);
  const busy = () => ev(`!!document.querySelector('#topbar .rf.busy')`);
  const ended = () => until(async () => !(await busy()), 12000);
  /** the refresh starts, the movies held back meanwhile */
  const start = async (front) => { await ended(); frontLists = front; slowMovies = 5000; await refreshButton(); };
  const films = () => ev(`(document.querySelector('#movies h1 small')||{}).textContent`);
  await nav("Movies");
  await pressUntil("down", () => activeIn("#movies .gridvp"), 4);
  await key("right");
  await key("right");

  // the same lists: nothing on the page is drawn again
  await start(false);
  await pressUntil("down", () => activeIn("#movies .gridvp"), 4);
  const film = await active(), film0 = await id(), count0 = await films();
  await ev(`document.activeElement.__same=1`);
  check("the refresh is under way", await busy());
  await ended();
  await sleep(500);
  check("the same lists leave the grid alone", (await ev(`document.activeElement.__same===1`)) && (await active()) === film);

  // a film added above: the focus stays on its film, and the count follows
  await start(true);
  await pressUntil("down", () => activeIn("#movies .gridvp"), 4);
  await ended();
  await until(async () => (await films()) !== count0, 3000);
  await sleep(300);
  check("a film added above: the focus stays on its film", (await active()) === film && (await id()) !== film0, `${film} ${film0} → ${await active()} ${await id()}`);
  const n = (t) => Number(/of (\d+)/.exec(t)[1]);
  check("and the count follows", n(await films()) === n(count0) + 1, `${count0} → ${await films()}`);

  // an open series page
  await nav("Series");
  await pressUntil("down", () => activeIn("#series .tile"), 6);
  await pressUntil("right", async () => /Pretend Saga/.test(await active()), 6);
  await start(false);
  await pressUntil("down", () => activeIn("#series .tile"), 6);
  await pressUntil("right", async () => /Pretend Saga/.test(await active()), 6);
  await key("ok");
  await until(async () => (await count("#detail .ep")) > 0, 4000);
  await pressUntil("right", () => activeIn("#detail .ep"), 4);
  await key("down");
  const ep = await active(), title = await text("#detail h1");
  await ended();
  await sleep(700);
  check("an open series page stays on its series and episode", (await screen()) === "detail" && (await text("#detail h1")) === title && (await active()) === ep && !!ep, `${title} ${ep} → ${await text("#detail h1")} ${await active()}`);
  await key("back");
  await sleep(300);
  check("Back finds the series in its list", /Pretend Saga/.test(await active()), await active());

  // Live TV: the channel in focus
  /** from the refresh button: Down lands on the preview, Left from it on its channel */
  const toNile = async () => {
    await pressUntil("down", () => activeIn("#live"), 4);
    if (await activeIn("#live .preview")) await pressUntil("left", () => activeIn("#live .chrow"), 3);
    else await pressUntil("right", () => activeIn("#live .chrow"), 3);
    await pressUntil("down", async () => /Nile Demo/.test(await active()), 6);
  };
  await nav("Live TV");
  await toChannels();
  await pressUntil("down", async () => /Nile Demo/.test(await active()), 6);
  await start(true);
  await toNile();
  const all0 = await count("#live .chrow");
  check("a channel has the focus", /Nile Demo/.test(await active()), await active());
  await ended();
  await sleep(700);
  check("a channel added above: the focus stays on its channel", /Nile Demo/.test(await active()) && (await count("#live .chrow")) === all0 + 1, `${await active()} ${all0} → ${await count("#live .chrow")}`);

  // the player: the refresh stops, and runs again once it is left
  await start(false);
  await toNile();
  await key("ok");
  await until(async () => (await screen()) === "player", 4000);
  const plays = await text("#player h1");
  await sleep(6000);
  check("the lists wait while a channel plays", (await screen()) === "player" && (await text("#player h1")) === plays && !(await busy()));
  await key("back");
  await until(async () => (await screen()) === "live", 3000);
  check("Back finds its channel, the lists as they were", (await count("#live .chrow")) === all0 + 1, String(await count("#live .chrow")));
  check("the refresh runs again after the player", await until(busy, 5000));
  await ended();
  await sleep(700);
  check("and the lists are in", (await count("#live .chrow")) === all0, String(await count("#live .chrow")));
  frontLists = false;
  slowMovies = 0;
});

if (want("settings")) await section("Settings: preferred audio, clear history and marks", async () => {
  await profile("Settings");
  await settingsRow("Preferred audio");
  const before = await active();
  await pressUntil("ok", async () => /English/.test(await active()), 3);
  check("Preferred audio moves to English", /English/.test(await active()), `${before} → ${await active()}`);
  await key("back"); // from the panel to the categories: Up reaches the top menu from there
  await nav("Live TV");
  await toChannels();
  await key("ok");
  await until(async () => (await screen()) === "player", 4000);
  await sleep(1500);
  await playerSetting("Audio and subtitles");
  // the panel opens on the track in use
  check("the player switched to English audio", /^English\s*Selected/.test(await active()), await active());
  await key("back");
  await key("back");
  await sleep(300);
  await key("back");
  await sleep(500);
  await profile("Settings");
  await settingsRow("Preferred audio");
  await pressUntil("ok", async () => /Arabic/.test(await active()), 3);
  await settingsRow("Clear watch history");
  await key("ok");
  check("Clear asks for a second press", /Press again to clear/.test(await active()));
  await key("ok");
  await sleep(300);
  check("Clear watch history clears", /Watch history cleared/.test(await toastText()), await toastText());
  await settingsRow("Clear skip marks");
  await key("ok");
  await key("ok");
  await sleep(300);
  check("Clear skip marks clears", /Skip marks cleared/.test(await toastText()), await toastText());
  await leaveSettings();
});

if (want("usb")) await section("Export and import (the PC's stand-in for the USB stick)", async () => {
  await profile("Settings");
  await settingsRow("Export settings");
  await key("ok");
  await until(() => readdirSync(DOWNLOADS).some((f) => f === "IPTViewer-settings.json"), 5000);
  const file = join(DOWNLOADS, "IPTViewer-settings.json");
  const saved = existsSync(file) ? readFileSync(file, "utf8") : "";
  check("Export writes IPTViewer-settings.json", saved.length > 10, await toastText());
  check("the file has no login, address or stream link", saved && saved.indexOf(LOGIN.pass) < 0 && saved.indexOf(LOGIN.user) < 0 && saved.indexOf("provider.test") < 0 && !/\/movie\/|\/live\//.test(saved));
  // the same file with Preferred audio set to English, so importing has something to add
  const v = JSON.parse(saved || "{}");
  v.settings = Object.assign({}, v.settings, { audio: "English" });
  writeFileSync(join(TEMP, "import.json"), JSON.stringify(v));
  await send("Page.setInterceptFileChooserDialog", { enabled: true });
  await settingsRow("Import settings");
  const chooser = waitEvent("Page.fileChooserOpened");
  await key("ok");
  const opened = await chooser;
  if (opened) await send("DOM.setFileInputFiles", { files: [join(TEMP, "import.json")], backendNodeId: opened.backendNodeId });
  await until(async () => /Press again to import/.test(await active()), 3000);
  check("Import reads the file and says what it would add", /Press again to import/.test(await active()), (await toastText()) || (await active()));
  await key("ok");
  await sleep(500);
  check("a second press imports it", /Settings imported/.test(await toastText()), await toastText());
  await settingsRow("Preferred audio");
  check("the imported setting is in use", /English/.test(await active()), await active());
  await key("ok");
  await key("ok");
  await send("Page.setInterceptFileChooserDialog", { enabled: false });
  await leaveSettings();
});

if (want("offline")) await section("No internet", async () => {
  await send("Network.emulateNetworkConditions", { offline: true, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
  const shown = await until(() => ev("document.getElementById('offbar').classList.contains('show')"), 3000);
  check("the no-internet bar shows", shown);
  await send("Network.emulateNetworkConditions", { offline: false, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
  const gone = await until(() => ev("!document.getElementById('offbar').classList.contains('show')"), 3000);
  check("the bar goes when it comes back", gone);
});

if (want("providers")) await section("Providers: add, switch, edit, sign out, remove", async () => {
  await profile("Switch provider");
  check("Switch provider opens Choose a provider", (await screen()) === "providers");
  await until(async () => /Active until/.test(await text("#providers")), 6000);
  check("the provider's status line comes from the account check", /Active until/.test(await text("#providers")), (await text("#providers")).slice(0, 200));
  await pressUntil("down", async () => (await active()) === "Add provider", 6);
  await key("ok");
  await until(async () => (await screen()) === "signin", 3000);
  await pressUntil("up", async () => (await ev("document.activeElement && document.activeElement.placeholder")) === "Home", 8);
  await signIn({ ...LOGIN, name: "Second" });
  check("a second provider signs in and syncs", (await screen()) === "home");
  check("the top bar shows its letter", (await text("#topbar .me")) === "S");
  await profile("Switch provider");
  await until(async () => (await count("#providers .pcard")) === 2, 4000);
  check("both providers are listed", (await count("#providers .pcard")) === 2);
  // Edit the first: a new name only
  await pressUntil("up", async () => /Test home/.test(await active()), 6);
  await key("right");
  check("Edit is next to the card", (await active()) === "Edit");
  await key("ok");
  await until(async () => (await screen()) === "signin", 3000);
  check("Edit fills in the name, address and username", (await ev("[...document.querySelectorAll('#signin input')].map(i=>i.value).slice(0,3).join('|')")) === `${LOGIN.name}|${LOGIN.server}|${LOGIN.user}`);
  check("Edit never fills in the password", (await ev("document.querySelectorAll('#signin input')[3].value")) === "");
  await ev(`document.querySelector('#signin input').value='Renamed'`);
  await pressUntil("ok", async () => (await active()) === "Save", 6);
  await key("ok");
  await until(async () => (await screen()) === "providers", 4000);
  check("a new name alone is saved", /Renamed/.test(await text("#providers")), await toastText());
  // Choose it: it opens with its own lists
  await pressUntil("up", async () => /Renamed/.test(await active()), 6);
  await key("ok");
  await until(async () => (await screen()) === "home", 6000);
  check("choosing a provider opens its Home", (await screen()) === "home" && (await text("#topbar .me")) === "R");
  // Sign out: its status says so, and a late answer of an old check does not put back "Active"
  await profile("Sign out");
  await until(async () => (await screen()) === "providers", 3000);
  await until(async () => /Signed out/.test(await text("#providers")), 4000);
  await sleep(2500);
  const lines = await text("#providers");
  check("after Sign out the provider says Signed out, and stays so", /Renamed[\s\S]*Signed out/.test(lines), lines.slice(0, 200));
  // Choosing a signed-out provider asks for its login again
  await pressUntil("up", async () => /Renamed/.test(await active()), 6);
  await key("ok");
  await until(async () => (await screen()) === "signin", 4000);
  check("a signed-out provider asks for its login", (await screen()) === "signin");
  await key("back");
  await until(async () => (await screen()) === "providers", 3000);
  // Remove it
  await pressUntil("up", async () => /Renamed/.test(await active()), 6);
  await key("right");
  await key("right");
  check("Remove is at the end of the row", (await active()) === "Remove");
  await key("ok");
  await sleep(250);
  await pressUntil("left", async () => (await active()) === "Remove", 3);
  await key("ok");
  await until(async () => /Provider removed/.test(await toastText()), 3000);
  check("Remove takes it away", (await count("#providers .pcard")) === 1, await toastText());
});

if (want("expired")) await section("Account expired", async () => {
  if ((await screen()) === "providers") {
    await pressUntil("up", () => activeIn("#providers .pcard"), 6);
    await key("ok");
    await until(async () => (await screen()) === "home", 6000);
  }
  accountMode = "expired";
  await refreshButton();
  await until(async () => (await screen()) === "expired", 8000);
  check("an ended account shows the expired screen", (await screen()) === "expired");
  check("it says when the account ended", /ended on \d+ \w+ \d{4}/.test(await text("#expired")), await text("#expired .meta"));
  accountMode = "active";
});

check("no script errors on the page", errors.length === 0, errors.slice(0, 3).join(" | "));
// ------------------------------------------------------------------ the IPTViewer account
// A made-up account service on this PC (never the real one): accounts, passes and
// documents, each document saved only if nobody saved it since it was read.
const fire = { users: {}, docs: {}, clock: 0, requests: [] };
const fireServer = http.createServer((req, res) => {
  const cors = { "Access-Control-Allow-Origin": "*", "Access-Control-Allow-Headers": "Content-Type, Authorization", "Access-Control-Allow-Methods": "GET, POST, PATCH" };
  if (req.method === "OPTIONS") return res.writeHead(204, cors).end();
  let body = "";
  req.on("data", (c) => (body += c));
  req.on("end", () => {
    const path = req.url, route = path.split("?")[0];
    fire.requests.push({ method: req.method, path, body });
    const answer = (status, v) => res.writeHead(status, { ...cors, "Content-Type": "application/json" }).end(JSON.stringify(v));
    const error = (status, message) => answer(status, { error: { code: status, message, status: message } });
    if (/accounts:(signUp|signInWithPassword)$/.test(route)) {
      const v = JSON.parse(body || "{}");
      let uid;
      if (route.endsWith("signUp")) {
        if (fire.users[v.email]) return error(400, "EMAIL_EXISTS");
        uid = "uid" + (Object.keys(fire.users).length + 1);
        fire.users[v.email] = { uid, pass: v.password };
      } else {
        const u = fire.users[v.email];
        if (!u || u.pass !== v.password) return error(400, "INVALID_LOGIN_CREDENTIALS");
        uid = u.uid;
      }
      return answer(200, { localId: uid, email: v.email, idToken: "idt-" + uid, refreshToken: "rt-" + uid + "-long", expiresIn: "3600" });
    }
    if (route.endsWith("/v1/token")) {
      const uid = ((/refresh_token=rt-([^&]*)-long/.exec(body) || [])[1]) || "";
      if (!uid) return error(400, "INVALID_REFRESH_TOKEN");
      return answer(200, { user_id: uid, id_token: "idt-" + uid, refresh_token: "rt-" + uid + "-long", expires_in: "3600" });
    }
    const m = /\/documents\/users\/([^/]+)\/sync\/([^/?]+)/.exec(route);
    if (!m) return error(404, "NOT_FOUND");
    if (req.headers.authorization !== "Bearer idt-" + m[1]) return error(403, "PERMISSION_DENIED");
    const key = m[1] + "/" + m[2], now = fire.docs[key];
    if (req.method === "GET") return now ? answer(200, { fields: { data: { stringValue: now.text } }, updateTime: now.at }) : error(404, "NOT_FOUND");
    const q = new URLSearchParams(path.split("?")[1] || "");
    const want = q.get("currentDocument.updateTime"), mustBeNew = q.get("currentDocument.exists") === "false";
    if (mustBeNew ? !!now : !now || want !== now.at) return error(400, "FAILED_PRECONDITION");
    const at = "2026-12-19T10:00:" + String(++fire.clock).padStart(2, "0") + "Z";
    fire.docs[key] = { text: JSON.parse(body).fields.data.stringValue, at };
    return answer(200, { updateTime: at });
  });
});
await new Promise((r) => fireServer.listen(0, "127.0.0.1", r));
const FIRE = `http://127.0.0.1:${fireServer.address().port}`;
const ACCOUNT = { email: "viewer@example.test", pass: "Made-Up-Sync-Pass-7731" };
/** A device's first start: its own storage, no login saved, and the made-up account service. */
async function freshDevice(name) {
  await ev(`Object.keys(localStorage).filter(k=>k.indexOf('iptviewer.login.')===0).forEach(k=>localStorage.removeItem(k))`);
  await send("Page.navigate", { url: base + "?recorded=/fixtures/&db=" + name + Date.now() + "&cloud=" + encodeURIComponent(FIRE) });
  await sleep(300);
  await until(() => ev("!!window.__ready"), 15000);
  await sleep(400);
}
async function typeAccount(button) {
  await ev(`(()=>{const i=[...document.querySelectorAll('#account input')];i[0].value=${JSON.stringify(ACCOUNT.email)};i[1].value=${JSON.stringify(ACCOUNT.pass)};})()`);
  await pressUntil("down", async () => ["Sign in", "Create account"].indexOf(await active()) >= 0, 8);
  await pressUntil("right", async () => (await active()) === button, 4);
  await key("ok");
}
const providersDoc = () => {
  const k = Object.keys(fire.docs).find((x) => x.endsWith("/providers"));
  return k ? JSON.parse(fire.docs[k].text).providers : [];
};

if (want("account")) await section("IPTViewer account: create, then a new TV gets the providers", async () => {
  accountMode = "active";
  await freshDevice("acctA");
  check("a new TV offers the IPTViewer account on Sign in", await until(() => ev(`!document.querySelector('#signin .btns button:nth-child(3)').hidden`), 3000));
  await signIn(LOGIN);
  await profile("Settings");
  check("Settings starts with Sync across devices · Off", await settingsRow("Sync across devices"), await active());
  await key("ok");
  check("the account screen opens", await until(async () => (await screen()) === "account", 3000));
  await typeAccount("Create account");
  check("created and back on Settings", await until(async () => (await screen()) === "settings" && /Signed in as/.test(await text("#settings")), 8000), await text("#settings .spanel"));
  check("the first sync ends", await until(async () => /Last synced/.test(await text("#settings")), 10000), (await text("#settings")).slice(0, 300));
  const ps = providersDoc();
  check("the account keeps the provider: name, address, username and password", ps.length === 1 && ps[0].name === LOGIN.name && ps[0].server === LOGIN.server && ps[0].username === LOGIN.user && ps[0].password === LOGIN.pass, JSON.stringify(ps.map((p) => p.name)));
  check("the account password is never sent to the documents", !fire.requests.some((r) => r.path.indexOf("/sync/") >= 0 && r.body.indexOf(ACCOUNT.pass) >= 0));
  check("the IPTV password only in the providers document", !fire.requests.some((r) => r.path.indexOf("/sync/") >= 0 && !r.path.split("?")[0].endsWith("/providers") && r.body.indexOf(LOGIN.pass) >= 0));
  check("the passwords are nowhere on the page", !(await ev(`document.documentElement.outerHTML.indexOf(${JSON.stringify(ACCOUNT.pass)})>=0||document.documentElement.outerHTML.indexOf(${JSON.stringify(LOGIN.pass)})>=0`)));

  // ---- another TV, first start
  await freshDevice("acctB");
  check("opens on Sign in", (await screen()) === "signin");
  await shot("account-first-sign-in");
  await pressUntil("down", async () => (await active()) === "Sign in to your IPTViewer account", 12);
  await pressUntil("right", async () => (await active()) === "Sign in to your IPTViewer account", 4);
  await key("ok");
  check("the account screen opens from Sign in", await until(async () => (await screen()) === "account", 3000));
  await shot("account-screen");
  await typeAccount("Sign in");
  check("the account's providers appear, signed in", await until(async () => (await screen()) === "providers" && (await text("#providers")).indexOf(LOGIN.name) >= 0 && !/Enter password/.test(await text("#providers")), 10000), await text("#providers"));
  await shot("account-providers");
  await pressUntil("down", () => activeIn("#providers .pcard"), 4);
  await key("ok");
  check("then the sync and Home, with nothing typed", await until(async () => (await screen()) === "home", 20000), await screen());
});

console.log(`\n${passed} passed, ${failed} failed. Pictures: ${SHOTS}`);
process.exit(failed ? 1 : 0);
