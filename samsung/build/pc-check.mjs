// `npm run pc-check`: checks every PC stand-in in a hidden (headless) Edge, never on screen.
// Builds platform/tests/pc-check.ts into samsung/.pc-preview/, serves it on 127.0.0.1 with the
// made-up recorded answers from core/tests/fixtures, presses keys through the DevTools protocol,
// drives the file picker and the download, and prints what passed and failed.
// Edge's profile, the test file and the download go to the system's temporary folder.

import { build } from "esbuild";
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const SAMSUNG = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const FIXTURES = resolve(SAMSUNG, "..", "core", "tests", "fixtures");
const OUT = join(SAMSUNG, ".pc-preview");
const TEMP = join(tmpdir(), "iptviewer-pc-check");
const PROFILE = join(TEMP, "edge-profile");
const DOWNLOADS = join(TEMP, "downloads");
const EDGE = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const DEBUG_PORT = 9334;

mkdirSync(OUT, { recursive: true });
rmSync(DOWNLOADS, { recursive: true, force: true });
mkdirSync(DOWNLOADS, { recursive: true });

await build({
  absWorkingDir: SAMSUNG,
  entryPoints: ["platform/tests/pc-check.ts"],
  outfile: join(OUT, "pc-check.js"),
  bundle: true,
  format: "iife",
  target: ["chrome69"],
  logLevel: "warning",
});
writeFileSync(join(OUT, "pc-check.html"), '<!DOCTYPE html><html><head><meta charset="utf-8"><title>pc-check</title></head><body><script src="pc-check.js"></script></body></html>');

// The page's server: the check page, the recorded answers, and three test addresses.
const server = http.createServer((req, res) => {
  const url = req.url.split("?")[0];
  if (url === "/missing") return res.writeHead(404).end("not here");
  if (url === "/slow") return setTimeout(() => res.writeHead(200).end("late"), 3000);
  if (url === "/stall") {
    res.writeHead(200, { "Content-Type": "text/plain" });
    res.write("partial");
    return setTimeout(() => res.end(), 3000);
  }
  let file = null;
  if (url.startsWith("/fixtures/")) file = join(FIXTURES, url.slice(10).replace(/[^a-z0-9_.-]/gi, ""));
  else if (url === "/" || url === "/pc-check.html") file = join(OUT, "pc-check.html");
  else if (url === "/pc-check.js") file = join(OUT, "pc-check.js");
  if (!file || !existsSync(file)) return res.writeHead(404).end();
  const type = file.endsWith(".js") ? "text/javascript" : file.endsWith(".json") ? "application/json" : "text/html";
  res.writeHead(200, { "Content-Type": type }).end(readFileSync(file));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}/`;

// Hidden Edge. Closed at the end, also when the run stops early.
const edge = spawn(EDGE, ["--headless=new", `--remote-debugging-port=${DEBUG_PORT}`, `--user-data-dir=${PROFILE}`, "--no-first-run", "--window-size=1920,1080", "about:blank"], { stdio: "ignore" });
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

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let targets;
for (let i = 0; i < 60 && !targets; i++) {
  try { targets = await (await fetch(`http://127.0.0.1:${DEBUG_PORT}/json`)).json(); } catch { await sleep(250); }
}
const ws = new WebSocket(targets.find((t) => t.type === "page").webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0;
const pending = {};
const waiters = [];
const pageErrors = [];
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (d.id && pending[d.id]) { pending[d.id](d); delete pending[d.id]; }
  if (d.method === "Runtime.exceptionThrown") pageErrors.push(d.params.exceptionDetails.text);
  for (const w of waiters.slice()) if (w.method === d.method) { waiters.splice(waiters.indexOf(w), 1); w.resolve(d.params); }
};
const send = (method, params = {}) => new Promise((r) => { pending[++id] = r; ws.send(JSON.stringify({ id, method, params })); });
const waitFor = (method) => new Promise((resolve) => waiters.push({ method, resolve }));
const ev = async (expression, userGesture = false) => {
  const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true, userGesture });
  return r.result && r.result.result ? r.result.result.value : undefined;
};

