// The player overlay, as in the PC app: Back at the top; the title; the time bar (none on
// live channels); buttons with icons (−10s / Pause / +10s, Quality, Episodes and Next episode
// for series; Previous channel / Channels / Next channel / Quality / Favourite for live) and
// Settings alone at the right end. Side panels: Channels, Episodes, Quality, Settings (Audio
// and subtitles, skip marks) and Audio and subtitles, whose Back returns to Settings.
// The controls fade away while playing and come back with any key.
//
// The remote: Play/Pause, Stop, Rewind and Fast-forward; CH+ / CH− change channel on live;
// number keys jump to 0–90%; while the controls are hidden Left/Right jump 10 seconds.
// Holding Left/Right, Rewind/Fast-forward or OK on −10s / +10s seeks faster and faster; the
// video itself jumps once, after the button is let go.

import { h, txt, icon, empty, clock } from '../components/dom.ts';
import type { IconKind } from '../components/dom.ts';
import { Layer, bind, engine } from '../focus/engine.ts';
import type { Key } from '../focus/keys.ts';
import { FreeZone } from '../focus/zones.ts';
import { SidePanel, toast } from '../components/overlays.ts';
import type { PanelItem } from '../components/overlays.ts';
import { brain, player, platform } from '../services.ts';
import type { PlayInfo, SkipOffer } from '../services.ts';
import { app } from '../app.ts';
import type { Screen } from '../app.ts';

const HIDE_MS = 4000;
const SAVE_MS = 10000;

const TAP_S = 10;          // a short press
const HOLD_SLOW = 20;      // seconds of film per second held, at the start of a hold
const HOLD_RAMP_MS = 5000; // full speed after this long
const HOLD_CROSS_S = 20;   // full speed crosses the whole film in this many seconds
const HOLD_END_S = 10;     // a hold stops this long before the end
const SETTLE_MS = 300;     // the video jumps this long after the button is let go
const LOST_MS = 800;       // no repeat and no key-up for this long: taken as let go
const PAIR_MS = 80;        // remotes that send up + down pairs while held: a gap this short is a hold

