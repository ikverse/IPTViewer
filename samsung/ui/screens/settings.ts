// Settings, as in the PC app (redesigned 2026-12-22): the categories on the left, the open
// one's panel on the right. Up and Down in the categories open each one, Right or OK goes into
// its panel, Left or Back returns. The TV has no Shortcuts category (there is no keyboard): the
// remote's buttons are listed under About. Clearing asks for a second OK ("Press again to clear").

import { h, txt, empty } from '../components/dom.ts';
import { Layer, bind, engine } from '../focus/engine.ts';
import { FreeZone } from '../focus/zones.ts';
import { toast } from '../components/overlays.ts';
import { brain } from '../services.ts';
import type { SettingsData } from '../services.ts';
import { app } from '../app.ts';
import type { Screen } from '../app.ts';

type Cat = 'account' | 'provider' | 'display' | 'live' | 'playback' | 'library' | 'about';
const CATS: [Cat, string][] = [['account', 'Account'], ['provider', 'Provider'], ['display', 'Display'], ['live', 'Live TV'], ['playback', 'Playback'], ['library', 'Library'], ['about', 'About']];

/** The icons, the same drawings as the PC's settings.slint. */
const ICONS = {
  account: 'M16 8A4 4 0 1 1 8 8A4 4 0 1 1 16 8ZM4 20.5C4 16.5 7.5 15 12 15C16.5 15 20 16.5 20 20.5',
  provider: 'M5 4H19A1.5 1.5 0 0 1 20.5 5.5V9.5A1.5 1.5 0 0 1 19 11H5A1.5 1.5 0 0 1 3.5 9.5V5.5A1.5 1.5 0 0 1 5 4ZM5 13H19A1.5 1.5 0 0 1 20.5 14.5V18.5A1.5 1.5 0 0 1 19 20H5A1.5 1.5 0 0 1 3.5 18.5V14.5A1.5 1.5 0 0 1 5 13ZM7.5 7.5H7.6M7.5 16.5H7.6',
  display: 'M3 19L8.5 5L14 19M5 14.5H12M21 12V19M21 15.5A3 3 0 1 1 15 15.5A3 3 0 1 1 21 15.5Z',
  live: 'M5 5H19A2 2 0 0 1 21 7V15A2 2 0 0 1 19 17H5A2 2 0 0 1 3 15V7A2 2 0 0 1 5 5ZM8 21H16',
  playback: 'M7 4.5L19 12L7 19.5Z',
  library: 'M3.5 6.5A1.5 1.5 0 0 1 5 5H9.5L12 8H19A1.5 1.5 0 0 1 20.5 9.5V17.5A1.5 1.5 0 0 1 19 19H5A1.5 1.5 0 0 1 3.5 17.5Z',
  about: 'M21 12A9 9 0 1 1 3 12A9 9 0 1 1 21 12ZM12 11V16M12 7.8V7.9',
  refresh: 'M20 11A8.1 8.1 0 0 0 4.5 9M4 5V9H8M4 13A8.1 8.1 0 0 0 19.5 15M20 19V15H16',
  signout: 'M14 5H6A1.5 1.5 0 0 0 4.5 6.5V17.5A1.5 1.5 0 0 0 6 19H14M10 12H21M17.5 8.5L21 12L17.5 15.5',
  clear: 'M4 7H20M9 7V4H15V7M6 7L7 20H17L18 7M10 11V16M14 11V16',
  export: 'M12 15V4M7.5 8.5L12 4L16.5 8.5M4 15V20H20V15',
  import: 'M12 4V15M7.5 10.5L12 15L16.5 10.5M4 15V20H20V15',
  chevron: 'M9 6L15 12L9 18',
};
type SIcon = keyof typeof ICONS;

function sicon(name: SIcon): SVGElement {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg'), p = document.createElementNS(ns, 'path');
  const set = (el: Element, a: { [k: string]: string }) => Object.keys(a).forEach(k => el.setAttribute(k, a[k]));
  set(svg, { viewBox: '0 0 24 24', 'aria-hidden': 'true', class: 'sic' });
  set(p, { d: ICONS[name], fill: 'none', stroke: 'currentColor', 'stroke-width': '2', 'stroke-linecap': 'round', 'stroke-linejoin': 'round' });
  svg.appendChild(p);
  return svg;
}

