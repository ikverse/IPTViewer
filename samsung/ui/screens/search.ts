// Search: the app's own English / Arabic on-screen keyboard on the left, the results on the
// right with posters and channel logos. Before anything is typed, "Try a search" offers
// suggestions. The newest search wins: an older answer arriving late is dropped.

import { h, txt, icon, empty } from '../components/dom.ts';
import { Layer, bind, engine } from '../focus/engine.ts';
import { FreeZone, Strip } from '../focus/zones.ts';
import type { StripItem } from '../focus/zones.ts';
import { art } from '../components/tiles.ts';
import { brain } from '../services.ts';
import type { SearchGroup, SearchItem } from '../services.ts';
import { app } from '../app.ts';
import type { Screen } from '../app.ts';

const EN = 'abcdefghijklmnopqrstuvwxyz0123456789';
const AR = 'ابتثجحخدذرزسشصضطظعغفقكلمنهويءةىأ1234';

export function searchScreen(): Screen {
  const layer = new Layer('search');
  const qtext = h('span');
  const qbox = h('div.qbox', null, [icon('search'), qtext, h('span.caret')]);
  const keys = h('div.keys');
  const left = h('div.left', null, [qbox, keys]);
  const resVp = h('div.results.vp'), resTrack = h('div.track', { style: { left: '0', right: '0' } });
  resVp.appendChild(resTrack);
  const el = h('div.screen', { id: 'search' }, [left, resVp]);

  let q = '';
  let lang: 'en' | 'ar' = 'en';
  let ask = 0;
  let timer = 0;

  const keyZone = layer.add(new FreeZone(keys, { first: () => keys.firstChild as HTMLElement }));
  const results = layer.add(new Strip(resVp, resTrack, { axis: 'v', margin: 120, remember: false }));
  keyZone.links = { right: results };
  results.links = { left: keyZone, right: null };

  function drawKeys() {
    const was = keyZone.current();
    const wasIndex = was ? Array.prototype.indexOf.call(keys.children, was) : -1;
    empty(keys);
    // the Arabic keyboard starts at the top right (ا) and runs right to left
    keys.classList.toggle('rtl', lang === 'ar');
    for (const c of (lang === 'en' ? EN : AR).split('')) {
      const b = h('button.key.f', { tabindex: -1 }, c);
      bind(b, { ok: () => typed(q + c) });
      keys.appendChild(b);
    }
    const wide: [string, () => void][] = [['Space', () => typed(q + ' ')], ['Delete', () => typed(q.slice(0, -1))], ['Clear', () => typed('')], [lang === 'en' ? 'عربي' : 'English', () => { lang = lang === 'en' ? 'ar' : 'en'; drawKeys(); }]];
    for (const [label, f] of wide) {
      const b = h('button.key.wide.f', { tabindex: -1 }, label);
      bind(b, { ok: f });
      keys.appendChild(b);
    }
    // the language key keeps the focus (it is the last key either way)
    if (wasIndex >= 0) keyZone.focusOn(keys.lastChild as HTMLElement);
  }

  function typed(v: string) {
    q = v;
    qtext.textContent = q;
    // Arabic runs from the right of the box, the cursor on its left
    const ar = /[؀-ۿ]/.test(q);
    qtext.className = ar ? 'ar qt' : 'qt';
    qbox.classList.toggle('rtl', ar);
    clearTimeout(timer);
    timer = window.setTimeout(run, 220);
  }

  let again = false;
  async function run(to = '', afresh = false) {
    const mine = ++ask;
    if (!q.trim()) { showSuggestions(); return; }
    const groups = await brain().search(q);
    if (mine !== ask) return;
    again = afresh;
    showResults(groups, to);
    again = false;
  }

  // after a refresh that changed the lists: the same search again, the focus on the same result
  let seek = '', stale = false;
  app.onRefreshed(async moved => {
    if (!loaded || !moved || !q.trim()) return;
    seek = (await moved([seek || ids[results.index] || '']))[0] || '';
    if (app.cur && app.cur.name === 'search') await renew(); else stale = true;
  });
  async function renew() {
    const to = seek;
    seek = '';
    stale = false;
    const inside = layer.active === results;
    await run(to, true);
    if (!inside || !app.cur || app.cur.name !== 'search' || engine.top() !== layer) return;
    if (results.index >= 0) results.focusIndex(results.index, false); else engine.focus(layer, keyZone, null, null);
  }

  async function showSuggestions() {
    const mine = ask;
    const list = await brain().suggestions();
    if (mine !== ask) return;
    const items: StripItem[] = [{ size: 69, focusable: false, render: () => h('div.rhead', null, 'Try a search') }];
    for (const s of list) items.push({ size: 87, focusable: true, render: () => bind(txt('div.res.sugg.f', s, { tabindex: -1 }), { ok: () => { typed(s); } }) });
    results.setItems(items);
  }

  function row(it: SearchItem): HTMLElement {
    const logo = it.kind === 'live';
    const pic = h('span.rart' + (logo ? '.logo' : ''), null, art(it.color, '', it.poster, false));
    const b = h('div.res.f', { tabindex: -1 }, [pic, h('span.rmain', null, [txt('span.rtitle', it.title), h('span.rsub', null, it.sub)]), h('span.rside', null, it.side)]);
    return bind(b, { ok: () => it.kind === 'live' ? app.go('player', { id: it.id }) : it.kind === 'episode' ? app.go('player', { id: it.id }) : app.go('detail', it.id) });
  }

  /** each result's id, by its place in the list ('' for headings) */
  let ids: string[] = [];
  function showResults(groups: SearchGroup[], to = '') {
    const items: StripItem[] = [];
    ids = groups.length ? [] : [''];
    for (const g of groups) ids = ids.concat([''], g.items.map(it => it.id));
    if (!groups.length) items.push({ size: 69, focusable: false, render: () => h('div.rhead', null, `No results for “${q.trim()}”`) });
    for (const g of groups) {
      items.push({ size: 69, focusable: false, render: () => h('div.rhead', null, g.title) });
      for (const it of g.items) items.push({ size: 136, focusable: true, render: () => row(it) });
    }
    // read again after a refresh: the same result, or the same place when it is gone
    const at = to ? ids.indexOf(to) : -1;
    results.setItems(items, at >= 0 || !again ? at : Math.min(results.index, items.length - 1));
  }

  let loaded = false;
  return {
    name: 'search', el, layer, nav: 'search',
    show() {
      app.solidTop(false);
      if (!loaded) {
        loaded = true;
        drawKeys();
        showSuggestions();
        engine.focus(layer, keyZone, null, null);
        return;
      }
      if (stale) renew().then(() => engine.restore(layer)); else engine.restore(layer);
    },
  };
}
