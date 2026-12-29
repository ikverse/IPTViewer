// Live TV, as in the PC app: categories 360 wide (with the filters under them), channels 680
// wide (the number in a fixed column so every name starts at the same place, the favourite
// star at the right end), the preview on the right. A filter opens its values in a side panel.
// Matches (as the PC, 2026-12-18; not in the mockup) is pinned above the categories while
// Settings › Matches is on: it shows beIN's schedule as cards in place of the list and preview.

import { h, txt, icon } from '../components/dom.ts';
import { Layer, bind, engine, setFocus } from '../focus/engine.ts';
import type { Zone, Dir, Rect } from '../focus/engine.ts';
import { Strip, FreeZone } from '../focus/zones.ts';
import { art } from '../components/tiles.ts';
import { SidePanel, toast } from '../components/overlays.ts';
import type { PanelItem } from '../components/overlays.ts';
import { brain } from '../services.ts';
import type { Category, Channel, Choice, Filter, MatchCard, MatchesData } from '../services.ts';
import { app } from '../app.ts';
import type { Screen } from '../app.ts';

/** The id of the pinned Matches entry (no provider category can have it). */
const MATCHES = '\u0001matches';

/** A team line: the logo (the web engine keeps the picture) or the initials in a grey circle. */
function team(name: string, ini: string, logo?: string): HTMLElement {
  const pic = h('span.mlogo' + (logo ? '.pic' : ''));
  if (logo) {
    const img = h('img', { src: logo, alt: '' }) as HTMLImageElement;
    img.onerror = () => { pic.className = 'mlogo'; pic.textContent = ini; };
    pic.appendChild(img);
  } else pic.textContent = ini;
  return h('div.mteam', null, [pic, txt('span.mname', name)]);
}

/** The channel list: each row has two stops, the channel and its star. */
class ChannelZone implements Zone {
  el: HTMLElement;
  strip: Strip;
  star = false;
  links?: Zone['links'];
  /** coming back from the preview: land on the channel it shows, not the one nearest the focus */
  resume = false;
  constructor(strip: Strip) { this.strip = strip; this.el = strip.el; }
  current(): HTMLElement | null {
    const row = this.strip.current();
    if (!row) return null;
    return (this.star ? row.querySelector('.favb') : row.querySelector('.chrow')) as HTMLElement;
  }
  private refocus() { const c = this.current(); if (c) setFocus(c); }
  move(dir: Dir): boolean {
    if (dir === 'right' && !this.star) { this.star = true; this.refocus(); return true; }
    if (dir === 'left' && this.star) { this.star = false; this.refocus(); return true; }
    if (dir === 'up' || dir === 'down') { const ok = this.strip.move(dir); if (ok) this.refocus(); return ok; }
    return false;
  }
  enter(dir: Dir | null, from: Rect | null): boolean {
    this.star = dir === 'left';
    if (this.resume && this.strip.index >= 0) {
      this.resume = false;
      this.strip.focusIndex(this.strip.index, false);
      this.refocus();
      return true;
    }
    this.resume = false;
    const ok = this.strip.enter(dir, from);
    if (ok) this.refocus();
    return ok;
  }
}

