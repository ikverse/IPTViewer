// The 2020-TV check: fails when the code or CSS uses a web feature that Chromium 69 lacks.
// Chromium 69 is the web engine of 2020 Samsung TVs (Tizen 5.5), the oldest TVs this app supports.
//
// What it covers: JavaScript built-ins and DOM calls newer than Chromium 69, module workers,
// and CSS properties, values and selectors newer than Chromium 69. Language syntax (?. ?? class
// fields ...) is not checked here: esbuild rewrites it for Chromium 69 and fails on what it cannot.
// Type checking (tsconfig.json, ES2018 libraries) catches newer built-ins a second time.
//
// It reads the source folders (TypeScript, JavaScript, CSS), skipping type files, tests,
// node_modules and dist. A line that really is fine (a false alarm) can end with the comment
// `2020-ok` and a reason, for example:  x.at(1) // 2020-ok: our own class, not Array.at
//
// Usage: node build/check-2020.mjs [folder or file ...]   (default: the samsung source folders)

import { readdirSync, readFileSync, statSync, existsSync } from "node:fs";
import { join, relative, extname, resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const DEFAULT_FOLDERS = ["platform", "ui", "app", "speedtest", "contract", "core-wasm/pkg"];
const SKIP_DIRS = new Set(["node_modules", "dist", "tests", "test", "target", ".git"]);

// [pattern, what it is, first Chrome version that has it]
const JS_RULES = [
  [/\bglobalThis\b/, "globalThis", 71],
  [/\bObject\.fromEntries\b/, "Object.fromEntries", 73],
  [/\bObject\.hasOwn\b/, "Object.hasOwn", 93],
  [/\bObject\.groupBy\b|\bMap\.groupBy\b/, "groupBy", 117],
  [/\.matchAll\s*\(/, "String.matchAll", 73],
  [/\.replaceAll\s*\(/, "String.replaceAll", 85],
  [/\.at\s*\(/, "Array/String .at()", 92],
  [/\.findLast(Index)?\s*\(/, "findLast / findLastIndex", 97],
  [/\.(toSorted|toReversed|toSpliced)\s*\(/, "toSorted / toReversed / toSpliced", 110],
  [/\bArray\.fromAsync\b/, "Array.fromAsync", 121],
  [/\bPromise\.allSettled\b/, "Promise.allSettled", 76],
  [/\bPromise\.any\b/, "Promise.any", 85],
  [/\bPromise\.withResolvers\b/, "Promise.withResolvers", 119],
  [/\bAggregateError\b/, "AggregateError", 85],
  [/\bstructuredClone\b/, "structuredClone", 98],
  [/\bqueueMicrotask\b/, "queueMicrotask", 71],
  [/\bWeakRef\b|\bFinalizationRegistry\b/, "WeakRef / FinalizationRegistry", 84],
  [/\bIntl\.RelativeTimeFormat\b/, "Intl.RelativeTimeFormat", 71],
  [/\bIntl\.ListFormat\b/, "Intl.ListFormat", 72],
  [/\bIntl\.DisplayNames\b/, "Intl.DisplayNames", 81],
  [/\bIntl\.Segmenter\b/, "Intl.Segmenter", 87],
  [/\bAbortSignal\.(timeout|any)\b/, "AbortSignal.timeout / any", 103],
  [/\.replaceChildren\s*\(/, "replaceChildren", 86],
  [/\.description\b(?=.*\bSymbol\b)/, "Symbol.description", 70],
  [/\bSharedArrayBuffer\b|\bAtomics\.waitAsync\b/, "SharedArrayBuffer (off on TVs)", 999],
  [/new\s+Worker\s*\([^)]*type\s*:\s*["']module["']/, "module Web Worker", 80, "raw"],
  [/\.showPicker\s*\(|\.showOpenFilePicker\b|\.showSaveFilePicker\b/, "file / picker APIs", 86],
  [/\bnavigator\.userAgentData\b/, "navigator.userAgentData", 90],
  [/\bscheduler\.(postTask|yield)\b/, "scheduler.postTask", 94],
  [/\.(requestVideoFrameCallback)\s*\(/, "requestVideoFrameCallback", 83],
  [/\bcrypto\.randomUUID\b/, "crypto.randomUUID", 92],
  [/\bString\.prototype\.at\b|\bArray\.prototype\.at\b/, ".at()", 92],
];

const CSS_RULES = [
  [/(^|[;{\s])aspect-ratio\s*:/, "aspect-ratio", 88],
  [/(^|[;{\s])inset\s*:/, "inset (write top/right/bottom/left)", 87],
  [/(^|[;{\s])(margin|padding|inset)-(inline|block)\s*:/, "margin/padding-inline or -block shorthand", 87],
  [/(^|[;{\s])inset-(inline|block)(-start|-end)?\s*:/, "inset-inline / inset-block", 87],
  [/:is\(|:where\(/, ":is() / :where()", 88],
  [/:has\(/, ":has()", 105],
  [/:focus-visible\b/, ":focus-visible", 86],
  [/:not\([^)]*,/, ":not() with a list", 88],
  [/(^|[;{\s])(-webkit-)?backdrop-filter\s*:/, "backdrop-filter", 76],
  [/\b(clamp|min|max)\(/, "clamp() / min() / max()", 79],
  [/\bcolor-mix\(|\b(ok)?lch\(|\b(ok)?lab\(|\bhwb\(/, "new colour functions", 101],
  [/@layer\b|@container\b|@property\b|\bcontainer-type\s*:/, "@layer / @container / @property", 99],
  [/@supports\s+selector\(/, "@supports selector()", 83],
  [/(^|[;{\s])content-visibility\s*:/, "content-visibility", 85],
  [/(^|[;{\s])accent-color\s*:/, "accent-color", 93],
  [/(^|[;{\s])(translate|rotate|scale)\s*:/, "translate / rotate / scale properties (use transform)", 104],
  [/\d(dvh|svh|lvh|dvw|svw|lvw|cqw|cqh|cqi|cqb)\b/, "dvh / svh / container units", 108],
  [/(^|[;{\s])text-underline-offset\s*:|text-decoration-thickness\s*:/, "text-underline-offset / thickness", 87],
  [/(^|[;{\s])overflow\s*:\s*clip\b|overflow-clip-margin/, "overflow: clip", 90],
  [/(^|[;{\s])text-wrap\s*:/, "text-wrap", 114],
  [/(^|[;{\s])scrollbar-gutter\s*:/, "scrollbar-gutter", 94],
];

const files = [];
const targets = process.argv.slice(2);
const roots = targets.length ? targets.map((t) => resolve(t)) : DEFAULT_FOLDERS.map((f) => join(ROOT, f));
for (const r of roots) if (existsSync(r)) walk(r);

function walk(path) {
  const st = statSync(path);
  if (st.isDirectory()) {
    for (const name of readdirSync(path)) {
      if (SKIP_DIRS.has(name)) continue;
      walk(join(path, name));
    }
    return;
  }
  if (path.endsWith(".d.ts") || /\.test\.[jt]s$/.test(path)) return;
  const ext = extname(path);
  if ([".ts", ".js", ".mjs", ".css"].includes(ext)) files.push(path);
}

const problems = [];
for (const file of files) {
  const isCss = file.endsWith(".css");
  const rules = isCss ? CSS_RULES : JS_RULES;
  const text = readFileSync(file, "utf8");
  const lines = stripComments(text, isCss).split(/\r?\n/);
  const rawLines = text.split(/\r?\n/);
  lines.forEach((line, i) => {
    if (/2020-ok/.test(rawLines[i] ?? "")) return;
    for (const [re, what, chrome, raw] of rules) {
      // Rules marked "raw" look inside quoted text too (the module worker's "module" is a string).
      if (re.test(raw === "raw" ? rawLines[i] : line)) problems.push({ file, line: i + 1, what, chrome, text: rawLines[i].trim() });
    }
  });
  if (isCss) checkFlexGap(file, text, rawLines, problems);
}

// `gap` works in grid layouts on Chromium 69 but not in flex layouts (Chrome 84).
function checkFlexGap(file, text, rawLines, out) {
  const clean = stripComments(text, true);
  const re = /([^{}]*)\{([^{}]*)\}/g;
  let m;
  while ((m = re.exec(clean))) {
    const body = m[2];
    if (!/display\s*:\s*(inline-)?flex\b/.test(body)) continue;
    if (!/(^|[;\s])(row-|column-)?gap\s*:/.test(body)) continue;
    const line = clean.slice(0, m.index + m[1].length).split(/\r?\n/).length;
    if (/2020-ok/.test(rawLines[line - 1] ?? "")) continue;
    out.push({ file, line, what: "gap in a flex layout (use margins)", chrome: 84, text: m[1].trim() });
  }
}

// Blanks out comments and string contents but keeps line breaks, so line numbers stay right.
function stripComments(text, isCss) {
  let out = "";
  let i = 0;
  while (i < text.length) {
    const c = text[i], n = text[i + 1];
    if (c === "/" && n === "*") {
      const end = text.indexOf("*/", i + 2);
      const stop = end < 0 ? text.length : end + 2;
      out += text.slice(i, stop).replace(/[^\n]/g, " ");
      i = stop;
    } else if (!isCss && c === "/" && n === "/") {
      const end = text.indexOf("\n", i);
      const stop = end < 0 ? text.length : end;
      out += " ".repeat(stop - i);
      i = stop;
    } else if (c === '"' || c === "'" || c === "`") {
      // Keep the quotes, blank the contents (a word inside a string is not a feature in use).
      // Template literals keep their ${...} parts as code.
      out += c;
      i++;
      while (i < text.length && text[i] !== c) {
        if (text[i] === "\\") { out += "  "; i += 2; continue; }
        if (c === "`" && text[i] === "$" && text[i + 1] === "{") {
          let depth = 1; out += "${"; i += 2;
          while (i < text.length && depth > 0) {
            if (text[i] === "{") depth++;
            else if (text[i] === "}") depth--;
            if (depth > 0) out += text[i];
            i++;
          }
          out += "}";
          continue;
        }
        out += text[i] === "\n" ? "\n" : " ";
        i++;
      }
      if (i < text.length) { out += c; i++; }
    } else {
      out += c;
      i++;
    }
  }
  return out;
}

if (problems.length) {
  console.error(`2020-TV check FAILED: ${problems.length} use(s) of features Chromium 69 (2020 Samsung TVs) lacks.\n`);
  for (const p of problems) {
    const since = p.chrome >= 999 ? "not available on the TV" : `needs Chrome ${p.chrome}`;
    console.error(`  ${relative(ROOT, p.file)}:${p.line}  ${p.what} (${since})\n      ${p.text.slice(0, 140)}`);
  }
  console.error("\nRewrite these, or end the line with a `2020-ok: reason` comment if it is a false alarm.");
  process.exit(1);
}
console.log(`2020-TV check passed: ${files.length} file(s) checked for Chromium 69.`);
