// `node build/tv-check.mjs`: checks the TV parts (platform/tv/) against FAKE Samsung objects in a
// hidden (headless) Edge, and presses the remote's key codes through the DevTools protocol.
// This catches wiring mistakes only; it proves nothing about the real TV.
// Edge's profile goes to the system's temporary folder.

import { build } from "esbuild";
import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const SAMSUNG = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const OUT = join(SAMSUNG, ".pc-preview");
const PROFILE = join(tmpdir(), "iptviewer-tv-check", "edge-profile");
const EDGE = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const DEBUG_PORT = 9335;

mkdirSync(OUT, { recursive: true });
await build({
  absWorkingDir: SAMSUNG,
  entryPoints: ["platform/tests/tv-check.ts"],
  outfile: join(OUT, "tv-check.js"),
  bundle: true,
  format: "iife",
  target: ["chrome69"],
  logLevel: "warning",
});
writeFileSync(join(OUT, "tv-check.html"), '<!DOCTYPE html><html><head><meta charset="utf-8"><title>tv-check</title></head><body><script src="tv-check.js"></script></body></html>');

const server = http.createServer((req, res) => {
  const url = req.url.split("?")[0];
  const file = url === "/tv-check.js" ? join(OUT, "tv-check.js") : join(OUT, "tv-check.html");
  res.writeHead(200, { "Content-Type": file.endsWith(".js") ? "text/javascript" : "text/html" }).end(readFileSync(file));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));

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
const pageErrors = [];
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (d.id && pending[d.id]) { pending[d.id](d); delete pending[d.id]; }
  if (d.method === "Runtime.exceptionThrown") pageErrors.push(d.params.exceptionDetails.text);
};
const send = (method, params = {}) => new Promise((r) => { pending[++id] = r; ws.send(JSON.stringify({ id, method, params })); });
const ev = async (expression) => {
  const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
  return r.result && r.result.result ? r.result.result.value : undefined;
};
// The remote's key codes, as the TV sends them.
const down = (code, autoRepeat = false) => send("Input.dispatchKeyEvent", { type: "rawKeyDown", windowsVirtualKeyCode: code, nativeVirtualKeyCode: code, autoRepeat });
const up = (code) => send("Input.dispatchKeyEvent", { type: "keyUp", windowsVirtualKeyCode: code, nativeVirtualKeyCode: code });

const passed = [];
const failed = [];
try {
  await send("Page.enable");
  await send("Runtime.enable");
  await send("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/tv-check.html` });
  let auto;
  for (let i = 0; i < 60; i++) {
    await sleep(250);
    auto = await ev("window.__auto && window.__auto.done ? window.__auto : null");
    if (auto) break;
  }
  if (!auto) failed.push("page: checks did not finish");
  else { passed.push(...auto.passed); failed.push(...auto.failed); }

  await ev("window.__keys.length = 0");
  await down(13); await sleep(100); await up(13);
  await down(13); await sleep(800); await up(13);
  await down(40); await down(40, true); await up(40);
  for (const code of [10009, 10252, 427, 428, 412, 417, 413, 53]) { await down(code); await up(code); }
  await sleep(100);
  const got = JSON.parse((await ev("JSON.stringify(window.__keys)")) || "[]").map((e) => e.key + (e.hold ? "/hold" : "") + (e.repeat ? "/repeat" : "")).join(" ");
  const want = "ok ok/hold down down/repeat back playPause channelUp channelDown rewind fastForward stop 5";
  (got === want ? passed : failed).push(got === want ? "remote: TV key codes, short OK, held OK, repeats" : `remote: got "${got}", want "${want}"`);
  (pageErrors.length ? failed : passed).push(pageErrors.length ? "page: script errors: " + pageErrors.join(" | ") : "page: no script errors");
} finally {
  ws.close();
  closeEdge();
}

for (const p of passed) console.log("  ok    " + p);
for (const f of failed) console.log("  FAIL  " + f);
console.log(`\nTV parts against fake Samsung objects: ${passed.length} passed, ${failed.length} failed.`);
process.exit(failed.length ? 1 : 0);
