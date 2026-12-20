// A small local server for trying the TV screens in a PC browser before Session B's build
// exists. It serves samsung/ui/ and hands out each .ts file with its type notes removed by
// Node's own built-in stripper (no download). The fonts are read from the PC app's folder.
//
//   node samsung/ui/dev/serve.mjs            then open http://127.0.0.1:8766/dev/
//
// Only plain, erasable TypeScript is used in samsung/ui/ (no enums, namespaces or parameter
// properties), so the same files also build with esbuild.
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { stripTypeScriptTypes } from 'node:module';
import { fileURLToPath } from 'node:url';

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const fonts = path.resolve(ui, '../../pc/crates/ui/fonts');
const port = Number(process.env.PORT || 8766);
const types = { '.html': 'text/html', '.css': 'text/css', '.js': 'text/javascript', '.mjs': 'text/javascript', '.ts': 'text/javascript', '.ttf': 'font/ttf', '.png': 'image/png', '.svg': 'image/svg+xml', '.json': 'application/json' };

http.createServer((req, res) => {
  const url = decodeURIComponent(req.url.split('?')[0]);
  let file = url.startsWith('/fonts/') ? path.join(fonts, url.slice(7)) : path.join(ui, url);
  if (url.endsWith('/')) file = path.join(file, 'index.html');
  const root = url.startsWith('/fonts/') ? fonts : ui;
  if (!file.startsWith(root)) { res.writeHead(403).end(); return; }
  fs.readFile(file, (err, data) => {
    if (err) { res.writeHead(404).end('not found'); return; }
    const ext = path.extname(file);
    let body = data;
    if (ext === '.ts') {
      try { body = stripTypeScriptTypes(data.toString('utf8'), { mode: 'strip' }); }
      catch (e) { res.writeHead(500).end(String(e)); console.error(file, e.message); return; }
    }
    res.writeHead(200, { 'content-type': (types[ext] || 'application/octet-stream') + (ext === '.ts' || ext === '.css' || ext === '.html' ? '; charset=utf-8' : ''), 'cache-control': 'no-store' });
    res.end(body);
  });
}).listen(port, '127.0.0.1', () => console.log(`TV screens on http://127.0.0.1:${port}/dev/`));
