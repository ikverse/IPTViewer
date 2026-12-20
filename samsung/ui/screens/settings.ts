// Settings, as in the PC app, with the remote's buttons listed on the right in place of the
// PC's keyboard list. Clearing asks for a second OK ("Press again to clear").

import { h, txt } from '../components/dom.ts';
import { Layer, bind, engine } from '../focus/engine.ts';
import { Strip } from '../focus/zones.ts';
import type { StripItem } from '../focus/zones.ts';
import { toast } from '../components/overlays.ts';
import { brain } from '../services.ts';
import type { SettingsData } from '../services.ts';
import { app } from '../app.ts';
import type { Screen } from '../app.ts';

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
  const listVp = h('div.slist.vp'), listTrack = h('div.track', { style: { left: '0', right: '0' } });
  listVp.appendChild(listTrack);
  const klist = h('div.klist');
  REMOTE.forEach(([k, w]) => { klist.appendChild(h('b', null, k)); klist.appendChild(h('span', null, w)); });
  const el = h('div.screen', { id: 'settings' }, [h('div.head', null, 'Settings'), listVp, h('div.skeys', null, [h('h2', null, 'The remote’s buttons'), klist])]);
  const list = layer.add(new Strip(listVp, listTrack, { axis: 'v', margin: 80 }));
  list.links = { right: null, left: null };

  let confirm = '';
  /** what the settings file on the stick would add, after the first Import press (as on the PC) */
  let importLines: string[] | null = null;

  function draw(s: SettingsData, keep: number) {
    // the text size in use follows the setting (also after an import)
    applyTextSize(el.parentElement, s.textSize);
    const items: StripItem[] = [];
    const head = (t: string) => items.push({ size: 74, focusable: false, render: () => h('div.shead', null, t) });
    const info = (t: string, v: string) => items.push({ size: 78, focusable: false, render: () => h('div.srow.info', null, [txt('span.rtitle', t), h('span.rside', null, v)]) });
    const row = (t: string, v: string, ok: () => void) => items.push({ size: 78, focusable: true, render: () => bind(h('div.srow.f', { tabindex: -1 }, [h('span.rtitle', null, t), h('span.rside', null, v)]), { ok }) });
    // the IPTViewer account (not in the mockup, 2026-12-19), first, as on the PC
    head('Account');
    if (s.syncEmail) {
      info('Signed in as', s.syncEmail);
      info(s.syncLine, '');
      row('Sync now', '', () => { brain().syncNow(); });
      row('Sign out of sync', confirm === 'acout' ? 'Press again to sign out' : '', signOutOfSync);
    } else row('Sync across devices', 'Off', () => app.go('account'));
    head('Provider');
    info('Account', s.account);
    info('Last synced', s.synced);
    row('Refresh catalogue now', '', () => brain().refresh());
    row('Switch provider', '', () => app.go('providers', undefined, true));
    row('Sign out', '', () => brain().signOut().then(() => app.go('providers', undefined, true)));
    head('Playback');
    row('Skip intro automatically', s.autoskip, () => cycle('autoskip'));
    row('Preferred audio', s.audio, () => cycle('audio'));
    row('Subtitles by default', s.subs, () => cycle('subs'));
    head('Display');
    row('Text size', s.textSize, () => cycle('textsize'));
    // Live TV › Matches on or off (as the PC, 2026-12-18; not in the mockup)
    head('Live TV');
    items.push({ size: 92, focusable: true, render: () => bind(h('div.srow.two.f', { tabindex: -1 }, [h('span.rtitle', null, [txt('span', 'Matches'), h('small.rsubl', null, 'Football matches on beIN, in Live TV')]), h('span.rside', null, s.matches)]), { ok: () => cycle('matches') }) });
    head('Library');
    row('Clear watch history', confirm === 'history' ? 'Press again to clear' : '', () => clear('history'));
    row('Clear skip marks', confirm === 'marks' ? 'Press again to clear' : '', () => clear('marks'));
    row('Export settings', 'To a USB stick', exportFile);
    if (importLines) {
      row('Import settings', 'Press again to import', importFile);
      importLines.forEach(l => info(l, ''));
    } else row('Import settings', 'From a USB stick', previewImport);
    head('About');
    info('Version', s.version);
    info('Series posters from TVmaze.com (CC BY-SA)', '');
    row('Diagnostics', '', () => app.go('diagnostics'));
    list.setItems(items, keep);
  }

  async function redraw() {
    const keep = list.index;
    draw(await brain().settings(), keep);
    engine.restore(layer);
  }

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
    async show() {
      shown = true;
      app.solidTop(false);
      app.lightNav('');
      confirm = ''; importLines = null;
      const s = await brain().settings();
      draw(s, -1);
      layer.active = null;
      engine.focus(layer, list, null, null);
    },
  };
}
