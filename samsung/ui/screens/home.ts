// Home, as in the PC app: the banner turns through the 5 newest movies every 8 seconds (it
// waits while one of its buttons is highlighted, on other screens and in the player); Left on
// Play and Right on "Add to my list" turn it by hand with the focus staying on the button;
// dots show which movie is on. Under it the rows, each sliding sideways, empty rows left out.

import { h, txt, icon, empty } from '../components/dom.ts';
import { Layer, bind, engine } from '../focus/engine.ts';
import { FreeZone, Strip } from '../focus/zones.ts';
import type { Zone } from '../focus/engine.ts';
import { art, posterTile, wideTile, POSTER_W, POSTER_H, WIDE_W, WIDE_H, TILE_GAP } from '../components/tiles.ts';
import { bindPoster, bindWide, toggleList } from '../components/tileactions.ts';
import { brain } from '../services.ts';
import type { Home, BannerItem, PosterItem, WideItem, HomeRow } from '../services.ts';
import { app } from '../app.ts';
import type { Screen } from '../app.ts';

const TURN_MS = 8000;

export function homeScreen(): Screen {
  const layer = new Layer('home');
  const page = h('div.page');
  const el = h('div.screen', { id: 'home' }, page);

  // ---------------------------------------------------------------- banner
  const bg = h('div.bg');
  const pic = h('div.pic');
  const kicker = h('div.kicker');
  const title = h('h1');
  const meta = h('div.meta');
  const fadebox = h('div.fadebox', null, [kicker, title, meta]);
  const playB = h('button.cta.f', { tabindex: -1 }, [icon('play'), 'Play']);
  const infoB = h('button.cta.f', { tabindex: -1 }, 'More info');
  const listB = h('button.cta.f', { tabindex: -1 }, 'Add to my list');
  const dots = h('div.dots');
  const hero = h('div.hero', null, [
    h('div.heroart', null, [bg, pic, h('div.side'), h('div.fade')]),
    h('div.herotext', null, [fadebox, h('div.btns', null, [playB, infoB, listB]), dots]),
  ]);
  const rowsEl = h('div.rows');
  page.appendChild(hero);
  page.appendChild(rowsEl);

  let data: Home = { banner: [], rows: [] };
  let at = 0;
  let timer = 0;
  let shown = false;
  let bannerFocused = false;

  const cur = (): BannerItem | undefined => data.banner[at];

  function paint() {
    const b = cur();
    hero.hidden = !b;
    if (!b) return;
    bg.style.background = `linear-gradient(170deg, ${b.color} 0%, #101624 55%, #0B0B0F 100%)`;
    empty(pic);
    pic.appendChild(art(b.color, b.title, b.poster));
    kicker.textContent = b.kicker;
    empty(title); title.appendChild(txt('span', b.title));
    meta.textContent = b.meta;
    listB.textContent = b.listed ? 'In my list' : 'Add to my list';
    empty(dots);
    data.banner.forEach((_, i) => dots.appendChild(h('i' + (i === at ? '.on' : ''))));
  }

  /** Turn the banner by `step` with a short fade. */
  function turn(step: number) {
    if (data.banner.length < 2) return;
    at = (at + step + data.banner.length) % data.banner.length;
    [fadebox, pic, bg].forEach(x => x.style.opacity = '0');
    window.setTimeout(() => { paint(); [fadebox, pic, bg].forEach(x => x.style.opacity = ''); }, 150);
    restart();
  }

  function restart() {
    clearInterval(timer);
    timer = window.setInterval(() => { if (shown && !bannerFocused) turn(1); }, TURN_MS);
  }

  bind(playB, { ok: () => { const b = cur(); if (b) app.go('player', { id: b.id }); } });
  bind(infoB, { ok: () => { const b = cur(); if (b) app.go('detail', b.id); } });
  bind(listB, { ok: () => { const b = cur(); if (b) toggleList(b.id, b.title); } });

  const bannerZone = layer.add(new FreeZone(hero, {
    first: () => playB,
    onFocus: () => { bannerFocused = true; },
    onMove: (dir, at) => {
      if (dir === 'left' && at === playB) { turn(-1); return true; }
      if (dir === 'right' && at === listB) { turn(1); return true; }
      return false;
    },
  }));

  // ---------------------------------------------------------------- rows
  let rowZones: { zone: Strip; el: HTMLElement; row: HomeRow; filled: boolean; keep: number }[] = [];
  const NEAR = 2; // rows above and below the focused one that have their tiles in the page

  // only the rows near the focus have tiles; the others are empty boxes of the right height,
  // filled in ahead as the focus comes down (and emptied again behind it)
  function fillNear(at: number) {
    rowZones.forEach((r, i) => {
      const near = Math.abs(i - at) <= NEAR;
      if (near && !r.filled) {
        r.filled = true;
        r.zone.setItems(r.row.items.map(it => ({
          size: r.row.wide ? WIDE_W : POSTER_W,
          focusable: true,
          render: () => r.row.wide ? bindWide(wideTile(it as WideItem), it as WideItem) : bindPoster(posterTile(it as PosterItem), it as PosterItem),
        })), r.keep);
      } else if (!near && r.filled && r.zone !== layer.active) {
        r.filled = false;
        r.keep = r.zone.index;
        r.zone.setItems([]);
      }
    });
  }

  function buildRows(keep: { title: string; index: number } | null) {
    rowZones.forEach(r => layer.remove(r.zone));
    rowZones = [];
    empty(rowsEl);
    for (const row of data.rows) {
      const vp = h('div.vp', { style: { height: (row.wide ? WIDE_H : POSTER_H) + 32 + 'px' } });
      const track = h('div.track');
      vp.appendChild(track);
      const rowEl = h('section.hrow', null, [txt('h2', row.title), vp]);
      rowsEl.appendChild(rowEl);
      const zone = new Strip(vp, track, { axis: 'h', gap: TILE_GAP, length: 1760, slide: 300 });
      layer.add(zone);
      rowZones.push({ zone, el: rowEl, row, filled: false, keep: -1 });
    }
    let at = -1;
    if (keep) {
      const r = rowZones.find(x => x.row.title === keep.title) || rowZones[Math.min(rowZones.length - 1, keep.index)];
      if (r) { at = rowZones.indexOf(r); r.keep = Math.min(keep.index, r.row.items.length - 1); }
    }
    fillNear(Math.max(0, at));
    if (at >= 0) layer.active = rowZones[at].zone;
  }

  // the page slides so the focused row is in view, the row before it peeking above
  layer.onZone = (z: Zone) => {
    bannerFocused = z === bannerZone;
    const r = rowZones.find(x => x.zone === z);
    fillNear(r ? rowZones.indexOf(r) : 0);
    let y = 0;
    if (r) {
      const top = r.el.offsetTop;
      y = Math.max(0, top - 514);
    }
    page.style.transform = `translateY(${-y}px)`;
    app.solidTop(y > 0);
  };

  async function load(keepFocus: boolean) {
    const where = keepFocus ? focusedRow() : null;
    data = await brain().home();
    if (at >= data.banner.length) at = 0;
    paint();
    buildRows(where);
  }

  function focusedRow(): { title: string; index: number } | null {
    const r = rowZones.find(x => x.zone === layer.active);
    return r ? { title: r.row.title, index: r.zone.index } : null;
  }

  // a change while Home is hidden is drawn once, when it is shown again
  let stale = false;
  app.onChange(() => {
    if (!loaded) return;
    if (shown) redraw(); else stale = true;
  });

  // after a refresh: the rows again, the focus on the same title and the banner on the same film
  let seek: { tile: string; banner: string } | null = null;
  app.onRefreshed(async moved => {
    if (!loaded) return;
    if (moved) {
      const r = rowZones.find(x => x.zone === layer.active);
      const it = r ? r.row.items[r.zone.index] : undefined, b = cur();
      const ids = await moved(seek ? [seek.tile, seek.banner] : [it ? it.id : '', b ? b.id : '']);
      seek = { tile: ids[0] || '', banner: ids[1] || '' };
    }
    if (shown) redraw(); else stale = true;
  });

  function redraw() {
    const wasActive = layer.active;
    const where = focusedRow();
    const to = seek;
    seek = null;
    brain().home().then(d => {
      data = d;
      if (to) {
        const b = data.banner.map(x => x.id).indexOf(to.banner);
        if (b >= 0) at = b;
        const r = where && data.rows.filter(x => x.title === where.title)[0];
        const i = r ? (r.items as { id: string }[]).map(x => x.id).indexOf(to.tile) : -1;
        if (where && i >= 0) where.index = i;
      }
      if (at >= data.banner.length) at = 0;
      paint();
      if (where || wasActive === bannerZone) {
        buildRows(where);
        if (app.cur && app.cur.name === 'home') {
          const r = rowZones.find(x => x.zone === layer.active);
          if (r) { r.zone.enter(null, null); layer.onZone!(r.zone); }
          else if (wasActive === bannerZone) bannerZone.enter(null, null);
        }
      } else buildRows(null);
    });
  }

  let loaded = false;
  return {
    name: 'home', el, layer, nav: 'home',
    show(_arg: any, back: boolean) {
      shown = true;
      restart();
      if (!loaded) {
        loaded = true;
        load(false).then(() => { layer.active = null; app.solidTop(false); engine.restore(layer); });
        return;
      }
      void back;
      engine.restore(layer);
      if (stale) { stale = false; redraw(); }
    },
    leave() { shown = false; clearInterval(timer); },
  };
}
