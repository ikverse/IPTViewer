// Builds the TV app into samsung/dist/: the TypeScript bundled by esbuild for Chromium 69
// (2020 Samsung TVs), the CSS, fonts and pictures it imports, config.xml and the app icon.
// `npm run build` runs the 2020-TV check (build/check-2020.mjs) first.
//
// Private data guard: nothing from sample/ or the mockup's data may reach dist/. After building,
// every file in dist/ is compared with those files, and searched for the web addresses they
// contain; the build fails if any is found. Those addresses are read here and never printed.

import { build } from "esbuild";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const SAMSUNG = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const PROJECT = resolve(SAMSUNG, "..");
const DIST = join(SAMSUNG, "dist");
const TARGET = ["chrome69"];

// What gets bundled, when it exists. Each entry imports its own CSS; esbuild writes it next to it.
// app/main.ts is the joined app (round 3); core-wasm/worker.ts is the brain's Web Worker.
const ENTRIES = [
  { in: "app/main.ts", out: "app" },
  { in: "core-wasm/worker.ts", out: "brain-worker" },
];

// First the brain's WebAssembly, with Session A's own build (Rust, wasm-bindgen, its
// first-version-WebAssembly check). `node build/build.mjs --no-wasm` skips it and uses
// what core-wasm/pkg/ already holds, for quick builds of the screens.
const wasmBuild = join(SAMSUNG, "core-wasm", "build.mjs");
if (existsSync(wasmBuild) && !process.argv.includes("--no-wasm")) {
  console.log("Building the brain (core-wasm/build.mjs)...");
  const r = spawnSync(process.execPath, [wasmBuild], { cwd: dirname(wasmBuild), stdio: "inherit" });
  if (r.status !== 0) {
    console.error("Build FAILED: the brain's WebAssembly build failed (see above).");
    process.exit(1);
  }
}

rmSync(DIST, { recursive: true, force: true });
mkdirSync(DIST, { recursive: true });

const present = ENTRIES.filter((e) => existsSync(join(SAMSUNG, e.in)));
if (present.length) {
  await build({
    absWorkingDir: SAMSUNG,
    entryPoints: present.map((e) => ({ in: e.in, out: e.out })),
    outdir: DIST,
    bundle: true,
    format: "iife",
    target: TARGET,
    minify: true,
    sourcemap: false,
    legalComments: "none",
    charset: "utf8",
    logLevel: "warning",
    loader: { ".woff2": "file", ".woff": "file", ".ttf": "file", ".png": "file", ".jpg": "file", ".svg": "file", ".wasm": "file" },
    assetNames: "assets/[name]-[hash]",
  });
} else {
  console.log("No app entry yet (app/main.ts): building config.xml, icon and page only.");
}

// The brain's WebAssembly from Session A's build, when it exists.
const wasmDir = join(SAMSUNG, "core-wasm", "pkg");
if (existsSync(wasmDir)) {
  for (const name of readdirSync(wasmDir)) {
    if (name.endsWith(".wasm")) copyFileSync(join(wasmDir, name), join(DIST, name));
  }
}

// The screens' styles and their fonts, at the same places relative to each other as in the
// source (ui/styles/app.css loads ../fonts/...). The fonts come from the PC app, with their
// free-use licences (SIL Open Font License).
const uiCss = join(SAMSUNG, "ui", "styles", "app.css");
if (existsSync(uiCss)) {
  mkdirSync(join(DIST, "styles"), { recursive: true });
  copyFileSync(uiCss, join(DIST, "styles", "app.css"));
}
const fontsDir = join(PROJECT, "pc", "crates", "ui", "fonts");
if (existsSync(fontsDir)) {
  mkdirSync(join(DIST, "fonts"), { recursive: true });
  for (const name of readdirSync(fontsDir)) {
    if (/\.(ttf|otf|woff2?|txt)$/i.test(name)) copyFileSync(join(fontsDir, name), join(DIST, "fonts", name));
  }
}

// The page the TV opens (config.xml: content src="index.html").
const appHtml = join(SAMSUNG, "app", "index.html");
if (existsSync(appHtml)) {
  copyFileSync(appHtml, join(DIST, "index.html"));
} else {
  const css =
    (existsSync(join(DIST, "styles", "app.css")) ? '\n  <link rel="stylesheet" href="styles/app.css">' : "") +
    (existsSync(join(DIST, "app.css")) ? '\n  <link rel="stylesheet" href="app.css">' : "");
  const js = existsSync(join(DIST, "app.js")) ? '\n  <script src="app.js" defer></script>' : "";
  writeFileSync(
    join(DIST, "index.html"),
    `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=1920, height=1080">
  <title>IPTViewer</title>
  <script src="$WEBAPIS/webapis/webapis.js"></script>${css}${js}
</head>
<body></body>
</html>
`,
  );
}

copyFileSync(join(SAMSUNG, "config.xml"), join(DIST, "config.xml"));
copyFileSync(join(PROJECT, "brand", "icon.png"), join(DIST, "icon.png"));

checkNoPrivateData();

const files = listFiles(DIST);
const bytes = files.reduce((sum, f) => sum + statSync(f).size, 0);
console.log(`Built dist/: ${files.length} file(s), ${(bytes / 1024).toFixed(0)} KB.`);

function listFiles(dir) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) out.push(...listFiles(p));
    else out.push(p);
  }
  return out;
}

function checkNoPrivateData() {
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
      found.push(`${relative(SAMSUNG, f)} is a copy of a private file`);
      continue;
    }
    if (/\.(png|jpg|wasm|woff2?|ttf)$/i.test(f)) continue;
    const text = readFileSync(f, "utf8").toLowerCase();
    let n = 0;
    for (const h of hosts) if (text.includes(h)) n++;
    if (n) found.push(`${relative(SAMSUNG, f)} contains ${n} web address(es) from the mockup's private data`);
  }
  if (found.length) {
    console.error("Build FAILED: private data in dist/ (sample/ or the mockup's data):");
    for (const line of found) console.error("  " + line);
    rmSync(DIST, { recursive: true, force: true });
    process.exit(1);
  }
}
