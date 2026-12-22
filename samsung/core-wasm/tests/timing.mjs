// Times the brain's WebAssembly build under Node on the full lists in sample/, in the order
// the TV runs it:
//   1. a first sync on a fresh brain: read the six lists, build, save;
//   2. start-up, in a fresh Node process as on a fresh TV start: load the saved catalogue,
//      Home, pages, filters, search; then the daily sync on top of the loaded catalogue.
// Each step shows its time, the brain's memory after it and how often the memory grew (on
// the TV's browser each growth may copy the whole memory). A PC is much faster than a TV:
// read these as "how heavy"; plain work took about 7 times longer on the user's 2021 TV.
// Usage (after `node build.mjs`): node tests/timing.mjs [folder under sample/, e.g. provider2]
//
// sample/ is private: it is only read here. Only timings, sizes and counts are printed, and
// the saved catalogue passes to the second process through a pipe, never a file.

import { existsSync, readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { initSync, Core } from "../pkg/iptviewer_core_wasm.js";
import { handle } from "../worker.ts";

const ROOT = fileURLToPath(new URL("../../../", import.meta.url));
const startup = process.argv.includes("--startup");
const folder = process.argv.slice(2).find((a) => !a.startsWith("--")) || "";
const SAMPLE = ROOT + "sample/" + (folder ? folder.replace(/\/?$/, "/") : "");
if (!existsSync(SAMPLE + "get_vod_streams.json")) {
  console.log(`SKIPPED: sample/${folder} not present`);
  process.exit(0);
}
initSync({ module: readFileSync(new URL("../pkg/iptviewer_core_wasm_bg.wasm", import.meta.url)) });
const core = new Core();

const call = (method, ...args) => handle(core, method, args);
const mb = (n) => `${(n / 1024 / 1024).toFixed(1)} MB`;
const memory = () => JSON.parse(core.memory_report());
function time(what, f) {
  const before = memory().grows;
  const t = performance.now();
  const r = f();
  const ms = performance.now() - t;
  const m = memory();
  console.log(`${ms.toFixed(1).padStart(8)} ms  ${what.padEnd(46)} memory ${m.mb.toFixed(0).padStart(4)} MB, grew ${m.grows - before}x`);
  if (r && r.err) throw new Error(`${what}: ${r.err.kind}`);
  return r;
}

const ACTIONS = ["get_live_categories", "get_live_streams", "get_vod_categories", "get_vod_streams", "get_series_categories", "get_series"];
function sync() {
  let textBytes = 0;
  for (const a of ACTIONS) {
    const text = readFileSync(SAMPLE + `${a}.json`, "utf8");
    textBytes += Buffer.byteLength(text);
    time(`read ${a}`, () => call("readList", a, text));
  }
  const sum = time("build the catalogue", () => call("buildCatalogue", 0)).ok;
  const saved = time("save the catalogue (to bytes)", () => call("saveCatalogue")).ok;
  return { textBytes, sum, saved };
}

if (!startup) {
  console.log("1. First sync, on a fresh brain");
  const { textBytes, sum, saved } = sync();
  console.log(`   lists ${mb(textBytes)} of text; ${sum.channels} channels, ${sum.movies} movies, ${sum.series} series; saved catalogue ${mb(saved.length)}`);
  console.log("");
  const child = spawnSync(process.execPath, [fileURLToPath(import.meta.url), folder, "--startup"], { input: Buffer.from(saved), stdio: ["pipe", "inherit", "inherit"], maxBuffer: 1 << 30 });
  process.exit(child.status ?? 1);
}

console.log("2. Start-up, in a fresh brain");
const saved = new Uint8Array(readFileSync(0));
time("load the catalogue (Home can show after this)", () => call("loadCatalogue", saved));
time("Home", () => call("home", 20513));
time("Movies: page 1 of 40", () => call("titles", "movies", {}, 0, 40));
time("Movies: page 2 of 40 (same list, kept)", () => call("titles", "movies", {}, 40, 40));
time("Movies, Language = Arabic: page 1", () => call("titles", "movies", { Language: "Arabic" }, 0, 40));
time("Movies, Language = Arabic: page 2", () => call("titles", "movies", { Language: "Arabic" }, 40, 40));
time("Movies: the filters worth offering", () => call("filters", "movies", {}));
time("Movies: Year values with Language = Arabic", () => call("filterValues", "movies", "Year", { Language: "Arabic" }));
time("Live TV: categories", () => call("liveCategories", {}));
time("Live TV: All, first 100 channels", () => call("channels", "All", {}, 0, 100));
time("a movie's detail page", () => call("detail", "m0"));
time("search index (made when idle, or at 1st search)", () => call("warmSearch"));

const cases = JSON.parse(readFileSync(ROOT + "shared/search-cases.json", "utf8")).cases;
const searches = [];
for (const c of cases) {
  const t = performance.now();
  call("search", c.query);
  searches.push([c.query, performance.now() - t]);
}
const ms = searches.map((s) => s[1]).sort((a, b) => a - b);
console.log(`   search, ${searches.length} queries: median ${ms[Math.floor(ms.length / 2)].toFixed(1)} ms, slowest ${ms[ms.length - 1].toFixed(1)} ms`);
console.log("");
console.log("3. The daily sync, on top of the loaded catalogue");
sync();
console.log(`   brain memory at the end: ${memory().mb.toFixed(0)} MB (WebAssembly memory never shrinks)`);
