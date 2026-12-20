// Drives a headless Edge over the DevTools protocol: presses real keys, takes full-size screenshots.
const { spawn } = require('child_process'); const fs = require('fs'); const path = require('path');
const out = path.join(__dirname, 'shots'), port = 9333, base = 'http://127.0.0.1:8765/'   // serve the mockup folder first: python -m http.server 8765 --bind 127.0.0.1;
const edge = spawn('C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', ['--headless=new', '--remote-debugging-port=' + port, '--user-data-dir=' + path.join(__dirname, 'edgeprofile'), '--no-first-run', '--window-size=1920,1080', 'about:blank'], { stdio: 'ignore' });
// Always close Edge, also when the run stops early (error, Ctrl+C): a left-over Edge keeps running
// and keeps its profile folder locked. The msedge.exe started above is only a launcher that exits at
// once, so close every Edge process started with this script's own profile folder (never other Edge windows).
let edgeClosed = false;
const closeEdge = () => { if (edgeClosed) return; edgeClosed = true; try { require('child_process').spawnSync('powershell', ['-NoProfile', '-Command', "Get-CimInstance Win32_Process -Filter \"Name='msedge.exe'\" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($env:EDGE_PROFILE) } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }"], { stdio: 'ignore', env: { ...process.env, EDGE_PROFILE: path.join(__dirname, 'edgeprofile') } }); } catch (e) {} };
process.on('exit', closeEdge); process.on('SIGINT', () => process.exit(130)); process.on('SIGTERM', () => process.exit(143));
const sleep = ms => new Promise(r => setTimeout(r, ms));
(async () => {
  let targets; for (let i = 0; i < 40; i++) { try { targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json(); break; } catch (e) { await sleep(250); } }
  const ws = new WebSocket(targets.find(t => t.type === 'page').webSocketDebuggerUrl); await new Promise(r => ws.onopen = r);
  let id = 0; const pend = {}; ws.onmessage = m => { const d = JSON.parse(m.data); if (d.id && pend[d.id]) { pend[d.id](d); delete pend[d.id]; } };
  const send = (method, params = {}) => new Promise(r => { pend[++id] = r; ws.send(JSON.stringify({ id, method, params })); });
  const VK = { ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Enter: 13, Escape: 27, Backspace: 8 };
  const key = async (k, n = 1) => { for (let i = 0; i < n; i++) { const p = { key: k, code: k, windowsVirtualKeyCode: VK[k] || k.toUpperCase().charCodeAt(0), text: k.length === 1 ? k : (k === 'Enter' ? '\r' : undefined) }; await send('Input.dispatchKeyEvent', { type: k.length === 1 || k === 'Enter' ? 'keyDown' : 'rawKeyDown', ...p }); await send('Input.dispatchKeyEvent', { type: 'keyUp', ...p }); await sleep(40); } };
  const type = async s => { for (const c of s) await key(c); };
  const ev = async e => { const r = await send('Runtime.evaluate', { expression: e, returnByValue: true, awaitPromise: true }); if (r.result.exceptionDetails) console.log('EVAL ERROR', e, JSON.stringify(r.result.exceptionDetails).slice(0, 300)); return r.result.result && r.result.result.value; };
  const shot = async name => { await sleep(250); const r = await send('Page.captureScreenshot', { format: 'png' }); fs.writeFileSync(path.join(out, name + '.png'), Buffer.from(r.result.data, 'base64')); console.log('shot', name, '| focus:', await ev('document.activeElement && (document.activeElement.dataset.act || document.activeElement.id || document.activeElement.tagName)')); };
  const open = async (file, w, h) => { await send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false }); await send('Page.navigate', { url: base + file }); await sleep(1500); await ev('document.fonts.ready.then(()=>1)'); };
  await send('Page.enable'); await send('Runtime.enable');
  const errs = []; const old = ws.onmessage; ws.onmessage = m => { const d = JSON.parse(m.data); if (d.method === 'Runtime.exceptionThrown') errs.push(d.params.exceptionDetails.text + ' ' + JSON.stringify(d.params.exceptionDetails.exception || {}).slice(0, 200)); old(m); };
  const steps = require(process.argv[2]);
  await steps({ open, key, type, ev, shot, sleep, click: async sel => ev(`document.querySelector(${JSON.stringify(sel)}).click()`) });
  console.log('page errors:', errs.length ? errs : 'none');
  ws.close(); closeEdge();
})().catch(e => { console.error(e); closeEdge(); process.exit(1); });
