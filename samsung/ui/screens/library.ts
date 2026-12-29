// Movies, Series and My list. Movies and Series have the filter row: OK on a filter opens its
// values in a second row that slides in under it (220 ms); choosing a value filters the grid.
// The grid is the full list with no cap; only the rows near the view exist in the page, and
// the titles arrive from the brain a page at a time.

import { h, txt, empty } from '../components/dom.ts';
import { Layer, bind, engine } from '../focus/engine.ts';
import type { Dir } from '../focus/engine.ts';
import { FreeZone, Grid } from '../focus/zones.ts';
import { designWidth } from '../fit.ts';
import { posterTile, placeholderTile, POSTER_W, POSTER_H, TILE_GAP } from '../components/tiles.ts';
import { bindPoster } from '../components/tileactions.ts';
import { brain } from '../services.ts';
import type { Choice, Filter, FilterValue, PosterItem, TitleKind } from '../services.ts';
import { app } from '../app.ts';
import type { Screen } from '../app.ts';

const PAGE = 48;

/** A sideways row of tabs that slides to keep the focused one in view. */
function tabRow(vp: HTMLElement, track: HTMLElement, opts: { onFocus?: (el: HTMLElement) => void; onMove?: (dir: Dir, el: HTMLElement) => boolean }) {
  let x = 0;
  return new FreeZone(vp, {
    onMove: opts.onMove,
    onFocus: el => {
      const w = vp.clientWidth, l = el.offsetLeft, r = l + el.offsetWidth;
      if (l - x < 0) x = Math.max(0, l - 40);
      else if (r - x > w) x = r - w + 40;
      track.style.transform = `translateX(${-x}px)`;
      if (opts.onFocus) opts.onFocus(el);
    },
  });
}

