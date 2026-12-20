// Runs shared/search-cases.json against the WebAssembly build under Node, the same way the
// Rust check does (core/tests/search_cases.rs), on the provider lists saved in sample/.
// Usage (after `node build.mjs`): node tests/search-cases.mjs
//
// sample/ is private: it is only read here. Nothing from it is written anywhere, and only
// the shared file's own queries, tags and group names are printed.

import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { makeBrain } from "./harness.mjs";

const ROOT = fileURLToPath(new URL("../../../", import.meta.url));
const cases = JSON.parse(readFileSync(ROOT + "shared/search-cases.json", "utf8"));
const SAMPLE = ROOT + "sample/";
if (!existsSync(SAMPLE + "get_vod_streams.json")) {
  console.log(`SKIPPED: sample/ not present (${cases.cases.length} cases not run)`);
  process.exit(0);
}

const { brain } = makeBrain();
const ACTIONS = ["get_live_categories", "get_live_streams", "get_vod_categories", "get_vod_streams", "get_series_categories", "get_series"];
for (const a of ACTIONS) await brain.readList(a, readFileSync(SAMPLE + `${a}.json`, "utf8"));
await brain.buildCatalogue(0);

// the cases' favourite channels, given as a saved library (its channel keys)
const library = {
  format: "IPTViewer library",
  version: 1,
  library: { favourites: cases.favouriteChannelKeys.map((key, i) => ({ kind: "channel", key, at: i + 1 })) },
  settings: [],
};
await brain.loadLibrary(new TextEncoder().encode(JSON.stringify(library)));
const favs = await brain.favouriteChannels();
if (favs.length !== cases.favouriteChannelKeys.length) console.log(`note: ${favs.length} of ${cases.favouriteChannelKeys.length} favourite channels are in these lists`);

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const failed = [];
for (const c of cases.cases) {
  const r = await brain.search(c.query);
  const groups = [["channels", r.channels], ["movies", r.movies], ["series", r.series]];
  const nonEmpty = groups.filter((g) => g[1].length > 0).map((g) => g[0]);
  const top = nonEmpty[0] ?? null;
  const topName = top === "channels" ? r.channels[0].name : top ? r[top][0].title : null;
  // the kind a query names ("Movies") is one of its tags
  let ok = same(r.tags, c.tags) && (c.kind == null || r.tags.includes(c.kind)) && top === c.topGroup && same(nonEmpty, c.nonEmpty);
  if (c.topName) ok = ok && topName === c.topName;
  console.log(`${ok ? "ok  " : "FAIL"} ${JSON.stringify(c.query)}: tags ${JSON.stringify(r.tags)} top ${top} groups ${JSON.stringify(nonEmpty)}`);
  if (!ok) failed.push(c.query);
}
if (failed.length) {
  console.error(`failed cases: ${JSON.stringify(failed)}`);
  process.exit(1);
}
console.log(`search cases: all ${cases.cases.length} passed on the WebAssembly build`);
