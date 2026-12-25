// The title database (title-database/ in the project folder, made by tools/details-files.rs)
// in both TV builds: `packTitles` puts it into dist/titles/ and says of which day it is, and
// `requireTitles` stops the packaging without it. A build without it looks no titles up.

import { copyFileSync, existsSync, mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const FILES = ["files.json", "wikidata.gz", "tvmaze.gz"];

/** What is wrong with the database, "" when it is fine. */
function problem(from) {
  const make = "Make it first, in core/: cargo run --release --example details-files";
  const missing = FILES.find((n) => !existsSync(join(from, n)));
  return missing ? `title-database/${missing} is missing. ${make}` : "";
}

export function packTitles(DIST, PROJECT) {
  const from = join(PROJECT, "title-database");
  const why = problem(from);
  if (why) console.warn(why);
  if (!existsSync(join(from, FILES[0]))) return;
  // the older of the two files' days
  const made = Object.values(JSON.parse(readFileSync(join(from, FILES[0]), "utf8"))).map((f) => f.made).sort()[0];
  console.log(`Title database made on ${made} (an old one is fine).`);
  mkdirSync(join(DIST, "titles"), { recursive: true });
  for (const n of FILES) if (existsSync(join(from, n))) copyFileSync(join(from, n), join(DIST, "titles", n));
}

export function requireTitles(DIST, PROJECT) {
  const why = problem(join(PROJECT, "title-database")) || (existsSync(join(DIST, "titles", FILES[1])) ? "" : "dist/ was built without the title database.");
  if (!why) return;
  console.error(`Packaging FAILED: ${why}`);
  process.exit(1);
}