export function liveScreen(): Screen {
  const layer = new Layer('live');
  const catsVp = h('div.cats.vp'), catsTrack = h('div.track', { style: { left: '0', right: '0' } });
  catsVp.appendChild(catsTrack);
  const chVp = h('div.chans.vp'), chTrack = h('div.track', { style: { left: '0', right: '0' } });
  chVp.appendChild(chTrack);
  // the preview: the picture (plays the default version), "num · category", then one button per
  // version under "Quality", the first marked Default
  const pArt = h('div.ppic.f', { tabindex: -1 }), pMeta = h('div.pmeta');
  const pQual = h('div.pqual');
  const pHint = h('div.hint', null, 'OK to watch · Back to return');
  const preview = h('div.preview', null, [pArt, pMeta, h('div.qhead', null, 'Quality'), pQual, pHint]);
  // Matches: competition filters, then the cards grouped Live now / Today / each day
  const mPane = h('div.mpane', { style: { display: 'none' } });
  const el = h('div.screen', { id: 'live' }, [catsVp, chVp, preview, mPane]);
  const panel = new SidePanel(el, false, true);

  let cats: Category[] = [];
  let filters: Filter[] = [];
  const choice: Choice = {};
  /** the chosen values' names, as the filter rows show them */
  const chosen: { [key: string]: string } = {};
  let catOn = 'fav';
  let chans: Channel[] = [];
  let catTimer = 0;

  const catZone = layer.add(new Strip(catsVp, catsTrack, { axis: 'v', gap: 6, margin: 80, onFocus: i => onCat(i) }));
  const chStrip = new Strip(chVp, chTrack, { axis: 'v', margin: 176, remember: false, onFocus: i => showPreview(chans[i]) });
  const chZone = layer.add(new ChannelZone(chStrip));
  let mFilters: HTMLElement | null = null;
  const mZone = layer.add(new FreeZone(mPane, {
    scroller: mPane, margin: 60,
    // a card with several channels: Down goes to its buttons, Up from them back to the card
    onMove: (dir, cur) => {
      if (dir === 'down' && cur.classList.contains('many')) { const b = cur.querySelector('.mch') as HTMLElement | null; if (b) { mZone.focusOn(b); return true; } }
      if (dir === 'up' && cur.classList.contains('mch')) { const c = cur.closest('.mcard') as HTMLElement | null; if (c) { mZone.focusOn(c); return true; } }
      return false;
    },
    onFocus: e => {
      // a filter out of sight in its row: the row slides to it
      if (!mFilters || !e.classList.contains('mfilt')) return;
      const l = e.offsetLeft, r = l + e.offsetWidth;
      if (l < mFilters.scrollLeft) mFilters.scrollLeft = l;
      else if (r > mFilters.scrollLeft + mFilters.clientWidth) mFilters.scrollLeft = r - mFilters.clientWidth;
    },
  }));
  mZone.off = () => mPane.style.display === 'none';
  mZone.links = { left: catZone, right: null };
  // Right from the list (past the star) lands on the picture; Down reaches the qualities.
  // Left (or Back) returns to the channel the preview shows.
  const pvZone = layer.add(new FreeZone(preview, {
    remember: false, first: () => pArt,
    onFocus: el => setHint((el as any).dataset.v || ''),
  }));
  const pvEnter = pvZone.enter.bind(pvZone);
  // from the list: always the picture; given back (from the player): the item left
  pvZone.enter = (dir, from) => {
    if (!dir && !from && pvZone.last && pvZone.last.isConnected) { pvZone.focusOn(pvZone.last); return true; }
    return pvEnter(null, null);
  };
  pvZone.off = () => preview.style.visibility === 'hidden';
  const toList = () => { chZone.resume = true; return chZone; };
  pvZone.links = { left: toList, right: null };
  catZone.links = { right: () => (catOn === MATCHES ? mZone : chZone), left: null };
  chZone.links = { left: catZone, right: pvZone };
  layer.onBack = () => {
    if (layer.active !== pvZone) return false;
    engine.focus(layer, toList(), null, null);
    return true;
  };
  layer.onZone = z => { if (z !== pvZone) setHint(''); markRow(z === pvZone); };

  /** While the preview has the focus, the channel it shows keeps a dim mark in the list. */
  function markRow(on: boolean) {
    const was = chTrack.querySelector('.chrow.on');
    if (was) was.classList.remove('on');
    if (!on) return;
    const w = chStrip.current();
    const row = w ? w.querySelector('.chrow') : null;
    if (row) row.classList.add('on');
  }

  function onCat(i: number) {
    const c = cats[i];
    if (!c) return;
    clearTimeout(catTimer);
    catTimer = window.setTimeout(() => {
      if (catOn === c.id) return;
      catOn = c.id;
      const was = catsTrack.querySelector('.cat.on');
      if (was) was.classList.remove('on');
      const now = catZone.current();
      if (now) now.classList.add('on');
      showCat();
    }, 160);
  }

  /** The open category: Matches' cards, or the channel list and the preview. */
  function showCat(): Promise<void> {
    const m = catOn === MATCHES;
    mPane.style.display = m ? '' : 'none';
    chVp.style.display = m ? 'none' : '';
    if (m) { preview.style.visibility = 'hidden'; return drawMatches(); }
    return loadChannels();
  }

  // ----- Matches
  let mData: MatchesData | null = null;
  let mFilter = 'All';
  /** what Matches shows: the brain's view, or null while Settings › Matches is off */
  async function loadMatches(): Promise<void> {
    const d = await brain().matches(mFilter);
    mData = d.on ? d : null;
  }

  async function drawMatches(): Promise<void> {
    await loadMatches();
    const d = mData;
    // keep the focus on the same filter, card or button
    const had = layer.active === mZone && mZone.current() ? (mZone.current() as HTMLElement).dataset.k || '' : '';
    const top = mPane.scrollTop;
    mPane.innerHTML = '';
    mFilters = null;
    if (!d) return;
    mFilter = d.filter;
    if (d.filters.length > 1) {
      mFilters = h('div.mfilters');
      d.filters.forEach(f => {
        const b = h('div.mfilt.f' + (f === d.filter ? '.on' : ''), { tabindex: -1 }, f);
        b.dataset.k = 'f:' + f;
        mFilters!.appendChild(bind(b, { ok: () => { if (mFilter !== f) { mFilter = f; mPane.scrollTop = 0; drawMatches().then(() => focusKey('f:' + f)); } } }));
      });
      mPane.appendChild(mFilters);
    }
    if (d.stale) mPane.appendChild(h('div.hint.mstale', null, d.stale));
    if (!d.groups.length) {
      const words = d.message || (d.state === 'loading' ? 'Getting the match schedule…' : 'No matches in the next days.');
      const box = h('div.mmsg', null, [txt('div', words)]);
      if (d.state === 'failed') {
        const b = h('div.mretry.f', { tabindex: -1 }, 'Try again');
        b.dataset.k = 'retry';
        box.appendChild(bind(b, { ok: () => { brain().matchesRetry(); toast('Getting the match schedule…'); } }));
      }
      mPane.appendChild(box);
    }
    // 3 cards a row on a 16:9 screen (437 wide), more on a wider one, all the same width
    const pw = mPane.clientWidth || 1360, gap = 24;
    const cols = Math.max(3, Math.floor((pw + gap) / (437 + gap)));
    const cw = Math.floor((pw - gap * (cols - 1)) / cols);
    d.groups.forEach(g => {
      mPane.appendChild(txt('div.mgroup', g.title));
      const grid = h('div.mgrid');
      g.cards.forEach((c, i) => {
        const card = matchCard(c);
        card.style.width = cw + 'px';
        if (i % cols === cols - 1) card.style.marginRight = '0';
        grid.appendChild(card);
      });
      mPane.appendChild(grid);
    });
    mPane.scrollTop = top;
    if (had) focusKey(had);
  }

  function focusKey(k: string) {
    const all = mPane.querySelectorAll('.f');
    for (let i = 0; i < all.length; i++) {
      if ((all[i] as HTMLElement).dataset.k === k) { mZone.focusOn(all[i] as HTMLElement); return; }
    }
    if (layer.active === mZone) mZone.enter(null, null);
  }

  /** A card: OK plays its first channel; with several, a button for each under the teams. */
  function matchCard(c: MatchCard): HTMLElement {
    const many = c.chans.length > 1;
    const head = h('div.mtop', null, [txt('span.mcomp', c.competition), c.live ? h('span.mlive', null, 'LIVE') : txt('span.mtime', c.time)]);
    const foot = h('div.mfoot');
    if (many) {
      c.chans.forEach(ch => {
        const b = h('div.mch.f', { tabindex: -1 }, '▶ ' + ch.name);
        b.dataset.k = 'h:' + c.id + ':' + ch.id;
        foot.appendChild(bind(b, { ok: () => play(c, ch.id) }));
      });
    } else {
      foot.appendChild(txt('span.mch1', c.chans.length ? '▶ ' + c.chans[0].name : ''));
      foot.appendChild(txt('span.mnote', c.note || (c.chans.length ? 'OK opens the channel' : '')));
    }
    const card = h('div.mcard' + (c.chans.length ? '.f' : '.f.none') + (many ? '.many' : ''), { tabindex: -1 }, [head, team(c.home, c.homeIni, c.homeLogo), team(c.away, c.awayIni, c.awayLogo), foot]);
    card.dataset.k = 'c:' + c.id;
    return bind(card, { ok: () => { if (c.chans.length) play(c, c.chans[0].id); else toast('Not in your channels'); } });
  }

  function play(c: MatchCard, id: string) {
    app.go('player', { id, list: c.chans.map(x => x.id) });
  }

  /** The categories with Matches pinned first while it is on. */
  function withMatches(list: Category[]): Category[] {
    return mData ? ([{ id: MATCHES, name: 'Matches', count: mData.live }] as Category[]).concat(list) : list;
  }

  function drawCats(keep: number) {
    const items = cats.map(c => c.id === MATCHES ? ({
      size: 69, focusable: true,
      render: () => {
        // "● 2 live" while matches are on now
        const side = c.count ? h('small.mlivec', null, [h('span.mdot'), txt('span', c.count + ' live')]) : h('small');
        const b = h('div.cat.f' + (c.id === catOn ? '.on' : ''), { tabindex: -1 }, [txt('span.name', c.name), side]);
        return bind(b, { ok: () => { catOn = c.id; showCat().then(() => engine.focus(layer, mZone, 'right', null)); } });
      },
    }) : ({
      size: 69, focusable: true,
      render: () => {
        const b = h('div.cat.f' + (c.id === catOn ? '.on' : ''), { tabindex: -1 }, [txt('span.name', c.name), h('small', null, String(c.count))]);
        return bind(b, { ok: () => { catOn = c.id; loadChannels().then(() => engine.focus(layer, chZone, 'right', null)); } });
      },
    }));
    const head = { size: 69, focusable: false, render: () => h('div.listhead', null, 'Filter') };
    const frows = filters.map(f => ({
      size: 69, focusable: true,
      render: () => {
        const v = choice[f.key];
        const b = h('div.cat.f', { tabindex: -1 }, [h('span.name', null, f.name), h('small', null, v ? chosen[f.key] || v : 'All')]);
        return bind(b, { ok: () => openFilter(f) });
      },
    }));
    catZone.setItems(items.concat(filters.length ? [head] : []).concat(frows), keep);
  }

  /** The values with their counts among what the other chosen filters leave. */
  async function openFilter(f: Filter) {
    const values = await brain().filterValues('live', f.key, choice);
    if (!here() || engine.top() !== layer) return; // left, or something else opened, meanwhile
    const cur = choice[f.key] || '';
    panel.open(f.name, ([{ kind: 'opt', title: 'All', on: !cur, ok: () => { pick(f, ''); } }] as PanelItem[]).concat(values.map(v => ({ kind: 'opt' as const, title: v.name, side: String(v.count), on: v.id === cur, ok: () => { pick(f, v.id, v.name); } }))));
  }

  async function pick(f: Filter, v: string, label = '') {
    if (v) { choice[f.key] = v; chosen[f.key] = label; } else delete choice[f.key];
    panel.close();
    const keep = catZone.index;
    cats = withMatches(await brain().liveCategories(choice));
    drawCats(keep);
    await showCat();
    engine.restore(layer);
  }

  // Each load has a number: an older one's answer arriving late (moving fast through the
  // categories) is dropped, so the list always shows the category the focus landed on.
  let loadNo = 0;
  async function loadChannels(keep = -1, id = '') {
    const mine = ++loadNo;
    const got = await brain().channels(catOn, choice);
    if (mine !== loadNo) return;
    if (id) { const i = got.map(c => c.id).indexOf(id); if (i >= 0) keep = i; }
    keep = Math.min(keep, got.length - 1);
    chans = got;
    // the "No favourites yet" / "No channels here" sentence of an earlier list goes
    const old = chTrack.querySelector('.empty');
    if (old) old.remove();
    chStrip.setItems(chans.map(c => ({
      size: 101, focusable: true,
      render: () => {
        // drawn again while the preview has the focus (a star changed, back from the player): keep the mark
        const mark = layer.active === pvZone && !!shown && shown.id === c.id;
        const row = h('div.chrow.f' + (mark ? '.on' : ''), { tabindex: -1 }, [h('span.cnum', null, String(c.num)), h('span.sq', { style: { background: c.color } }), txt('span.cname', c.name)]);
        const star = h('div.favb.f' + (c.fav ? '.on' : ''), { tabindex: -1 }, icon(c.fav ? 'star-on' : 'star'));
        bind(row, { ok: () => app.go('player', { id: c.id, list: chans.map(x => x.id) }) });
        bind(star, { ok: () => brain().toggleFavourite(c.id).then(on => { c.fav = on; toast(on ? 'Added to favourites' : 'Removed from favourites'); chStrip.redraw(chans.indexOf(c)); chZone.enter(null, null); refreshCounts(); }) });
        return h('div.chwrap', null, [row, star]);
      },
    })), keep);
    showPreview(chans[keep >= 0 ? keep : 0]);
    if (!chans.length) chTrack.appendChild(h('div.empty', null, catOn === 'fav' ? 'No favourites yet. Press the star next to a channel to add it here.' : 'No channels here.'));
  }

  async function refreshCounts() {
    const was = cats, i = catZone.index;
    cats = withMatches(await brain().liveCategories(choice));
    // the same category or filter, wherever it is in the new list
    const keep = i < 0 || i >= was.length ? i + (i < 0 ? 0 : cats.length - was.length) : Math.max(0, cats.map(c => c.id).indexOf(was[i].id));
    const active = layer.active;
    drawCats(keep);
    if (active === chZone) chZone.enter(null, null);
  }

  let shown: Channel | undefined;
  function showPreview(c: Channel | undefined) {
    preview.style.visibility = c ? '' : 'hidden';
    // the same channel drawn again (the list came back after the player): keep what is there,
    // so a focused quality button stays where it is
    const same = !!c && !!shown && shown.id === c.id && shown.versions.join('|') === c.versions.join('|');
    shown = c;
    if (c) pMeta.textContent = String(c.num) + ' · ' + c.catName;
    if (!c || same) return;
    pArt.innerHTML = '';
    const a = art(c.color, c.name, c.logo);
    pArt.appendChild(a);
    bind(pArt, { ok: () => { if (shown) app.go('player', { id: shown.id, list: chans.map(x => x.id) }); } });
    pQual.innerHTML = '';
    c.versions.forEach((v, i) => {
      const b = h('div.qbtn.f' + (i === 0 ? '.def' : ''), { tabindex: -1 }, i === 0 ? [txt('span', v), h('small', null, 'Default')] : [txt('span', v)]);
      b.dataset.v = v;
      pQual.appendChild(bind(b, { ok: () => app.go('player', { id: c.id, list: chans.map(x => x.id), version: v }) }));
    });
    setHint('');
  }

  /** "OK to watch in <quality> · Back to return": the focused quality, else the default */
  function setHint(v: string) {
    const d = v || (shown && shown.versions.length ? shown.versions[0] : '');
    pHint.textContent = (d ? 'OK to watch in ' + d : 'OK to watch') + ' · Back to return';
  }

  const here = () => !!app.cur && app.cur.name === 'live';
  // a change while Live TV is hidden is drawn once, when it is shown again
  let stale = false;
  app.onChange(() => {
    if (!loaded) return;
    if (here()) redraw(); else stale = true;
  });

  /** A star changed in the player: draw the rows again, the focus staying where it was. */
  function redraw() {
    const keep = chStrip.index;
    // Settings › Matches may have changed: Matches comes or goes
    loadMatches().then(() => {
      if (catOn === MATCHES && !mData) { catOn = 'fav'; mPane.style.display = 'none'; chVp.style.display = ''; }
      return catOn === MATCHES ? drawMatches() : loadChannels(keep);
    }).then(refreshCounts);
  }

  // after a refresh that changed the lists: the channels again, the focus and the preview on the same one
  let seek = '', staleAll = false;
  app.onRefreshed(async moved => {
    if (!loaded || !moved) return;
    seek = (await moved([seek || (shown ? shown.id : '')]))[0] || '';
    if (here()) await renew(); else staleAll = true;
  });

  async function renew() {
    staleAll = stale = false;
    const to = seek;
    seek = '';
    // the preview keeps what it shows (and the focus on a quality) when it is the same channel
    if (shown && to) shown.id = to; else shown = undefined;
    filters = await brain().liveFilters();
    Object.keys(choice).forEach(k => { if (!filters.some(f => f.key === k)) delete choice[k]; });
    await loadMatches();
    const now = withMatches(await brain().liveCategories(choice));
    const listed = (l: Category[]) => l.some(c => c.id === catOn);
    if (listed(cats) && !listed(now)) { const c = now.filter(x => x.id !== MATCHES)[0]; if (c) catOn = c.id; }
    if (catOn === MATCHES) await drawMatches(); else await loadChannels(chStrip.index, to);
    chZone.resume = layer.active === chZone;
    await refreshCounts();
    chZone.resume = layer.active === chZone;
    if (here() && engine.top() === layer && layer.active !== app.topZone) engine.restore(layer);
  }

  // the schedule or a logo arrived, or a minute passed (live now, kick-off times): draw again
  const matchesMoved = () => {
    if (!loaded) return;
    if (!here()) { stale = true; return; }
    const on = catOn === MATCHES;
    (on ? drawMatches() : loadMatches()).then(() => {
      const shownLive = cats.length && cats[0].id === MATCHES ? cats[0].count : -1;
      if (!mData !== (shownLive < 0) || (mData && mData.live !== shownLive)) refreshCounts();
    });
  };
  brain().onMatches(matchesMoved);
  window.setInterval(() => { if (here()) matchesMoved(); }, 60000);

  let loaded = false;
  return {
    name: 'live', el, layer, nav: 'live',
    async show() {
      app.solidTop(false);
      if (!loaded) {
        loaded = true;
        const [cs, fs] = await Promise.all([brain().liveCategories(choice), brain().liveFilters(), loadMatches()]);
        cats = withMatches(cs);
        filters = fs;
        // Favourites, then All, come first after Matches (the brain names them; the stand-in says fav, all)
        const at = (id: string, n: number) => { const i = cats.map(c => c.id).indexOf(id); return i >= 0 ? i : n + (mData ? 1 : 0); };
        drawCats(at('fav', 0));
        await loadChannels();
        if (!chans.length) { catOn = 'all'; drawCats(at('all', 1)); await loadChannels(); }
        engine.focus(layer, chans.length ? chZone : catZone, null, null);
        return;
      }
      if (staleAll) await renew();
      engine.restore(layer);
      if (stale) { stale = false; redraw(); }
    },
    leave() { panel.close(); },
  };
}