/** 17208 -> "17,208" */
const thousands = (n: number) => String(n).replace(/\B(?=(\d{3})+$)/g, ',');

/** "Today 20:58 …" -> "Last synced today at 20:58" (the core's synced_line). */
function syncedLine(synced: string): string {
  const label = synced.split(' · ')[0], i = label.lastIndexOf(' ');
  if (i < 0) return 'Last synced ' + label.toLowerCase();
  const day = label.slice(0, i);
  return 'Last synced ' + (day === 'Today' || day === 'Yesterday' ? day.toLowerCase() : day) + ' at ' + label.slice(i + 1);
}

const REMOTE: [string, string][] = [
  ['OK', 'Open, choose'],
  ['Hold OK', 'On a poster: My list, Continue watching'],
  ['Back', 'Back · on Home, twice to close the app'],
  ['Play / Pause', 'Play / pause'],
  ['◀◀  ▶▶', 'Back / forward 10 seconds'],
  ['Stop', 'Stop and go back'],
  ['CH+ / CH−', 'Next / previous channel (live)'],
  ['0 – 9', 'Jump to 0% – 90%'],
  ['Volume', 'The TV’s own volume buttons'],
];

/** Settings › Text size on the whole app: Large about 20% bigger, Small about 10% smaller. */
export function applyTextSize(stage: HTMLElement | null, size: string) {
  if (!stage) return;
  stage.classList.toggle('text-small', size === 'Small');
  stage.classList.toggle('text-large', size === 'Large');
}