export function libraryScreen(kind: TitleKind | 'mylist'): Screen {
  const name = kind === 'movie' ? 'movies' : kind === 'series' ? 'series' : 'mylist';
  const layer = new Layer(name);
  const count = h('small');
  const heading = h('h1', null, [kind === 'movie' ? 'Movies' : kind === 'series' ? 'Series' : 'My list', count]);
  const tabsTrack = h('div.track'), tabsVp = h('div.ftabs', null, tabsTrack);
  const valsTrack = h('div.track'), valsVp = h('div.fvalues', null, valsTrack);
  const gridTrack = h('div.track'), gridVp = h('div.gridvp', null, gridTrack);
  const note = h('div.empty', { hidden: true });
  const lib = h('div.library', null, [heading, kind === 'mylist' ? null : tabsVp, kind === 'mylist' ? null : valsVp, note, gridVp]);
  const el = h('div.screen', { id: name }, lib);

  let filters: Filter[] = [];
  const choice: Choice = {};
  /** the chosen values' names, as the tabs show them */
  const chosen: { [key: string]: string } = {};
  let open: Filter | null = null;
  /** the open filter's values, counted among what the other chosen filters leave */
  let values: FilterValue[] = [];
  let total = 0;
  const cache: { [i: number]: PosterItem } = {};
  const asked: { [p: number]: boolean } = {};
  let gen = 0;
  let mylist: PosterItem[] = [];

  const grid = new Grid(gridVp, gridTrack, {
    // 7 posters on a 16:9 screen, more on a wider one (the grid spans the stage less 80 each side)
    cols: Math.max(7, Math.floor((designWidth(app.stage) - 160 + TILE_GAP) / (POSTER_W + TILE_GAP))), cellW: POSTER_W, cellH: POSTER_H, gapX: TILE_GAP, gapY: TILE_GAP, margin: 20,
    onFocus: i => ahead(i),
    render: i => {
      const it = kind === 'mylist' ? mylist[i] : cache[i];
      if (it) return bindPoster(posterTile(it), it);
      ask(Math.floor(i / PAGE));
      return placeholderTile();
    },
  });

  // fetch ahead of the focus: its page and the next one (the one before when going up), so
  // moving never waits for the brain
  let lastFocus = 0;
  function ahead(i: number) {
    const p = Math.floor(i / PAGE);
    ask(p);
    if ((p + 1) * PAGE < total) ask(p + 1);
    if (i < lastFocus && p > 0) ask(p - 1);
    lastFocus = i;
  }

  function ask(p: number) {
    if (asked[p] || kind === 'mylist') return;
    asked[p] = true;
    const g = gen;
    brain().page(kind as TitleKind, choice, p * PAGE, PAGE).then(pg => {
      if (g !== gen) return;
      pg.items.forEach((it, j) => cache[pg.offset + j] = it);
      grid.redraw(pg.offset, pg.offset + pg.items.length - 1);
    });
  }

  function sizeGrid() {
    const top = gridVp.offsetTop;
    gridVp.style.height = (1080 - 96 - 16 - top) + 'px';
  }

  async function reload(keep = -1) {
    gen++;
    Object.keys(cache).forEach(k => delete cache[Number(k)]);
    Object.keys(asked).forEach(k => delete asked[Number(k)]);
    if (kind === 'mylist') {
      mylist = await brain().myList();
      total = mylist.length;
      count.textContent = total + (total === 1 ? ' title' : ' titles');
      note.hidden = total > 0;
      note.textContent = 'Nothing here yet. Press “Add to my list” on any movie or series.';
    } else {
      const g = gen;
      const first = await brain().page(kind, choice, 0, PAGE);
      if (g !== gen) return;
      asked[0] = true;
      first.items.forEach((it, j) => cache[j] = it);
      total = first.total;
      count.textContent = `${total} of ${allTotal || total}`;
      note.hidden = total > 0;
      note.textContent = 'Nothing matches these filters.';
    }
    sizeGrid();
    grid.setCount(total, keep);
  }
  let allTotal = 0;

  // ------------------------------------------------------------ filters
  const tabsZone = tabRow(tabsVp, tabsTrack, {});
  const valsZone = tabRow(valsVp, valsTrack, {});
  valsZone.off = () => !open;
  tabsZone.links = { down: () => (open ? valsZone : grid), up: () => app.topZone };
  valsZone.links = { up: tabsZone, down: grid };
  grid.links = { up: () => (kind === 'mylist' ? app.topZone : open ? valsZone : tabsZone), left: null, right: null };
  if (kind !== 'mylist') { layer.add(tabsZone); layer.add(valsZone); }
  layer.add(grid);

  function drawTabs() {
    empty(tabsTrack);
    for (const f of filters) {
      const on = !!choice[f.key];
      const label = on ? chosen[f.key] || choice[f.key] : f.name;
      const b = h('button.tab.f' + (on ? '.on' : '') + (open === f ? '.open' : ''), { tabindex: -1, 'data-key': f.key }, label);
      bind(b, { ok: () => toggleValues(f) });
      tabsTrack.appendChild(b);
    }
    if (Object.keys(choice).length) tabsTrack.appendChild(bind(h('button.tab.f', { tabindex: -1, 'data-key': 'clear' }, 'Clear filters'), { ok: clearFilters }));
  }

  /** Clear filters, as on the PC: the value row closes, the full list from its top, the focus
   *  on the first filter. */
  async function clearFilters() {
    asking++;
    if (open) {
      open = null;
      valsVp.classList.remove('open');
      window.setTimeout(sizeGrid, 230);
    }
    Object.keys(choice).forEach(k => delete choice[k]);
    drawTabs();
    tabsZone.last = null;
    engine.focus(layer, tabsZone, null, null);
    await reload(-1);
  }

  let asking = 0;
  async function toggleValues(f: Filter) {
    if (open === f) { closeValues(); return; }
    const mine = ++asking;
    if (app.detailsWait) {
      await app.takeDetails();
      f = filters.filter(x => x.key === f.key)[0] || f;
    }
    const got = await brain().filterValues(kind as TitleKind, f.key, choice);
    // another filter pressed, or the filters left, meanwhile
    if (mine !== asking || !here() || layer.active !== tabsZone) return;
    values = got;
    open = f;
    drawTabs();
    drawValues(f);
    valsTrack.style.transform = '';
    valsVp.classList.remove('open');
    void valsVp.offsetWidth;
    valsVp.classList.add('open');
    window.setTimeout(sizeGrid, 230);
    const onEl = valsTrack.querySelector('.tab.on') as HTMLElement;
    valsZone.last = null;
    engine.focus(layer, valsZone, null, null);
    if (onEl) valsZone.focusOn(onEl);
  }

  function drawValues(f: Filter) {
    empty(valsTrack);
    const cur = choice[f.key] || '';
    const all = h('button.tab.f' + (!cur ? '.on' : ''), { tabindex: -1 }, 'All');
    bind(all, { ok: () => pick(f, '') });
    valsTrack.appendChild(all);
    for (const v of values) {
      const b = h('button.tab.f' + (v.id === cur ? '.on' : ''), { tabindex: -1 }, [txt('span', v.name), h('small', null, String(v.count))]);
      bind(b, { ok: () => pick(f, v.id, v.name) });
      valsTrack.appendChild(b);
    }
  }

  function closeValues() {
    if (!open) return;
    const k = open.key;
    open = null;
    valsVp.classList.remove('open');
    drawTabs();
    window.setTimeout(sizeGrid, 230);
    const t = tabsTrack.querySelector(`[data-key="${k}"]`) as HTMLElement;
    engine.focus(layer, tabsZone, null, null);
    if (t) tabsZone.focusOn(t);
  }

  async function pick(f: Filter, v: string, label = '') {
    if (v) { choice[f.key] = v; chosen[f.key] = label; } else delete choice[f.key];
    Array.prototype.forEach.call(valsTrack.children, (b: HTMLElement, i: number) => b.classList.toggle('on', i === 0 ? !v : values[i - 1].id === v));
    drawTabs();
    await reload(-1);
  }

  layer.onBack = () => {
    if (open && (layer.active === valsZone)) { closeValues(); return true; }
    return false;
  };

  const here = () => !!app.cur && app.cur.name === name;
  // changes while this screen is hidden are drawn once, when it is shown again
  let staleList = false, staleDetails = false;
  app.onChange(() => {
    if (!loaded) return;
    if (here()) redraw(); else staleList = true;
  });

  async function redraw() {
    if (kind === 'mylist') {
      await reload(grid.index);
      if (!total && here() && layer.active === grid) engine.restore(layer); // its last title went
      return;
    }
    // the heart on the tiles: draw the cells seen again with the new mark
    Object.keys(cache).forEach(k => delete cache[Number(k)]);
    Object.keys(asked).forEach(k => delete asked[Number(k)]);
    grid.redraw();
  }

  // after a refresh that changed the lists: their length and filters again, the focus on its title
  let seek = '', staleAll = false;
  app.onRefreshed(async moved => {
    if (!loaded || !moved) return;
    const it = kind === 'mylist' ? mylist[grid.index] : cache[grid.index];
    seek = (await moved([seek || (it ? it.id : '')]))[0] || '';
    if (here()) await renew(); else staleAll = true;
  });

  async function renew() {
    staleAll = staleList = staleDetails = false;
    const to = seek;
    seek = '';
    if (kind === 'mylist') {
      const i = (await brain().myList()).map(x => x.id).indexOf(to);
      await reload(i >= 0 ? i : grid.index);
    } else {
      allTotal = (await brain().page(kind, {}, 0, 1)).total;
      await takeIn(to);
    }
    if (here() && !total && layer.active === grid && engine.top() === layer && !engine.focus(layer, kind === 'mylist' ? app.topZone : tabsZone, null, null)) engine.restore(layer);
  }

  // looked-up details are in the lists: more filter values, and a chosen filter finds more.
  // The focus stays on its title (without a filter the list is the same as before).
  app.onDetails(async () => {
    if (!loaded || kind === 'mylist') return;
    if (here()) await takeIn(); else staleDetails = true;
  });

  /** `to`: the lists are new, and the focus goes to this title. */
  async function takeIn(to?: string) {
    filters = await brain().filters(kind as TitleKind);
    if (to !== undefined) Object.keys(choice).forEach(k => { if (!filters.some(f => f.key === k)) delete choice[k]; });
    if (open) {
      const k = open.key;
      open = filters.filter(f => f.key === k)[0] || null;
      if (open) { values = await brain().filterValues(kind as TitleKind, k, choice); drawValues(open); } else valsVp.classList.remove('open');
    }
    const zone = layer.active;
    const tab = tabsZone.last && tabsZone.last.getAttribute('data-key');
    drawTabs();
    tabsZone.last = tab ? tabsTrack.querySelector(`[data-key="${tab}"]`) as HTMLElement | null : null;
    valsZone.last = null;
    if (to !== undefined) await reload(to ? await placeOf(to) : grid.index);
    else if (Object.keys(choice).length) {
      const was = cache[grid.index];
      await reload(was ? await placeOf(was.id) : -1);
    }
    if (here() && layer.active === zone && zone && zone !== app.topZone) engine.restore(layer);
  }

  /** Where a title is in the chosen list now (its old place when it is gone). */
  async function placeOf(id: string): Promise<number> {
    const old = grid.index;
    // without a filter its id says where it is
    const n = Number(id.slice(1));
    if (!Object.keys(choice).length) {
      const pg = await brain().page(kind as TitleKind, choice, n, 1);
      if (pg.items.length && pg.items[0].id === id) return n;
    }
    for (let from = 0; ; from += 500) {
      const pg = await brain().page(kind as TitleKind, choice, from, 500);
      for (let i = 0; i < pg.items.length; i++) if (pg.items[i].id === id) return pg.offset + i;
      if (!pg.items.length || from + 500 >= pg.total) return old;
    }
  }

  let loaded = false;
  return {
    name, el, layer, nav: kind === 'mylist' ? undefined : name,
    async show(_a: any, back: boolean) {
      app.solidTop(false);
      if (!loaded || kind === 'mylist' && !back) {
        loaded = true;
        staleList = staleDetails = false;
        if (kind !== 'mylist') {
          filters = await brain().filters(kind);
          const all = await brain().page(kind, {}, 0, 1);
          allTotal = all.total;
          drawTabs();
        }
        await reload(-1);
        layer.active = null;
        if (!engine.focus(layer, total ? grid : kind === 'mylist' ? app.topZone : tabsZone, null, null)) engine.restore(layer);
        return;
      }
      if (staleAll) await renew();
      engine.restore(layer);
      if (staleDetails) { staleDetails = false; await takeIn(); }
      if (staleList) { staleList = false; await redraw(); }
    },
  };
}
