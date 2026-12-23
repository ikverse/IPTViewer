// `npm run lg-check`: runs platform/tests/lg-check.ts in a hidden (headless) Edge, never on
// screen, and prints what passed and failed. The page is served on 127.0.0.1; Edge's profile
// goes to the system's temporary folder. What it covers and leaves out is in lg-check.ts.

import { spawn } from "node:child_process";
import { mkdirSync, rmSync } from "node:fs";
import http from "node:http";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const LG = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const PROJECT = resolve(LG, "..");
const EDGE = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const PROFILE = join(tmpdir(), "iptviewer-lg-check", "run-" + Date.now());
mkdirSync(PROFILE, { recursive: true });

const { build } = createRequire(join(PROJECT, "samsung", "package.json"))("esbuild");
const built = await build({
  absWorkingDir: PROJECT,
  entryPoints: ["lg/platform/tests/lg-check.ts"],
  bundle: true,
  format: "iife",
  target: ["chrome68"],
  write: false,
  logLevel: "warning",
});
const script = built.outputFiles[0].text;

let result = null;
let finish = () => undefined;
const server = http.createServer((req, res) => {
  if (req.url === "/" || req.url.startsWith("/?")) {
    return res.writeHead(200, { "content-type": "text/html" }).end('<!DOCTYPE html><html><head><meta charset="utf-8"><title>running</title></head><body><script src="check.js"></script></body></html>');
  }
  if (req.url === "/check.js") return res.writeHead(200, { "content-type": "text/javascript" }).end(script);
  // the page sends its result here when its checks are done
  if (req.url === "/result" && req.method === "POST") {
    let body = "";
    req.on("data", (d) => (body += d));
    req.on("end", () => {
      result = body;
      res.writeHead(200).end("ok");
      finish();
    });
    return;
  }
  res.writeHead(404).end("not here");
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const url = `http://127.0.0.1:${server.address().port}/`;

const edge = spawn(EDGE, ["--headless=new", "--disable-gpu", "--no-first-run", `--user-data-dir=${PROFILE}`, "--autoplay-policy=no-user-gesture-required", "--remote-debugging-port=0", url], { stdio: "ignore" });
await new Promise((r) => {
  finish = r;
  setTimeout(r, 90000);
});
edge.kill();
server.close();
await new Promise((r) => setTimeout(r, 500));
try { rmSync(PROFILE, { recursive: true, force: true }); } catch {}
if (result === null) {
  console.error("lg-check FAILED: the page gave no result.");
  process.exit(1);
}
console.log(result);
process.exit(/\nPASSED: /.test(result) ? 0 : 1);
