// A title's page, as in the PC app: poster, kind and genre, the name, year and quality, the
// tags, Play (or Resume) and Add to my list, where the provider lists it. A series shows its
// seasons and episodes on the right (each with the left-off bar); a movie shows "More …".

import { h, txt, icon, empty } from '../components/dom.ts';
import { Layer, bind, engine } from '../focus/engine.ts';
import { FreeZone, Strip } from '../focus/zones.ts';
import { art, posterTile } from '../components/tiles.ts';
import { bindPoster, toggleList } from '../components/tileactions.ts';
import { brain } from '../services.ts';
import type { Detail, Season } from '../services.ts';
import { app } from '../app.ts';
import type { Screen } from '../app.ts';

export function detailScreen(): Screen {
  const layer = new Layer('detail');
  const bgEl = h('div.dart', null, [h('i'), h('b')]);
  const posterBox = h('div.dposter');
  const kicker = h('div.kicker'), title = h('h1'), meta = h('div.meta'), tags = h('div.meta');
  const playB = h('button.cta.primary.f', { tabindex: -1 });
  const listB = h('button.cta.f', { tabindex: -1 });
  const from = h('div.from'), listed = h('div.from');
  const info = h('div.dinfo', null, [posterBox, kicker, title, meta, tags, h('div.btns', null, [playB, listB]), from, listed]);
  const right = h('div.episodes');
  const el = h('div.screen', { id: 'detail' }, [bgEl, info, right]);

  let d: Detail | null = null;
  let season = 0;
  const btnZone = layer.add(new FreeZone(info, { first: () => playB }));
  let rightZones: { tabs?: FreeZone; list?: Strip; more?: FreeZone } = {};

  bind(playB, { ok: () => { if (d) app.go('player', { id: d.playId }); } });
  bind(listB, { ok: () => { if (d) toggleList(d.id, d.title); } });

  function clearRight() {
    if (rightZones.tabs) layer.remove(rightZones.tabs);
    if (rightZones.list) layer.remove(rightZones.list);
    if (rightZones.more) layer.remove(rightZones.more);
    rightZones = {};
    empty(right);
  }

  function drawSeries(x: Detail) {
    const tabsTrack = h('div.track', { style: { display: 'flex' } });
    const tabsVp = h('div.ftabs', null, tabsTrack);
    const listVp = h('div.eplist.vp'), listTrack = h('div.track', { style: { left: '0', right: '0' } });
    listVp.appendChild(listTrack);
    right.appendChild(tabsVp); right.appendChild(listVp);
    const list = new Strip(listVp, listTrack, { axis: 'v', gap: 4, margin: 120, remember: true });
    const tabs = new FreeZone(tabsVp, {
      onFocus: tab => {
        const n = Number(tab.getAttribute('data-n'));
        if (n !== season) { season = n; tabsTrack.querySelectorAll('.tab').forEach(t => t.classList.toggle('on', t === tab)); fill(list, (d || x).seasons[n]); }
      },
    });
    x.seasons.forEach((s, i) => {
      const t = h('button.tab.f' + (i === season ? '.on' : ''), { tabindex: -1, 'data-n': i }, 'Season ' + s.num);
      tabsTrack.appendChild(t);
    });
    tabs.links = { down: list };
    list.links = { up: () => (list.index <= 0 ? tabs : null), left: btnZone, right: null };
    layer.add(tabs); layer.add(list);
    rightZones = { tabs, list };
    fill(list, x.seasons[season]);
  }

  function fill(list: Strip, s: Season | undefined, at = -1) {
    if (!s) { list.setItems([]); return; }
    // focus the episode to resume when the season holds it
    const want = d ? d.playId.split(':') : [];
    let keep = 0;
    if (want.length === 3 && Number(want[1]) === s.num) keep = Number(want[2]) - 1;
    if (at >= 0) keep = at;
    list.setItems(s.episodes.map(e => ({
      size: 112, focusable: true,
      render: () => {
        const thumb = h('span.thumb', { style: { background: e.color } }, [e.still ? h('img', { src: e.still, alt: '' }) : null, e.progress > 0 && e.progress < 0.95 ? h('span.bar', null, h('b', { style: { width: (e.progress * 100).toFixed(1) + '%' } })) : null]);
        const row = h('div.ep.f', { tabindex: -1 }, [thumb, h('span.num', null, String(e.num)), txt('span.eptitle', e.title), h('span.epstate', null, e.state)]);
        return bind(row, { ok: () => app.go('player', { id: e.id }) });
      },
    })), keep);
  }

  function drawMore(x: Detail) {
    if (!x.more.length) return;
    const box = h('div.more', { style: { position: 'absolute', left: '0', top: '40px' } });
    box.appendChild(h('h2', { style: { fontSize: '26px', lineHeight: '30px', fontWeight: '800', marginBottom: '22px' } }, x.moreTitle));
    const row = h('div', { style: { display: 'flex' } });
    x.more.forEach((it, i) => {
      const t = bindPoster(posterTile(it), it);
      if (i) t.style.marginLeft = '22px';
      row.appendChild(t);
    });
    box.appendChild(row);
    right.appendChild(box);
    const more = new FreeZone(box, {});
    more.links = { left: btnZone };
    layer.add(more);
    rightZones = { more };
  }

  function paint(x: Detail) {
    d = x;
    bgEl.style.background = x.color;
    empty(posterBox); posterBox.appendChild(art(x.color, x.title, x.poster, false));
    kicker.textContent = x.kicker;
    empty(title); title.appendChild(txt('span', x.title));
    meta.textContent = x.meta;
    tags.textContent = x.tags;
    tags.hidden = !x.tags;
    empty(playB); playB.appendChild(icon('play')); playB.appendChild(document.createTextNode(x.playLabel));
    listB.textContent = x.listed ? 'In my list' : 'Add to my list';
    from.textContent = x.from;
    listed.textContent = x.listedAs;
  }

  async function load(id: string) {
    const x = await brain().detail(id);
    paint(x);
    clearRight();
    season = 0;
    const want = x.playId.split(':');
    if (want.length === 3) season = Math.max(0, x.seasons.findIndex(s => s.num === Number(want[1])));
    if (x.kind === 'series') drawSeries(x); else drawMore(x);
  }

  app.onChange(() => {
    // hidden: `show` reads the title again anyway
    if (!d || !app.cur || app.cur.name !== 'detail') return;
    const id = d.id;
    brain().detail(id).then(x => {
      if (!d || d.id !== id) return;
      paint(x);
      if (x.kind === 'series' && rightZones.list) {
        const keep = rightZones.list.index;
        const cur = x.seasons[season];
        if (cur) { rightZones.list.setItems(rightZones.list.items, keep); }
      }
    });
  });

  // after a refresh: the page of the same title, its seasons and episodes read again
  app.onRefreshed(async moved => {
    if (!d || !app.cur || app.cur.name !== 'detail') return;
    const was = d;
    const id = moved ? (await moved([was.id]))[0] : was.id;
    if (!id || d !== was) return;
    const x = await brain().detail(id);
    if (d !== was || !app.cur || app.cur.name !== 'detail') return;
    shownId = id;
    const old = rightZones, act = layer.active;
    const on = act && act === old.tabs ? 'tabs' : act && act === old.list ? 'list' : act && act === old.more ? 'more' : null;
    const at = old.list ? old.list.index : -1;
    const num = was.seasons[season] ? was.seasons[season].num : 0;
    const more = old.more && old.more.last ? Array.prototype.indexOf.call(old.more.last.parentNode!.children, old.more.last) : -1;
    paint(x);
    clearRight();
    season = Math.max(0, x.seasons.map(s => s.num).indexOf(num));
    if (x.kind === 'series') {
      drawSeries(x);
      const same = x.seasons[season] && x.seasons[season].num === num;
      if (same && at >= 0) fill(rightZones.list!, x.seasons[season], at);
      const tabs = rightZones.tabs as FreeZone;
      tabs.last = tabs.el.querySelectorAll('.tab')[season] as HTMLElement || null;
    } else {
      drawMore(x);
      const z = rightZones.more;
      if (z && more >= 0) { const l = z.items(); z.last = l[Math.min(more, l.length - 1)] || null; }
    }
    if (on) layer.active = rightZones[on] || btnZone;
    if (engine.top() === layer && layer.active !== app.topZone) engine.restore(layer);
  });

  let shownId = '';
  return {
    name: 'detail', el, layer,
    stale() { shownId = ''; },
    async show(id: string, back: boolean) {
      app.solidTop(false);
      app.lightNav(id[0] === 's' ? 'series' : 'movies');
      if (back && id === shownId) {
        // positions may have moved while playing: draw the page again, keep the focus
        const active = layer.active;
        const x = await brain().detail(id);
        paint(x);
        if (x.kind === 'series' && rightZones.list) {
          const keep = rightZones.list.index;
          const s = x.seasons[season];
          d = x;
          if (s) fill(rightZones.list, s);
          if (keep >= 0) rightZones.list.index = keep;
        }
        layer.active = active;
        engine.restore(layer);
        return;
      }
      shownId = id;
      layer.active = null;
      btnZone.last = null;
      await load(id);
      engine.focus(layer, btnZone, null, null);
    },
  };
}
