// Nothing in samsung/ui may call the TV, the network, storage or WebAssembly directly:
// those go through the brain and platform handed to startUi(). Run: node forbidden.mjs
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../../', import.meta.url));
const words = [/\btizen\b/, /\bwebapis\b/, /\bfetch\s*\(/, /\bXMLHttpRequest\b/, /\bindexedDB\b/i, /\bWebAssembly\b/, /\blocalStorage\b/, /\bsessionStorage\b/];
const skip = new Set(['dev']); // the test pages themselves
let bad = 0, files = 0;
(function walk(dir) {
  for (const n of readdirSync(dir)) {
    const p = join(dir, n);
    if (statSync(p).isDirectory()) { if (!skip.has(n)) walk(p); continue; }
    if (!/\.(ts|js|mjs)$/.test(n)) continue;
    files++;
    readFileSync(p, 'utf8').split(/\r?\n/).forEach((line, i) => {
      const code = line.replace(/\/\/.*$/, '');
      for (const w of words) if (w.test(code)) { bad++; console.log(`${relative(root, p)}:${i + 1}  ${line.trim()}`); }
    });
  }
})(root);
console.log(bad ? `${bad} forbidden use(s) in ${files} files` : `no forbidden uses in ${files} files`);
process.exit(bad ? 1 : 0);
