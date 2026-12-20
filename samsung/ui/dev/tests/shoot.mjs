// Walks the TV screens in a hidden (headless) Edge at 1920x1080, pressing real keys, and
// saves screenshots in dev/tests/shots/. Starts its own copy of dev/serve.mjs.
//
//   node samsung/ui/dev/tests/shoot.mjs ./steps-home.mjs
//   SHOOT_SIZE=2580x1080 node … (another screen shape, e.g. a 21:9 monitor; pictures get the size in their name)
//
// A step file exports  async ({ open, key, hold, ev, shot, sleep, check }) => { ... }
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const out = path.join(here, 'shots');
fs.mkdirSync(out, { recursive: true });
const [SW, SH] = (process.env.SHOOT_SIZE || '1920x1080').split('x').map(Number);
const suffix = process.env.SHOOT_SIZE ? '-' + process.env.SHOOT_SIZE : '';
const port = 9334, web = 8767, base = `http://127.0.0.1:${web}/dev/`;
const profile = path.join(os.tmpdir(), 'iptviewer-tv-edge');
const server = spawn(process.execPath, [path.join(here, '..', 'serve.mjs')], { env: { ...process.env, PORT: String(web) }, stdio: ['ignore', 'pipe', 'inherit'] });
const edge = spawn('C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', ['--headless=new', '--remote-debugging-port=' + port, '--user-data-dir=' + profile, '--no-first-run', '--window-size=' + SW + ',' + SH, 'about:blank'], { stdio: 'ignore' });
let closed = false;
const closeAll = () => {
  if (closed) return; closed = true;
  try { server.kill(); } catch (e) {}
  try { spawnSync('powershell', ['-NoProfile', '-Command', "Get-CimInstance Win32_Process -Filter \"Name='msedge.exe'\" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($env:EDGE_PROFILE) } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }"], { stdio: 'ignore', env: { ...process.env, EDGE_PROFILE: profile } }); } catch (e) {}
};
process.on('exit', closeAll); process.on('SIGINT', () => process.exit(130));
const sleep = ms => new Promise(r => setTimeout(r, ms));

let failures = 0;
(async () => {
  let targets;
  for (let i = 0; i < 60; i++) { try { targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json(); break; } catch (e) { await sleep(250); } }
  const ws = new WebSocket(targets.find(t => t.type === 'page').webSocketDebuggerUrl);
  await new Promise(r => ws.onopen = r);
  let id = 0; const pend = {}; const errs = [];
  ws.onmessage = m => {
    const d = JSON.parse(m.data);
    if (d.id && pend[d.id]) { pend[d.id](d); delete pend[d.id]; }
    if (d.method === 'Runtime.exceptionThrown') errs.push(d.params.exceptionDetails.text + ' ' + JSON.stringify(d.params.exceptionDetails.exception || {}).slice(0, 300));
    if (d.method === 'Runtime.consoleAPICalled' && d.params.type === 'error') errs.push('console: ' + d.params.args.map(a => a.value || a.description).join(' ').slice(0, 300));
  };
  const send = (method, params = {}) => new Promise(r => { pend[++id] = r; ws.send(JSON.stringify({ id, method, params })); });
  const VK = { ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Enter: 13, Escape: 27, Backspace: 8, PageUp: 33, PageDown: 34, ' ': 32 };
  const press = async (k, type) => { const p = { key: k, code: k, windowsVirtualKeyCode: VK[k] || k.toUpperCase().charCodeAt(0), text: k.length === 1 ? k : undefined }; await send('Input.dispatchKeyEvent', { type, ...p }); };
  const key = async (k, n = 1) => { for (let i = 0; i < n; i++) { await press(k, k.length === 1 ? 'keyDown' : 'rawKeyDown'); await press(k, 'keyUp'); await sleep(60); } };
  const hold = async (k = 'Enter', ms = 750) => { await press(k, 'rawKeyDown'); await sleep(ms); await press(k, 'keyUp'); await sleep(100); };
  const type = async s => { for (const c of s) { await send('Input.insertText', { text: c }); await sleep(20); } };
  const ev = async e => { const r = await send('Runtime.evaluate', { expression: e, returnByValue: true, awaitPromise: true }); if (r.result.exceptionDetails) errs.push('EVAL ' + e + ' ' + JSON.stringify(r.result.exceptionDetails).slice(0, 300)); return r.result.result && r.result.result.value; };
  const focusName = () => ev(`(() => { const a = document.activeElement; return a ? (a.className + ' | ' + (a.textContent || a.value || '').trim().slice(0, 40)) : 'none'; })()`);
  const shot = async name => { await sleep(350); const r = await send('Page.captureScreenshot', { format: 'png' }); fs.writeFileSync(path.join(out, name + suffix + '.png'), Buffer.from(r.result.data, 'base64')); console.log('shot', name, '| focus:', await focusName()); };
  const check = async (what, expr) => { const v = await ev(expr); if (!v) { failures++; console.log('FAIL', what, '| focus:', await focusName()); } else console.log('ok  ', what); };
  const open = async (q = '') => { await send('Emulation.setDeviceMetricsOverride', { width: SW, height: SH, deviceScaleFactor: 1, mobile: false }); await send('Page.navigate', { url: base + q }); for (let i = 0; i < 40; i++) { await sleep(150); if (await ev('!!window.__ready')) break; } await sleep(400); };
  await send('Page.enable'); await send('Runtime.enable');
  const steps = (await import(pathToFileURL(path.resolve(here, process.argv[2])).href)).default;
  await steps({ open, key, hold, type, ev, shot, sleep, check, focusName, send });
  console.log('page errors:', errs.length ? errs : 'none');
  console.log(failures ? `${failures} check(s) failed` : 'all checks passed');
  ws.close(); closeAll();
  process.exit(failures || errs.length ? 1 : 0);
})().catch(e => { console.error(e); closeAll(); process.exit(1); });