export function settingsScreen(): Screen {
  const layer = new Layer('settings');
  const catEls = CATS.map(([id, t]) => bind(h('div.scat.f', { tabindex: -1 }, [sicon(id), h('span', null, t)]), { ok: enterPanel }));
  const catBox = h('div.scats', null, catEls), title = h('h2'), body = h('div.sbody');
  const el = h('div.screen', { id: 'settings' }, [h('div.head', null, 'Settings'), catBox, h('div.spanel', null, [title, body])]);

  let cat: Cat = 'account';
  let data: SettingsData | null = null;
  /** channels, movies, series */
  let counts: number[] | null = null;
  /** titles with details, titles with a rating */
  let looked: [string, string] | null = null;

  const cats = layer.add(new FreeZone(catBox, { onFocus: e => openCat(CATS[catEls.indexOf(e)][0]) }));
  const panel = layer.add(new FreeZone(body, { scroller: body, margin: 8 }));
  cats.links = { left: null, right: panel, down: null };
  panel.links = { left: cats, right: null, up: null, down: null };
  // into the panel: always onto its first setting; Down from the top menu reaches the categories
  const enter = panel.enter.bind(panel);
  panel.enter = dir => dir !== 'down' && enter(null, null);
  layer.onBack = () => layer.active === panel && engine.focus(layer, cats, null, null);

  function enterPanel() { engine.focus(layer, panel, null, null); }

  function openCat(c: Cat) {
    panel.last = null;
    if (cat === c) return;
    cat = c; confirm = ''; importLines = null;
    if (c === 'provider') readCounts();
    if (c === 'about') readLooked();
    draw();
  }

  let confirm = '';
  /** what the settings file on the stick would add, after the first Import press (as on the PC) */
  let importLines: string[] | null = null;

  function draw() {
    if (!data) return;
    const s = data;
    // the text size in use follows the setting (also after an import)
    applyTextSize(el.parentElement, s.textSize);
    CATS.forEach(([id, t], i) => { catEls[i].classList.toggle('on', id === cat); if (id === cat) title.textContent = t; });
    const at = panel.last ? panel.items().indexOf(panel.last) : -1;
    empty(body);
    const add = (e: HTMLElement) => { body.appendChild(e); return e; };
    const info = (t: string, v: string) => add(h('div.srow.info', null, [txt('span.rtitle', t), v ? h('span.rside', null, v) : null]));
    const press = (ic: SIcon | null, t: string, end: HTMLElement | null, ok: () => void) => add(bind(h('div.srow.f', { tabindex: -1 }, [ic && sicon(ic), h('span.rtitle', null, t), end]), { ok }));
    const row = (ic: SIcon | null, t: string, v: string, ok: () => void) => press(ic, t, v ? h('span.rside' + (/^Press again/.test(v) ? '.warn' : ''), null, v) : null, ok);
    const onOff = (v: string) => h('i.switch' + (v === 'On' ? '.on' : ''), { role: 'switch', 'aria-checked': v === 'On' ? 'true' : 'false' });
    const pill = (v: string) => h('span.spill', null, [v, sicon('chevron')]);
    if (cat === 'account') {
      // the IPTViewer account (not in the mockup, 2026-12-19), first, as on the PC
      if (s.syncEmail) {
        info('Signed in as', s.syncEmail);
        info(s.syncLine, '');
        row('refresh', 'Sync now', '', () => { brain().syncNow(); });
        row('signout', 'Sign out of sync', confirm === 'acout' ? 'Press again to sign out' : '', signOutOfSync);
      } else row('refresh', 'Sync across devices', 'Off', () => app.go('account'));
    } else if (cat === 'provider') {
      add(h('div.sstate' + (/^Active/.test(s.account) ? '.ok' : ''), null, [h('i'), txt('span', s.account)]));
      if (counts) add(h('div.stiles', null, ['Channels', 'Movies', 'Series'].map((l, i) => h('div.stile', null, [h('b', null, thousands(counts![i])), h('span', null, l)]))));
      row('refresh', 'Refresh catalogue now', syncedLine(s.synced), () => brain().refresh());
      row('provider', 'Switch provider', '', () => app.go('providers', undefined, true));
      row('signout', 'Sign out', '', () => brain().signOut().then(() => app.go('providers', undefined, true)));
    } else if (cat === 'display') {
      press(null, 'Text size', pill(s.textSize), () => cycle('textsize'));
    } else if (cat === 'live') {
      // Live TV › Matches on or off (as the PC, 2026-12-18; not in the mockup)
      add(bind(h('div.srow.two.f', { tabindex: -1 }, [h('span.rtitle', null, [txt('span', 'Matches'), h('small.rsubl', null, 'Football matches on beIN, in Live TV')]), onOff(s.matches)]), { ok: () => cycle('matches') }));
    } else if (cat === 'playback') {
      press(null, 'Skip intro automatically', onOff(s.autoskip), () => cycle('autoskip'));
      press(null, 'Preferred audio', pill(s.audio), () => cycle('audio'));
      press(null, 'Subtitles by default', pill(s.subs), () => cycle('subs'));
    } else if (cat === 'library') {
      row('clear', 'Clear watch history', confirm === 'history' ? 'Press again to clear' : '', () => clear('history'));
      row('clear', 'Clear skip marks', confirm === 'marks' ? 'Press again to clear' : '', () => clear('marks'));
      if (s.usbFiles === false) {
        // an LG TV: apps get no USB stick there (2026-12-23)
      } else if (importLines) {
        row('export', 'Export settings', 'To a USB stick', exportFile);
        row('import', 'Import settings', 'Press again to import', importFile);
        importLines.forEach(l => info(l, '').classList.add('line'));
      } else {
        row('export', 'Export settings', 'To a USB stick', exportFile);
        row('import', 'Import settings', 'From a USB stick', previewImport);
      }
    } else {
      info('Version', s.version);
      if (looked) {
        info('Movie and series details', looked[0]);
        info('IMDb ratings', looked[1]);
      }
      info('Series posters and details from TVmaze.com (CC BY-SA)', '');
      // the words IMDb asks for (its ratings, and which of two titles is meant): two rows, as
      // one would be cut short
      info('Information courtesy of IMDb (https://www.imdb.com).', '');
      info('Used with permission.', '');
      row(null, 'Diagnostics', '', () => app.go('diagnostics'));
      add(h('h3', null, 'The remote’s buttons'));
      add(h('div.skeylist', null, REMOTE.map(([k, w]) => h('div', null, [h('span.kcap', null, h('b', null, k)), h('span', null, w)]))));
    }
    if (at >= 0) { const l = panel.items(); panel.last = l[Math.min(at, l.length - 1)] || null; }
  }

  async function redraw() {
    data = await brain().settings();
    draw();
    engine.restore(layer);
  }

  // after a refresh: when it was, and what the library holds now
  app.onRefreshed(async () => {
    if (!shown) return;
    data = await brain().settings();
    if (!shown) return;
    draw();
    if (engine.top() === layer && layer.active === panel) engine.restore(layer);
    await readCounts();
  });

  /** The library's totals for Provider's tiles; they are added when they arrive, so the screen never waits for them. */
  async function readCounts() {
    let c: number[] | null = null;
    try {
      const [live, movies, series] = await Promise.all([brain().liveCategories({}), brain().page('movie', {}, 0, 1), brain().page('series', {}, 0, 1)]);
      const all = live.filter(k => k.name === 'All')[0];
      c = all ? [all.count, movies.total, series.total] : null;
    } catch (e) { /* no library yet: no tiles */ }
    if (String(c) === String(counts)) return;
    counts = c;
    if (!shown || cat !== 'provider') return;
    draw();
    if (engine.layers[engine.layers.length - 1] === layer && layer.active === panel) engine.restore(layer);
  }

  /** About's two rows on the look-up, as they change while it runs. */
  async function readLooked() {
    const l = await brain().detailsLines().catch(() => null);
    if (String(l) === String(looked)) return;
    looked = l;
    if (!shown || cat !== 'about') return;
    draw();
    if (engine.layers[engine.layers.length - 1] === layer && layer.active === panel) engine.restore(layer);
  }
  brain().onDetailsLines(() => { if (shown && cat === 'about') readLooked(); });

  async function exportFile() {
    confirm = ''; importLines = null;
    toast(await brain().exportSettings());
    redraw();
  }

  async function previewImport() {
    confirm = '';
    const r = await brain().previewImport();
    if (r.message) { toast(r.message); return; }
    importLines = r.lines;
    redraw();
  }

  async function importFile() {
    importLines = null;
    const msg = await brain().importSettings();
    if (msg) toast(msg);
    app.changed();
    redraw();
  }

  async function signOutOfSync() {
    importLines = null;
    if (confirm !== 'acout') { confirm = 'acout'; redraw(); return; }
    confirm = '';
    await brain().accountSignOut();
    toast('Signed out of sync');
    redraw();
  }

  // a sync started or ended, or the account changed: the rows follow while Settings shows
  let shown = false;
  brain().onAccount(() => { if (shown && engine.layers[engine.layers.length - 1] === layer) redraw(); });

  async function cycle(k: 'autoskip' | 'audio' | 'subs' | 'textsize' | 'matches') {
    confirm = ''; importLines = null;
    await brain().cycleSetting(k);
    redraw();
  }

  async function clear(what: 'history' | 'marks') {
    importLines = null;
    if (confirm !== what) { confirm = what; redraw(); return; }
    confirm = '';
    if (what === 'history') await brain().clearHistory(); else await brain().clearMarks();
    toast(what === 'history' ? 'Watch history cleared' : 'Skip marks cleared');
    app.changed();
    redraw();
  }

  return {
    name: 'settings', el, layer,
    leave() { shown = false; },
    async show(_arg, back) {
      shown = true;
      app.solidTop(false);
      app.lightNav('');
      confirm = ''; importLines = null;
      // coming back (from Diagnostics, or the account) keeps the category that was open
      if (!back) cat = 'account';
      panel.last = null;
      cats.last = catEls[CATS.map(c => c[0]).indexOf(cat)];
      readCounts();
      if (cat === 'about') readLooked();
      data = await brain().settings();
      draw();
      layer.active = null;
      engine.focus(layer, cats, null, null);
    },
  };
}
