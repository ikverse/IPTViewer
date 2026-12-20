// Screenshots of the approved mockup, one per screen and state, for side-by-side comparison
// with the Slint screens. Headless Edge, nothing shown on screen.
//   1. serve the mockup folder:  python -m http.server 8765 --bind 127.0.0.1   (run inside mockup/)
//   2. node tools/mockup-shots.js            (run inside pc/crates/ui)
// Images go to compare/mockup/<name>.png. The names match the ones examples/shoot.rs writes.
const { spawn } = require('child_process'); const fs = require('fs'); const path = require('path');
const root = path.join(__dirname, '..'), out = path.join(root, 'compare', 'mockup'), port = 9341, base = 'http://127.0.0.1:8765/';
fs.mkdirSync(out, { recursive: true });
const profile = path.join(root, '..', '..', 'target', 'edgeprofile');   // pc/target, the shared build folder
const edge = spawn('C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', ['--headless=new', '--remote-debugging-port=' + port, '--user-data-dir=' + profile, '--no-first-run', '--window-size=1920,1080', 'about:blank'], { stdio: 'ignore' });
// Always close Edge, also when the run stops early (error, Ctrl+C): a left-over Edge keeps running
// and keeps its profile folder locked. The msedge.exe started above is only a launcher that exits at
// once, so close every Edge process started with this script's own profile folder (never other Edge windows).
let edgeClosed = false;
const closeEdge = () => { if (edgeClosed) return; edgeClosed = true; try { require('child_process').spawnSync('powershell', ['-NoProfile', '-Command', "Get-CimInstance Win32_Process -Filter \"Name='msedge.exe'\" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($env:EDGE_PROFILE) } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }"], { stdio: 'ignore', env: { ...process.env, EDGE_PROFILE: profile } }); } catch (e) {} };
process.on('exit', closeEdge); process.on('SIGINT', () => process.exit(130)); process.on('SIGTERM', () => process.exit(143));
const sleep = ms => new Promise(r => setTimeout(r, ms));
(async () => {
  let targets; for (let i = 0; i < 60; i++) { try { targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json(); break; } catch (e) { await sleep(250); } }
  const ws = new WebSocket(targets.find(t => t.type === 'page').webSocketDebuggerUrl); await new Promise(r => ws.onopen = r);
  let id = 0; const pend = {}; const errs = [];
  ws.onmessage = m => { const d = JSON.parse(m.data); if (d.id && pend[d.id]) { pend[d.id](d); delete pend[d.id]; } if (d.method === 'Runtime.exceptionThrown') errs.push(d.params.exceptionDetails.text); };
  const send = (method, params = {}) => new Promise(r => { pend[++id] = r; ws.send(JSON.stringify({ id, method, params })); });
  const VK = { ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Enter: 13, Escape: 27, Backspace: 8 };
  const key = async (k, n = 1) => { for (let i = 0; i < n; i++) { const p = { key: k, code: k, windowsVirtualKeyCode: VK[k] || k.toUpperCase().charCodeAt(0), text: k.length === 1 ? k : (k === 'Enter' ? '\r' : undefined) }; await send('Input.dispatchKeyEvent', { type: k.length === 1 || k === 'Enter' ? 'keyDown' : 'rawKeyDown', ...p }); await send('Input.dispatchKeyEvent', { type: 'keyUp', ...p }); await sleep(40); } };
  const type = async s => { for (const c of s) await key(c); };
  const ev = async e => { const r = await send('Runtime.evaluate', { expression: e, returnByValue: true, awaitPromise: true }); if (r.result.exceptionDetails) console.log('EVAL ERROR', e, JSON.stringify(r.result.exceptionDetails).slice(0, 300)); return r.result.result && r.result.result.value; };
  const foc = () => ev('document.activeElement && (document.activeElement.dataset.act || document.activeElement.id || document.activeElement.tagName)');
  const shot = async name => { await sleep(300); const r = await send('Page.captureScreenshot', { format: 'png' }); fs.writeFileSync(path.join(out, name + '.png'), Buffer.from(r.result.data, 'base64')); console.log('shot', name, '| focus:', await foc()); };
  const open = async () => { await send('Emulation.setDeviceMetricsOverride', { width: 1920, height: 1080, deviceScaleFactor: 1, mobile: false }); await send('Page.navigate', { url: base + 'index.html' }); await sleep(1500); await ev('document.fonts.ready.then(()=>1)'); };
  const act = a => ev(`window.MOCK.act(${JSON.stringify(a)})`);
  await send('Page.enable'); await send('Runtime.enable');
  await open(); await ev('localStorage.clear()'); await open(); await sleep(800);

  await shot('01-home');
  await key('ArrowDown', 3); await shot('02-home-scrolled');
  await act('go:live'); await sleep(200); await key('ArrowDown', 2); await shot('03-live');
  await key('ArrowRight'); await shot('04-live-star');
  await act('fopen:live:Country'); await sleep(200); await shot('05-live-filter-panel'); await key('Escape');
  await act('go:guide'); await sleep(200); await shot('06-guide');
  await key('ArrowDown'); await key('ArrowRight'); await shot('07-guide-moved');
  await act('go:movies'); await sleep(200); await shot('08-movies');
  await key('ArrowDown'); await key('ArrowUp'); const f = await ev('document.querySelector(".filters .tab").dataset.act'); await act(f); await sleep(400); await shot('09-movies-filter-open');
  await key('ArrowRight', 2); await key('Enter'); await sleep(200); await shot('10-movies-filtered');
  await act('fclear:movies'); await act('go:series'); await sleep(200); await key('ArrowDown', 2); await shot('11-series');
  const m = await ev('document.querySelector(\'[data-act^="detail:m"]\') ? 1 : 0'); await act('go:movies'); const mid = await ev('document.querySelector(\'[data-act^="detail:m"]\').dataset.act'); await act(mid); await sleep(300); await shot('12-movie-detail');
  await act('go:home'); const sid = await ev('(document.querySelector(\'.tile.poster[data-act^="detail:s"]\')).dataset.act'); await act(sid); await sleep(300); await shot('13-series-detail');
  await key('ArrowRight', 2); await key('ArrowDown', 2); await shot('14-series-detail-episodes');
  await act('go:search'); await sleep(300); await shot('15-search-empty');
  await type('bein 1'); await sleep(200); await shot('16-search-results');
  await act('key:clear'); await act('kb:ar'); await sleep(200); await shot('17-search-arabic-keys');
  await act('kb:en'); await act('go:home');
  await act(mid.replace('detail:', 'play:')); await sleep(600); await shot('18-player-movie');
  await act('pl:panel:tracks'); await sleep(200); await shot('19-player-tracks'); await key('Escape');
  await act('pl:panel:keys'); await sleep(200); await shot('20-player-shortcuts'); await key('Escape'); await key('Escape');
  const st = await ev('window.MOCK.stations[0].id'); await act('play:' + st); await sleep(400); await shot('21-player-live');
  await act('pl:panel:channels'); await sleep(200); await shot('22-player-channels'); await key('Escape'); await key('Escape');
  await act('demoerror'); await sleep(300); await shot('23-player-error'); await key('Escape');
  await act('go:home'); await sleep(200); await act('menu'); await sleep(200); await shot('24-profile-menu'); await key('Escape');
  await act('go:mylist'); await sleep(200); await shot('25-my-list');
  await act('go:settings'); await sleep(200); await shot('26-settings');
  await act('offline'); await act('go:movies'); await sleep(300); await shot('27-offline'); await act('offline');
  await act('signout'); await sleep(300); await shot('28-sign-in');
  await type('http://my.tv:8080'); await key('Enter'); await type('demo'); await key('Enter'); await type('made-up'); await shot('29-sign-in-typed');
  await act('go:sync'); await sleep(900); await shot('30-sync');
  await act('go:expired'); await sleep(200); await shot('31-expired');
  console.log('page errors:', errs.length ? errs : 'none');
  ws.close(); closeEdge();
})().catch(e => { console.error(e); closeEdge(); process.exit(1); });