export function playerScreen(): Screen {
  const layer = new Layer('player');
  const vtext = h('span');
  const video = h('div.pvideo', null, [h('i'), vtext]);
  const shade = h('div.pshade.pui');
  const backB = h('button.pbtn.slim.f', { tabindex: -1 }, [icon('back'), 'Back']);
  const backRow = h('div.pback.pui', null, backB);
  const kicker = h('div.kicker'), title = h('h1');
  const top = h('div.ptop.pui', null, [kicker, title]);
  const tLeft = h('span'), tRight = h('span'), barFill = h('b'), knob = h('i.knob');
  // the time bar takes the focus (Up from the buttons), and Left / Right move 10 seconds, as on the PC
  const seekEl = h('span.seek.f', { tabindex: -1 }, [h('span.bar', null, barFill), knob]);
  const timeRow = h('div.ptime', null, [tLeft, seekEl, tRight]);
  const controls = h('div.pcontrols');
  const bottom = h('div.pbottom.pui', null, [timeRow, controls]);
  const skipB = h('button.pbtn.skip.f', { tabindex: -1, hidden: true });
  const skipBox = h('div.pskip', null, skipB);
  const errBox = h('div.perror', { hidden: true });
  const buffer = h('div.pbuffer', { hidden: true });
  // subtitles: the TV's player does not draw them, so the screen does
  const subs = h('div.psubs');
  const el = h('div', { id: 'player' }, [video, shade, buffer, subs, top, backRow, bottom, skipBox, errBox]);
  const panel = new SidePanel(el, true);
  // keys go to the panel while it is open, so closing it starts the fade-away clock again
  panel.onClose = () => showUi();

  const topZone = layer.add(new FreeZone(backRow));
  const seekZone = layer.add(new FreeZone(timeRow, {
    onMove: (dir) => {
      if (dir !== 'left' && dir !== 'right') return false;
      seekPress(dir === 'right' ? 1 : -1, dir);
      return true;
    },
  }));
  const ctlZone = layer.add(new FreeZone(controls, { remember: false }));
  const skipZone = layer.add(new FreeZone(skipBox));
  const errZone = layer.add(new FreeZone(errBox, { remember: false }));
  skipZone.off = () => skipB.hidden;
  errZone.off = () => errBox.hidden;
  seekZone.off = () => timeRow.hidden || !errBox.hidden;
  ctlZone.off = () => !errBox.hidden;
  topZone.links = { down: () => (errBox.hidden ? ctlZone : errZone) };

  let p: PlayInfo | null = null;
  let list: string[] = [];
  let uiShown = true;
  let hideTimer = 0, saveTimer = 0;
  let offer: SkipOffer | null = null;
  let markStart = -1;
  let showing = false;
  const pl = () => player();

  bind(backB, { ok: () => app.back() });

  // ------------------------------------------------------------ controls
  function btn(label: string, ic: IconKind | null, ok: () => void, after = false, id = ''): HTMLElement {
    const b = h('button.pbtn.f', { tabindex: -1, 'data-b': id || label }, after ? [label, ic ? icon(ic, 'after') : null] : [ic ? icon(ic) : null, label]);
    return bind(b, { ok });
  }

  /** −10s / +10s: OK jumps 10 seconds, holding OK keeps going until it is let go */
  function seekBtn(label: string, ic: IconKind, dir: 1 | -1): HTMLElement {
    return bind(btn(label, ic, () => {}), {
      ok: () => { seekPress(dir, null); seekLetGo(); },
      hold: () => {
        seekPress(dir, null);
        clearTimeout(seekTimer); // OK sends no repeats: the key-up ends it
        clearInterval(okTimer);
        okTimer = window.setInterval(seekOn, 100);
      },
    });
  }

  function drawControls(keep?: string) {
    if (!p) return;
    const want = keep || (document.activeElement && controls.contains(document.activeElement) ? (document.activeElement as HTMLElement).getAttribute('data-b') : null);
    empty(controls);
    const add = (b: HTMLElement) => controls.appendChild(b);
    if (p.kind === 'live') {
      const c = p.channel!;
      add(btn('Previous channel', 'prev', () => zap(-1)));
      add(btn('Channels', 'list', openChannels));
      add(btn('Next channel', 'next', () => zap(1), true));
      if (p.versions.length > 1) add(btn('Quality', 'layers', openQuality));
      add(btn(c.fav ? 'Favourite' : 'Add to favourites', c.fav ? 'star-on' : 'star', toggleFav, false, 'fav'));
    } else {
      add(seekBtn('−10s', 'rewind', -1));
      add(btn(pl().paused() ? 'Play' : 'Pause', pl().paused() ? 'play' : 'pause', toggle, false, 'toggle'));
      add(seekBtn('+10s', 'forward', 1));
      if (p.versions.length > 1) add(btn('Quality', 'layers', openQuality));
      if (p.kind === 'episode') {
        add(btn('Episodes', 'list', openEpisodes));
        add(btn('Next episode', 'next', nextEpisode, true));
      }
    }
    add(h('span.spacer'));
    add(btn('Settings', 'gear', openSettings));
    timeRow.hidden = p.kind === 'live';
    if (want) {
      const t = controls.querySelector(`[data-b="${want}"]`) as HTMLElement;
      if (t) ctlZone.focusOn(t);
    }
  }

  function defaultFocus() {
    if (!errBox.hidden) { errZone.last = null; engine.focus(layer, errZone, null, null); return; }
    const t = controls.querySelector(p && p.kind === 'live' ? '[data-b="Channels"]' : '[data-b="toggle"]') as HTMLElement;
    engine.focus(layer, ctlZone, null, null);
    if (t) ctlZone.focusOn(t);
  }

  // ------------------------------------------------------------ showing and hiding the controls
  function showUi() {
    if (!uiShown) { uiShown = true; el.classList.remove('hideui'); }
    clearTimeout(hideTimer);
    hideTimer = window.setTimeout(() => {
      if (!p || pl().paused() || panel.isOpen || !errBox.hidden) return;
      uiShown = false; el.classList.add('hideui');
    }, HIDE_MS);
  }

  // ------------------------------------------------------------ the clock
  function paintTime() {
    if (!p || p.kind === 'live') return;
    const pos = seeking ? seeking.target : pl().position(), len = pl().length() || p.length;
    tLeft.textContent = clock(pos);
    tRight.textContent = clock(len);
    const pct = (len ? Math.min(100, pos / len * 100) : 0).toFixed(2) + '%';
    barFill.style.width = pct;
    knob.style.left = pct;
  }

  let offerAsk = 0;
  let autoSkip = false;
  function checkSkip() {
    if (!p || p.kind === 'live') return;
    const mine = ++offerAsk;
    brain().skipOffer(p.id, pl().position()).then(o => {
      if (mine !== offerAsk) return;
      const was = offer ? offer.label : '';
      // Settings › Skip intro automatically: jump past the marked intro, as on the PC
      if (o && o.label === 'Skip intro' && autoSkip) {
        pl().seek(o.to);
        paintTime();
        toast('Intro skipped');
        o = null;
      }
      offer = o;
      skipB.hidden = !o;
      if (o && o.label !== was) skipB.textContent = o.label;
      if (!o && document.activeElement === skipB) defaultFocus();
    });
  }

  function save() {
    if (!p || p.kind === 'live') return;
    brain().savePosition(p.id, pl().position(), pl().length() || p.length);
  }

  // ------------------------------------------------------------ playing
  async function start(id: string, version?: string) {
    seekDrop();
    if (p) save();
    panel.close();
    p = await brain().play(id, version);
    brain().settings().then(s => { autoSkip = s.autoskip === 'On'; });
    errBox.hidden = true;
    video.classList.remove('dead');
    el.classList.toggle('standin', pl().standIn);
    video.hidden = !pl().standIn;
    video.style.background = `linear-gradient(170deg, ${p.color}, #1B2433 60%, #0B0B0F)`;
    vtext.textContent = p.videoTitle;
    empty(kicker);
    if (p.kind === 'live') kicker.appendChild(h('span.livebadge', null, 'Live'));
    kicker.appendChild(document.createTextNode(p.kicker));
    empty(title); title.appendChild(txt('span', p.title));
    offer = null; skipB.hidden = true; markStart = -1;
    subtitle('', 0);
    buffer.hidden = false;
    pl().open(p.url, p.start, p.length);
    if (p.start > 0) toast('Resuming from ' + clock(p.start));
    platform().screenSaver(false);
    clearInterval(saveTimer);
    saveTimer = window.setInterval(save, SAVE_MS);
    drawControls();
    paintTime();
    defaultFocus();
    showUi();
  }

  function toggle() {
    if (!p) return;
    if (p.kind === 'live') { toast('Live channels cannot be paused'); return; }
    if (pl().paused()) pl().play(); else { pl().pause(); save(); }
    drawControls('toggle');
    showUi();
  }

  // ------------------------------------------------------------ seeking
  // The bar and the time move at once; the video jumps once, after the button is let go, so
  // the TV does not load every point on the way.
  interface Seeking {
    dir: 1 | -1;
    /** the arrow or media key pressed; null for OK on −10s / +10s */
    key: Key | null;
    target: number;
    /** where this press began, when, and when it last moved */
    from: number; since: number; last: number;
    /** let go at (0: still down) */
    upAt: number;
  }
  let seeking: Seeking | null = null;
  let seekTimer = 0, okTimer = 0;
  const seekLen = () => pl().length() || (p ? p.length : 0);

  function seekShow() {
    if (!seeking) return;
    showUi();
    paintTime();
    toast(clock(seeking.target));
  }

  /** a key press, or its repeat while held */
  function seekPress(dir: 1 | -1, key: Key | null) {
    if (!p || p.kind === 'live') return;
    const now = Date.now();
    const s = seeking;
    if (s && s.dir === dir && s.key === key && key && (!s.upAt || now - s.upAt < PAIR_MS)) {
      s.upAt = 0;
      // held: the focus goes to the bar, so Left / Right go on seeking after it is let go
      if ((key === 'left' || key === 'right') && layer.active !== seekZone) engine.focus(layer, seekZone, null, null);
      seekOn();
    } else {
      const from = s ? s.target : pl().position();
      const len = seekLen();
      const to = Math.max(0, from + dir * TAP_S);
      offerAsk++; // an answer still on its way is about the old place
      clearInterval(okTimer);
      seeking = { dir, key, target: len ? Math.min(len - 1, to) : to, from, since: now, last: now, upAt: 0 };
      seekShow();
    }
    clearTimeout(seekTimer);
    seekTimer = window.setTimeout(seekCommit, LOST_MS);
  }

  /** a hold moves on: slow at first, full speed after HOLD_RAMP_MS */
  function seekOn() {
    const s = seeking;
    if (!s) return;
    const now = Date.now(), len = seekLen();
    const full = Math.max(HOLD_SLOW, len / HOLD_CROSS_S);
    const t = Math.min(1, (now - s.since) / HOLD_RAMP_MS);
    // the wait before the first repeat does not count as a leap
    const step = (HOLD_SLOW + (full - HOLD_SLOW) * t * t) * Math.min(250, now - s.last) / 1000;
    s.last = now;
    if (s.dir < 0) s.target = Math.max(0, s.target - step);
    else s.target = len ? Math.min(Math.max(s.from, len - HOLD_END_S), s.target + step) : s.target + step;
    seekShow();
  }

  function seekLetGo() {
    if (!seeking || seeking.upAt) return;
    seeking.upAt = Date.now();
    clearInterval(okTimer);
    clearTimeout(seekTimer);
    seekTimer = window.setTimeout(seekCommit, SETTLE_MS);
  }

  /** the video goes where the bar is */
  function seekCommit() {
    const s = seeking;
    seekDrop();
    if (!s || !p) return;
    pl().seek(s.target);
    paintTime();
  }

  function seekDrop() {
    clearInterval(okTimer);
    clearTimeout(seekTimer);
    seeking = null;
  }
  document.addEventListener('keyup', seekLetGo, true);
  window.addEventListener('blur', seekLetGo); // the key-up may never come

  async function zap(step: number) {
    if (!p || p.kind !== 'live') return;
    if (!list.length) list = (await brain().channels('all', {})).map(c => c.id);
    const i = list.indexOf(p.id);
    const next = list[(i + step + list.length) % list.length];
    if (next) start(next);
  }

  async function nextEpisode() {
    if (!p) return;
    const n = await brain().nextEpisode(p.id);
    if (!n) { toast('This is the last episode'); return; }
    start(n);
  }

  function toggleFav() {
    if (!p || !p.channel) return;
    const c = p.channel;
    brain().toggleFavourite(c.id).then(on => {
      c.fav = on;
      toast(on ? 'Added to favourites' : 'Removed from favourites');
      drawControls('fav');
      app.changed();
    });
  }

  function failed() {
    if (!p) return;
    seekDrop();
    buffer.hidden = true;
    video.classList.add('dead');
    empty(errBox);
    const again = btn('Try again', null, () => { toast('Trying again…'); start(p!.id, p!.version); });
    // a channel's versions, or a film's copies
    const other = p.kind !== 'episode' && p.versions.length > 1 ? btn('Try another version', null, () => {
      const i = p!.versions.indexOf(p!.version);
      const v = p!.versions[(i + 1) % p!.versions.length];
      toast('Trying ' + v);
      start(p!.id, v);
    }) : null;
    const back = btn('Back', null, () => app.back());
    errBox.appendChild(h('h1', null, 'This stream isn’t playing'));
    // the player's own reason when it gave one; the mockup's sentence would then be a guess
    const why = pl().why();
    errBox.appendChild(h('div.meta', null, why ? p.title : `${p.title} · the provider did not answer.`));
    if (why) errBox.appendChild(h('div.why', null, why));
    errBox.appendChild(h('div.btns', null, [again, other, back]));
    errBox.hidden = false;
    bottom.classList.add('dim');
    el.classList.remove('hideui'); uiShown = true;
    defaultFocus();
  }

  // ------------------------------------------------------------ panels
  async function openChannels() {
    if (!p || !p.channel) return;
    const chans = await brain().channels(p.catName ? p.catName : 'all', {});
    panel.onBack = () => panel.close();
    panel.open(p.catName || 'Channels', chans.map(c => ({ kind: 'opt' as const, num: String(c.num), title: c.name, on: c.id === p!.id, ok: () => { list = chans.map(x => x.id); start(c.id); } })));
  }

  function openQuality() {
    if (!p) return;
    panel.onBack = () => panel.close();
    panel.open('Quality', p.versions.map(v => ({ kind: 'opt' as const, title: v, side: v === p!.version ? 'Selected' : '', on: v === p!.version, ok: () => { if (v !== p!.version) { toast('Trying ' + v); start(p!.id, v); } else panel.close(); } })));
  }

  async function openEpisodes() {
    if (!p || !p.seriesId) return;
    const d = await brain().detail(p.seriesId);
    const items: PanelItem[] = [];
    const order = [p.season!].concat(d.seasons.map(s => s.num).filter(n => n !== p!.season));
    for (const sn of order) {
      const s = d.seasons.find(x => x.num === sn);
      if (!s) continue;
      if (sn !== p.season) items.push({ kind: 'head', title: 'Season ' + sn });
      s.episodes.forEach(e => {
        const cur = e.id === p!.id;
        items.push({ kind: 'opt', num: String(e.num), title: e.title, side: cur ? 'Playing' : '', on: cur, ok: () => { if (!cur) start(e.id); else panel.close(); } });
      });
    }
    if (!items.length) items.push({ kind: 'note', title: 'The episode list has not arrived yet.' });
    panel.onBack = () => panel.close();
    panel.open('Season ' + p.season, items);
  }

  async function openSettings() {
    if (!p) return;
    const items: PanelItem[] = [{ kind: 'opt', title: 'Audio and subtitles', ok: openTracks }];
    if (p.kind !== 'live') {
      if (p.kind === 'episode') items.push({ kind: 'opt', title: markStart < 0 ? 'Mark intro' : 'Mark intro end', ok: markIntro });
      items.push({ kind: 'opt', title: 'Mark outro', ok: markOutro });
      if (await brain().hasMarks(p.id)) items.push({ kind: 'opt', title: 'Clear marks', ok: () => brain().clearMarksOf(p!.id).then(() => { toast('Marks cleared'); panel.close(); checkSkip(); }) });
    }
    panel.onBack = () => panel.close();
    panel.open('Settings', items, 0);
  }

  function openTracks() {
    const t = pl().tracks();
    const items: PanelItem[] = t.audio.map(a => ({ kind: 'opt' as const, title: a.label, side: a.id === t.audioOn ? 'Selected' : '', on: a.id === t.audioOn, ok: () => { pl().setAudio(a.id); toast('Audio: ' + a.label); openTracks(); } }));
    items.push({ kind: 'head', title: 'Subtitles' });
    // "Off" is the screen's own choice, first under Subtitles
    const off = t.subsOn === null;
    items.push({ kind: 'opt', title: 'Off', side: off ? 'Selected' : '', on: off, ok: () => { pl().setSubs(null); toast('Subtitles: Off'); openTracks(); } });
    t.subs.forEach(s => items.push({ kind: 'opt', title: s.label, side: s.id === t.subsOn ? 'Selected' : '', on: s.id === t.subsOn, ok: () => { pl().setSubs(s.id); toast('Subtitles: ' + s.label); openTracks(); } }));
    // Back in Audio and subtitles returns to Settings
    panel.onBack = () => openSettings();
    panel.open('Audio', items);
  }

  async function markIntro() {
    if (!p) return;
    const pos = Math.floor(pl().position());
    if (markStart < 0) { markStart = pos; toast(await brain().setMark(p.id, 'intro', pos)); }
    else { toast(await brain().setMark(p.id, 'introEnd', pos)); markStart = -1; }
    panel.close();
    checkSkip();
  }

  async function markOutro() {
    if (!p) return;
    toast(await brain().setMark(p.id, 'outro', Math.floor(pl().position())));
    panel.close();
    checkSkip();
  }

  bind(skipB, {
    ok: () => {
      if (!offer || !p) return;
      if (offer.next) nextEpisode();
      else if (offer.to) { pl().seek(offer.to); paintTime(); }
      else app.back();
      skipB.hidden = true;
      defaultFocus();
    },
  });

  // ------------------------------------------------------------ player events
  let subTimer = 0;
  function subtitle(text: string, ms: number) {
    clearTimeout(subTimer);
    subs.textContent = text; // white-space: pre-line keeps the line breaks
    if (text) subTimer = window.setTimeout(() => { subs.textContent = ''; }, ms);
  }

  let wired = false;
  let lastPaused = true;
  function wire() {
    if (wired) return;
    wired = true;
    pl().on('time', () => {
      if (!showing) return;
      buffer.hidden = true;
      paintTime();
      if (!seeking) checkSkip();
      // Play / Pause follows what the player is doing
      if (p && p.kind !== 'live' && pl().paused() !== lastPaused) { lastPaused = pl().paused(); drawControls(); }
    });
    pl().onSubtitle((text, ms) => { if (showing) subtitle(text, ms); });
    pl().on('buffering', () => { if (showing) buffer.hidden = false; });
    pl().on('error', () => { if (showing) failed(); });
    pl().on('ended', () => {
      if (!showing || !p) return;
      seekDrop();
      save();
      if (p.kind === 'episode') brain().nextEpisode(p.id).then(n => { if (n) start(n); else app.back(); });
      else app.back();
    });
    platform().onBackground(hidden => {
      if (!showing || !p) return;
      if (hidden) { seekCommit(); if (p.kind !== 'live') { pl().pause(); save(); drawControls(); } }
    });
  }

  // ------------------------------------------------------------ the remote
  layer.onKey = (k: Key) => {
    if (!p) return false;
    const wasHidden = !uiShown;
    showUi();
    // a held key goes on seeking, wherever the focus is
    if (seeking && k === seeking.key && (k === 'left' || k === 'right')) { seekPress(seeking.dir, k); return true; }
    switch (k) {
      case 'playPause': toggle(); return true;
      case 'play': if (p.kind !== 'live' && pl().paused()) toggle(); return true;
      case 'pause': if (p.kind !== 'live' && !pl().paused()) toggle(); else if (p.kind === 'live') toast('Live channels cannot be paused'); return true;
      case 'stop': app.back(); return true;
      case 'rewind': seekPress(-1, k); return true;
      case 'fastForward': seekPress(1, k); return true;
      case 'channelUp': zap(1); return true;
      case 'channelDown': zap(-1); return true;
      // headphones' and the remote's track buttons (not in the mockup): channels on live TV,
      // the next episode on a series
      case 'next': if (p.kind === 'live') zap(1); else if (p.kind === 'episode') nextEpisode(); return true;
      case 'previous': if (p.kind === 'live') zap(-1); return true;
    }
    if (k >= '0' && k <= '9' && k.length === 1) {
      if (p.kind === 'live') return true;
      const len = pl().length() || p.length;
      seekDrop();
      pl().seek(len * Number(k) / 10);
      paintTime();
      toast(`${Number(k) * 10}% · ${clock(pl().position())}`);
      return true;
    }
    if (wasHidden) {
      // Back leaves the player at once, as on the PC
      if (k === 'back') return false;
      // the first key while the controls are hidden only brings them back, except
      // Left / Right, which jump 10 seconds as on the PC
      if (k === 'left' || k === 'right') { if (p.kind === 'live') zap(k === 'right' ? 1 : -1); else seekPress(k === 'right' ? 1 : -1, k); }
      if (offer && !skipB.hidden && (k === 'ok')) { engine.focus(layer, skipZone, null, null); }
      return true;
    }
    return false;
  };

  layer.onBack = () => false; // Back leaves the player (the app's history)

  return {
    name: 'player', el, layer, bare: true,
    // `version`: a quality pressed in Live TV's preview (none: the default)
    show(arg: { id: string; list?: string[]; version?: string }, back: boolean) {
      showing = true;
      wire();
      if (back && p) { engine.restore(layer); return; }
      list = arg.list || [];
      el.classList.remove('hideui'); uiShown = true;
      bottom.classList.remove('dim');
      start(arg.id, arg.version);
    },
    leave() {
      seekCommit();
      save();
      showing = false;
      clearTimeout(hideTimer);
      clearInterval(saveTimer);
      panel.close();
      pl().stop();
      subtitle('', 0);
      platform().screenSaver(true);
      p = null;
      app.changed();
    },
  };
}

