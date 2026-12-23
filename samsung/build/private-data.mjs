// The private data guard of every TV build (Samsung's build/build.mjs, LG's lg/build/build.mjs):
// nothing from sample/ or the mockup's data may reach a dist/ folder. Every file in dist/ is
// compared with those files, and searched for the web addresses they contain; the build fails
// if any is found. Those addresses are read here and never printed.

import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync, rmSync, statSync } from "node:fs";
import { join, relative } from "node:path";

export function listFiles(dir) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) out.push(...listFiles(p));
    else out.push(p);
  }
  return out;
}

/** Stops the build, and removes `DIST`, if private data is in it. `BASE`: paths are shown from it. */
export function checkNoPrivateData(DIST, PROJECT, BASE) {
  const privateFiles = [];
  const sample = join(PROJECT, "sample");
  if (existsSync(sample)) privateFiles.push(...listFiles(sample));
  for (const f of ["mockup/src/data.js", "mockup/index.html", "mockup/phone.html"]) {
    if (existsSync(join(PROJECT, f))) privateFiles.push(join(PROJECT, f));
  }

  const hash = (p) => createHash("sha256").update(readFileSync(p)).digest("hex");
  const privateHashes = new Set(privateFiles.map(hash));

  // Web addresses' hosts found in the mockup's data (for example the provider's poster server).
  const hosts = new Set();
  const data = join(PROJECT, "mockup", "src", "data.js");
  if (existsSync(data)) {
    for (const m of readFileSync(data, "utf8").matchAll(/https?:\/\/([a-z0-9.-]+)/gi)) {
      const h = m[1].toLowerCase();
      if (h.includes(".") && !h.endsWith("tvmaze.com") && !h.endsWith("wikipedia.org") && !h.endsWith("wikimedia.org")) hosts.add(h);
    }
  }

  const found = [];
  for (const f of listFiles(DIST)) {
    if (privateHashes.has(hash(f))) {
      found.push(`${relative(BASE, f)} is a copy of a private file`);
      continue;
    }
    if (/\.(png|jpg|wasm|woff2?|ttf)$/i.test(f)) continue;
    const text = readFileSync(f, "utf8").toLowerCase();
    let n = 0;
    for (const h of hosts) if (text.includes(h)) n++;
    if (n) found.push(`${relative(BASE, f)} contains ${n} web address(es) from the mockup's private data`);
  }
  if (found.length) {
    console.error("Build FAILED: private data in dist/ (sample/ or the mockup's data):");
    for (const line of found) console.error("  " + line);
    rmSync(DIST, { recursive: true, force: true });
    process.exit(1);
  }
}
