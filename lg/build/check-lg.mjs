// The LG check: fails when the code or CSS uses a web feature that the oldest supported LG TVs
// lack. Those are the 2020 TVs (webOS 5), whose web engine is Chromium 68: one version older
// than the 2020 Samsung TVs' Chromium 69.
//
// It runs in two parts:
//   1. Samsung's 2020-TV check (samsung/build/check-2020.mjs, everything newer than Chromium 69)
//      over the Samsung app's folders and the LG folders;
//   2. the few features Chromium 69 added, which Samsung's check allows and LG's 2020 TVs lack.
// A line that really is fine can end with the comment `2020-ok` and a reason, as in Samsung's check.
//
// Usage: node build/check-lg.mjs

import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, extname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const LG = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const PROJECT = resolve(LG, "..");
const SAMSUNG = join(PROJECT, "samsung");
const FOLDERS = [
  ...["platform", "ui", "app", "contract", "core-wasm/pkg"].map((f) => join(SAMSUNG, f)),
  join(LG, "platform"),
  join(LG, "app"),
];
const SKIP_DIRS = new Set(["node_modules", "dist", "tests", "test", "target", ".git"]);

const first = spawnSync(process.execPath, [join(SAMSUNG, "build", "check-2020.mjs"), ...FOLDERS], { stdio: "inherit" });
if (first.status !== 0) process.exit(1);

// What Chromium 69 added: [pattern, what it is]
const JS_RULES = [
  [/\.flat\s*\(/, "Array.flat"],
  [/\.flatMap\s*\(/, "Array.flatMap"],
  [/\.toggleAttribute\s*\(/, "toggleAttribute"],
  [/\bOffscreenCanvas\b/, "OffscreenCanvas"],
];
const CSS_RULES = [
  [/conic-gradient\(/, "conic-gradient()"],
  [/(^|[;{\s])scroll-(snap|padding|margin)[a-z-]*\s*:/, "scroll snapping"],
  [/(^|[;{\s])(margin|padding|border)-(inline|block)-(start|end)[a-z-]*\s*:/, "margin / padding / border -inline- or -block- sides"],
  [/(^|[;{\s])(min-|max-)?(inline|block)-size\s*:/, "inline-size / block-size"],
];

const files = [];
for (const f of FOLDERS) collect(f);

function collect(path) {
  if (!existsSync(path)) return;
  if (statSync(path).isDirectory()) {
    for (const name of readdirSync(path)) if (!SKIP_DIRS.has(name)) collect(join(path, name));
    return;
  }
  if (path.endsWith(".d.ts") || /\.test\.[jt]s$/.test(path)) return;
  if ([".ts", ".js", ".mjs", ".css"].includes(extname(path))) files.push(path);
}

// Comments are blanked (line breaks kept), so a feature named in a comment is not a use of it.
function withoutComments(text, isCss) {
  let out = text.replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, " "));
  if (!isCss) out = out.replace(/(^|[^:"'`\\])\/\/[^\n]*/g, (m, before) => before + " ".repeat(m.length - before.length));
  return out;
}

const problems = [];
for (const file of files) {
  const isCss = file.endsWith(".css");
  const text = readFileSync(file, "utf8");
  const raw = text.split(/\r?\n/);
  withoutComments(text, isCss).split(/\r?\n/).forEach((line, i) => {
    if (/2020-ok/.test(raw[i] ?? "")) return;
    for (const [re, what] of isCss ? CSS_RULES : JS_RULES) {
      if (re.test(line)) problems.push({ file, line: i + 1, what, text: (raw[i] ?? "").trim() });
    }
  });
}

if (problems.length) {
  console.error(`LG check FAILED: ${problems.length} use(s) of features Chromium 68 (2020 LG TVs) lacks.\n`);
  for (const p of problems) console.error(`  ${relative(PROJECT, p.file)}:${p.line}  ${p.what} (needs Chrome 69)\n      ${p.text.slice(0, 140)}`);
  console.error("\nRewrite these, or end the line with a `2020-ok: reason` comment if it is a false alarm.");
  process.exit(1);
}
console.log(`LG check passed: ${files.length} file(s) checked for Chromium 68.`);
