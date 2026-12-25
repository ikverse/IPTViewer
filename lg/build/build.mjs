// Builds the LG TV app into lg/dist/: the Samsung app's screens, joined app and brain worker
// with LG's TV parts (lg/app/main.ts, lg/platform), bundled by esbuild for Chromium 68 (2020
// LG TVs, webOS 5), the CSS and fonts, appinfo.json and the two app icons.
// `npm run build` runs the LG check (build/check-lg.mjs) first.
//
// esbuild and the brain's WebAssembly are the Samsung folder's: run `npm install` there once.
// `node build/build.mjs --no-wasm` uses the brain samsung/core-wasm/pkg/ already holds.
//
// Private data guard: nothing from sample/ or the mockup's data may reach dist/ (the same
// guard as the Samsung build, samsung/build/private-data.mjs).

import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { checkNoPrivateData, listFiles } from "../../samsung/build/private-data.mjs";
import { packTitles } from "../../samsung/build/titles.mjs";

const LG = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const PROJECT = resolve(LG, "..");
const SAMSUNG = join(PROJECT, "samsung");
const DIST = join(LG, "dist");
const TARGET = ["chrome68"];

let build;
try {
  ({ build } = createRequire(join(SAMSUNG, "package.json"))("esbuild"));
} catch {
  console.error("Build FAILED: esbuild is not installed. Run `npm install` in samsung/ once.");
  process.exit(1);
}

// First the brain's WebAssembly, with its own build in the Samsung folder (Rust, wasm-bindgen,
// its first-version-WebAssembly check).
const wasmBuild = join(SAMSUNG, "core-wasm", "build.mjs");
if (!process.argv.includes("--no-wasm")) {
  console.log("Building the brain (samsung/core-wasm/build.mjs)...");
  const r = spawnSync(process.execPath, [wasmBuild], { cwd: dirname(wasmBuild), stdio: "inherit" });
  if (r.status !== 0) {
    console.error("Build FAILED: the brain's WebAssembly build failed (see above).");
    process.exit(1);
  }
}
const wasmDir = join(SAMSUNG, "core-wasm", "pkg");
const wasmFiles = existsSync(wasmDir) ? readdirSync(wasmDir).filter((n) => n.endsWith(".wasm")) : [];
if (!wasmFiles.length) {
  console.error("Build FAILED: the brain is not built (samsung/core-wasm/pkg/). Build without --no-wasm.");
  process.exit(1);
}

rmSync(DIST, { recursive: true, force: true });
mkdirSync(DIST, { recursive: true });

// What Settings shows as the version: the package's own.
const { version } = JSON.parse(readFileSync(join(LG, "appinfo.json"), "utf8"));
if (!version) {
  console.error("Build FAILED: appinfo.json has no version.");
  process.exit(1);
}

await build({
  absWorkingDir: PROJECT,
  entryPoints: [
    { in: "lg/app/main.ts", out: "app" },
    { in: "samsung/core-wasm/worker.ts", out: "brain-worker" },
  ],
  outdir: DIST,
  bundle: true,
  format: "iife",
  target: TARGET,
  define: { APP_VERSION: JSON.stringify(version) },
  minify: true,
  sourcemap: false,
  legalComments: "none",
  charset: "utf8",
  logLevel: "warning",
  loader: { ".woff2": "file", ".woff": "file", ".ttf": "file", ".png": "file", ".jpg": "file", ".svg": "file", ".wasm": "file" },
  assetNames: "assets/[name]-[hash]",
});

for (const name of wasmFiles) copyFileSync(join(wasmDir, name), join(DIST, name));

// The screens' styles and their fonts, at the same places relative to each other as in the
// source (samsung/ui/styles/app.css loads ../fonts/...). The fonts come from the PC app, with
// their free-use licences (SIL Open Font License).
mkdirSync(join(DIST, "styles"), { recursive: true });
copyFileSync(join(SAMSUNG, "ui", "styles", "app.css"), join(DIST, "styles", "app.css"));
const fontsDir = join(PROJECT, "pc", "crates", "ui", "fonts");
mkdirSync(join(DIST, "fonts"), { recursive: true });
for (const name of readdirSync(fontsDir)) {
  if (/\.(ttf|otf|woff2?|txt)$/i.test(name)) copyFileSync(join(fontsDir, name), join(DIST, "fonts", name));
}

// The page the TV opens (appinfo.json: "main": "index.html").
const css = '\n  <link rel="stylesheet" href="styles/app.css">' + (existsSync(join(DIST, "app.css")) ? '\n  <link rel="stylesheet" href="app.css">' : "");
writeFileSync(
  join(DIST, "index.html"),
  `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=1920, height=1080">
  <title>IPTViewer</title>${css}
  <script src="app.js" defer></script>
</head>
<body></body>
</html>
`,
);

copyFileSync(join(LG, "appinfo.json"), join(DIST, "appinfo.json"));
// LG asks for an 80×80 icon and a 130×130 one; both are made from brand/icon.png (lg/icons).
copyFileSync(join(LG, "icons", "icon.png"), join(DIST, "icon.png"));
copyFileSync(join(LG, "icons", "largeIcon.png"), join(DIST, "largeIcon.png"));
packTitles(DIST, PROJECT);

checkNoPrivateData(DIST, PROJECT, LG);

const files = listFiles(DIST);
const bytes = files.reduce((sum, f) => sum + statSync(f).size, 0);
console.log(`Built dist/: ${files.length} file(s), ${(bytes / 1024).toFixed(0)} KB.`);