const KEYS = {
  Enter: { code: "Enter", vk: 13, text: "\r" }, ArrowDown: { code: "ArrowDown", vk: 40 }, Escape: { code: "Escape", vk: 27 },
  " ": { code: "Space", vk: 32, text: " " }, "5": { code: "Digit5", vk: 53, text: "5" }, PageUp: { code: "PageUp", vk: 33 },
};
async function keyDown(key, autoRepeat = false) {
  const k = KEYS[key];
  await send("Input.dispatchKeyEvent", { type: k.text ? "keyDown" : "rawKeyDown", key, code: k.code, windowsVirtualKeyCode: k.vk, text: k.text, autoRepeat });
}
async function keyUp(key) {
  const k = KEYS[key];
  await send("Input.dispatchKeyEvent", { type: "keyUp", key, code: k.code, windowsVirtualKeyCode: k.vk });
}

const passed = [];
const failed = [];
const ok = (name, cond, detail = "") => (cond ? passed : failed).push(cond ? name : `${name}: ${detail}`);

try {
  await send("Page.enable");
  await send("Runtime.enable");
  await send("DOM.enable");
  await send("Page.navigate", { url: base + "pc-check.html" });

  // Automatic checks (player, storage, network, login, life).
  let auto;
  for (let i = 0; i < 80; i++) {
    await sleep(250);
    auto = await ev("window.__auto && window.__auto.done ? window.__auto : null");
    if (auto) break;
  }
  if (!auto) failed.push("page: automatic checks did not finish");
  else { passed.push(...auto.passed); failed.push(...auto.failed); }

  // Remote: keys pressed as a person would.
  await ev("window.__keys.length = 0");
  await keyDown("Enter"); await sleep(100); await keyUp("Enter");
  await keyDown("Enter"); await sleep(800); await keyUp("Enter");
  await keyDown("ArrowDown"); await keyDown("ArrowDown", true); await keyUp("ArrowDown");
  for (const k of ["Escape", " ", "5", "PageUp"]) { await keyDown(k); await keyUp(k); }
  await sleep(100);
  const keys = (await ev("JSON.stringify(window.__keys)")) || "[]";
  const got = JSON.parse(keys).map((e) => e.key + (e.hold ? "/hold" : "") + (e.repeat ? "/repeat" : "")).join(" ");
  const want = "ok ok/hold down down/repeat back playPause 5 channelUp";
  ok("remote: keys, short OK, held OK, repeats", got === want, `got "${got}", want "${want}"`);

  // USB file: import through the file picker.
  const sample = join(TEMP, "IPTViewer-settings.json");
  writeFileSync(sample, '{"made_up_settings":true}');
  await send("Page.setInterceptFileChooserDialog", { enabled: true });
  const chooser = waitFor("Page.fileChooserOpened");
  await ev("window.__usbRead = window.__usb.read().then(t => window.__usbText = t, e => window.__usbText = 'ERROR ' + e.message); 1", true);
  const opened = await Promise.race([chooser, sleep(3000).then(() => null)]);
  if (opened) await send("DOM.setFileInputFiles", { files: [sample], backendNodeId: opened.backendNodeId });
  await sleep(300);
  ok("usb: import reads the chosen file", (await ev("window.__usbText")) === '{"made_up_settings":true}', String(await ev("window.__usbText")));

  // USB file: export as a download.
  await send("Page.setDownloadBehavior", { behavior: "allow", downloadPath: DOWNLOADS });
  await ev("window.__usb.write('{\"exported\":1}')", true);
  const outFile = join(DOWNLOADS, "IPTViewer-settings.json");
  for (let i = 0; i < 20 && !existsSync(outFile); i++) await sleep(150);
  ok("usb: export downloads the file", existsSync(outFile) && readFileSync(outFile, "utf8") === '{"exported":1}');

  ok("page: no script errors", pageErrors.length === 0, pageErrors.join(" | "));
} finally {
  ws.close();
  closeEdge();
}

for (const p of passed) console.log("  ok    " + p);
for (const f of failed) console.log("  FAIL  " + f);
console.log(`\nPC stand-ins: ${passed.length} passed, ${failed.length} failed.`);
process.exit(failed.length ? 1 : 0);
