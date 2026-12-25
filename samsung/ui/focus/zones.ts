// The three kinds of zone the screens are made of:
//   FreeZone  a few elements that are all in the page (buttons, the top menu, a form, a menu);
//             moves by the nearest-in-that-direction rule, can scroll a box to keep the focus seen
//   Strip     a long row or column of items where only those near the view exist in the page
//             (Home rows, channel lists, episode lists, panel lists)
//   Grid      a long grid where only the rows near the view exist (Movies, Series, My list)

import { setFocus, nearest, rectOf, score } from './engine.ts';
import type { Zone, Dir, Rect } from './engine.ts';

function shown(el: HTMLElement): boolean {
  if (!el.isConnected || el.hasAttribute('disabled')) return false;
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0;
}

/** Runs `f` once, as soon as `el` can be seen (has a size). A list changed while its screen is
 *  hidden measures 0 and cannot tell what is in view; it puts itself right through this. */
function whenSeen(el: HTMLElement, f: () => void) {
  const ro = new ResizeObserver(() => {
    if (!el.clientWidth || !el.clientHeight) return;
    ro.disconnect();
    f();
  });
  ro.observe(el);
}

export interface FreeOptions {
  /** the focusable elements; default: every `.f` inside the zone that is shown */
  items?: () => HTMLElement[];
  /** come back to the last focused element when re-entered (default true) */
  remember?: boolean;
  /** the element to start on; default the first */
  first?: () => HTMLElement | null;
  /** a box with overflow hidden whose scrollTop keeps the focus in view */
  scroller?: HTMLElement;
  margin?: number;
  /** Left/Right may move to an element on another line (default: no, the line's end is the end) */
  wrap?: boolean;
  onFocus?: (el: HTMLElement) => void;
  /** a move inside the zone, before it happens; return true to take it over */
  onMove?: (dir: Dir, el: HTMLElement) => boolean;
}

export class FreeZone implements Zone {
  el: HTMLElement;
  last: HTMLElement | null = null;
  links?: Zone['links'];
  off?: () => boolean;
  private o: FreeOptions;
  constructor(el: HTMLElement, o: FreeOptions = {}) { this.el = el; this.o = o; }

  items(): HTMLElement[] {
    if (this.o.items) return this.o.items().filter(shown);
    const out: HTMLElement[] = [];
    const all = this.el.querySelectorAll('.f');
    for (let i = 0; i < all.length; i++) if (shown(all[i] as HTMLElement)) out.push(all[i] as HTMLElement);
    return out;
  }

  current(): HTMLElement | null {
    return this.last && this.last.isConnected ? this.last : null;
  }

  focusEl(el: HTMLElement) {
    this.last = el;
    this.keepInView(el);
    setFocus(el);
    if (this.o.onFocus) this.o.onFocus(el);
  }

  keepInView(el: HTMLElement) {
    const s = this.o.scroller;
    if (!s) return;
    const m = this.o.margin === undefined ? 24 : this.o.margin;
    const er = el.getBoundingClientRect(), sr = s.getBoundingClientRect();
    if (er.top < sr.top + m) s.scrollTop -= sr.top + m - er.top;
    else if (er.bottom > sr.bottom - m) s.scrollTop += er.bottom - (sr.bottom - m);
  }

  move(dir: Dir): boolean {
    const cur = this.current();
    if (!cur) return false;
    if (this.o.onMove && this.o.onMove(dir, cur)) return true;
    const list = this.items().filter(x => x !== cur);
    const next = nearest(rectOf(cur), list, dir, !!this.o.wrap);
    if (!next || score(rectOf(cur), rectOf(next), dir, !!this.o.wrap) === Infinity) return false;
    this.focusEl(next);
    return true;
  }

  enter(dir: Dir | null, from: Rect | null): boolean {
    const list = this.items();
    if (!list.length) return false;
    let t: HTMLElement | null = null;
    const remember = this.o.remember !== false;
    if (remember && this.last && list.indexOf(this.last) >= 0) t = this.last;
    if (!t && from && dir) t = nearest(from, list, dir, true) || nearest(from, list, null);
    if (!t && this.o.first) t = this.o.first();
    if (!t || list.indexOf(t) < 0) t = list[0];
    this.focusEl(t);
    return true;
  }

  /** Focus a given element of this zone directly. */
  focusOn(el: HTMLElement) { this.focusEl(el); }
}

// ---------------------------------------------------------------- Strip

export interface StripItem {
  /** length along the strip (px) */
  size: number;
  /** false for headings and notes inside a list */
  focusable: boolean;
  render(): HTMLElement;
}

export interface StripOptions {
  axis: 'h' | 'v';
  gap?: number;
  /** distance kept between the focused item and the edge when scrolling (px) */
  margin?: number;
  /** length of the visible part (px); default: the viewport's own size */
  length?: number;
  /** ms for the slide when scrolling (the PC: 300 ms on rows), 0 = jump */
  slide?: number;
  /** come back to the last focused item when re-entered (default true) */
  remember?: boolean;
  onFocus?: (i: number) => void;
}

/** One-dimensional list that keeps only the items near the view in the page. */
export class Strip implements Zone {
  el: HTMLElement;
  track: HTMLElement;
  items: StripItem[] = [];
  index = -1;
  pos = 0;
  links?: Zone['links'];
  off?: () => boolean;
  private offs: number[] = [];
  private total = 0;
  private live = new Map<number, HTMLElement>();
  private o: StripOptions;
  private size = 0;      // the viewport's length, measured once (reading it on every key costs a layout)
  private later = 0;     // tiles to add once the slide has finished
  private waiting = false; // changed while hidden: placed and drawn when it is seen

  constructor(viewport: HTMLElement, track: HTMLElement, o: StripOptions) {
    this.el = viewport; this.track = track; this.o = o;
    track.style.position = 'absolute';
    if (o.slide) track.style.transition = `transform ${o.slide}ms ease-out`;
  }

  private len(): number {
    if (this.o.length) return this.o.length;
    if (!this.size) this.size = this.o.axis === 'h' ? this.el.clientWidth : this.el.clientHeight; // 0 while hidden: measured again next time
    return this.size;
  }

  /** Replace the items. `keep` focuses that index (or the nearest focusable). */
  setItems(items: StripItem[], keep = -1) {
    this.items = items;
    this.size = 0;
    const gap = this.o.gap || 0;
    this.offs = [];
    let p = 0;
    for (const it of items) { this.offs.push(p); p += it.size + gap; }
    this.total = Math.max(0, p - gap);
    this.live.forEach(el => el.remove());
    this.live.clear();
    if (this.o.axis === 'h') this.track.style.width = this.total + 'px';
    else this.track.style.height = this.total + 'px';
    const had = document.activeElement && this.track.contains(document.activeElement);
    this.index = keep >= 0 ? this.fix(Math.min(keep, items.length - 1), 1) : -1;
    if (this.index < 0) this.pos = 0;
    this.scrollTo(this.index < 0 ? -1 : this.index, false);
    this.draw();
    if (had && this.index >= 0) this.focusIndex(this.index, false);
  }

  /** Draw one item again (its data changed). */
  redraw(i: number) {
    const old = this.live.get(i);
    if (!old) return;
    const el = this.make(i);
    old.parentNode!.replaceChild(el, old);
    this.live.set(i, el);
    if (i === this.index && document.activeElement === old) setFocus(el);
  }

  private fix(i: number, step: number): number {
    for (let j = i; j >= 0 && j < this.items.length; j += step) if (this.items[j].focusable) return j;
    for (let j = i; j >= 0 && j < this.items.length; j -= step) if (this.items[j].focusable) return j;
    return -1;
  }

  private make(i: number): HTMLElement {
    const el = this.items[i].render();
    el.style.position = 'absolute';
    if (this.o.axis === 'h') { el.style.left = this.offs[i] + 'px'; el.style.top = '0'; }
    else { el.style.top = this.offs[i] + 'px'; el.style.left = '0'; el.style.right = '0'; }
    return el;
  }

  private draw() {
    const L = this.len();
    // a third of a view behind and nearly half a view ahead: enough that a slide never shows a gap
    const a = this.pos - L * 0.3, b = this.pos + L * 1.4;
    // drop what is far away (never the focused item)
    this.live.forEach((el, i) => {
      const s = this.offs[i], e = s + this.items[i].size;
      if ((e < a || s > b) && i !== this.index) { el.remove(); this.live.delete(i); }
    });
    for (let i = 0; i < this.items.length; i++) {
      const s = this.offs[i];
      if (s > b) break;
      if (s + this.items[i].size < a || this.live.has(i)) continue;
      const el = this.make(i);
      this.track.appendChild(el);
      this.live.set(i, el);
    }
  }

  private scrollTo(i: number, animate: boolean) {
    const L = this.len();
    if (!L) {
      if (this.waiting) return;
      this.waiting = true;
      whenSeen(this.el, () => { this.waiting = false; this.scrollTo(this.index, false); this.draw(); });
      return;
    }
    if (i >= 0) {
      const m = this.o.margin || 0;
      const s = this.offs[i], e = s + this.items[i].size;
      // headings right above the first item of a group come into view with it
      let s2 = s;
      if (i > 0 && !this.items[i - 1].focusable) s2 = this.offs[i - 1];
      if (s2 - this.pos < m) this.pos = s2 - m;
      if (e - this.pos > L - m) this.pos = e - L + m;
    }
    this.pos = Math.max(0, Math.min(this.pos, Math.max(0, this.total - L)));
    if (!animate) {
      const t = this.track.style.transition;
      this.track.style.transition = 'none';
      this.applyPos();
      void this.track.offsetWidth;
      this.track.style.transition = t;
    } else this.applyPos();
  }

  private applyPos() {
    this.track.style.transform = this.o.axis === 'h' ? `translateX(${-this.pos}px)` : `translateY(${-this.pos}px)`;
  }

  focusIndex(i: number, animate = true) {
    if (i < 0 || i >= this.items.length) return;
    this.index = i;
    const slide = animate && !!this.o.slide;
    this.scrollTo(i, slide);
    // while sliding, new tiles wait until the slide is over, so the slide's frames do no page work;
    // the item to focus must exist now, so a jump past the drawn tiles draws at once
    if (slide && this.live.has(i)) {
      if (!this.later) this.later = window.setTimeout(() => { this.later = 0; this.draw(); }, this.o.slide! + 30);
    } else this.draw();
    const el = this.live.get(i);
    if (el) setFocus(el);
    if (this.o.onFocus) this.o.onFocus(i);
  }

  current(): HTMLElement | null {
    return this.index >= 0 ? this.live.get(this.index) || null : null;
  }

  move(dir: Dir): boolean {
    const fwd = this.o.axis === 'h' ? dir === 'right' : dir === 'down';
    const back = this.o.axis === 'h' ? dir === 'left' : dir === 'up';
    if (!fwd && !back) return false;
    const step = fwd ? 1 : -1;
    for (let j = this.index + step; j >= 0 && j < this.items.length; j += step) {
      if (this.items[j].focusable) { this.focusIndex(j); return true; }
    }
    return false;
  }

  enter(dir: Dir | null, from: Rect | null): boolean {
    if (!this.items.length) return false;
    const remember = this.o.remember !== false;
    let t = remember && this.index >= 0 ? this.index : -1;
    if (t < 0 && from) {
      // the item nearest across the strip from where the focus comes from
      const c = this.o.axis === 'h' ? (from.left + from.right) / 2 : (from.top + from.bottom) / 2;
      let best = Infinity;
      this.live.forEach((el, i) => {
        if (!this.items[i].focusable) return;
        const r = el.getBoundingClientRect();
        const vr = this.el.getBoundingClientRect();
        const lo = this.o.axis === 'h' ? r.left : r.top, hi = this.o.axis === 'h' ? r.right : r.bottom;
        const vlo = this.o.axis === 'h' ? vr.left : vr.top, vhi = this.o.axis === 'h' ? vr.right : vr.bottom;
        if (hi <= vlo || lo >= vhi) return;
        const d = Math.abs((lo + hi) / 2 - c) + (lo < vlo || hi > vhi ? 10000 : 0);
        if (d < best) { best = d; t = i; }
      });
    }
    if (t < 0) t = this.fix(0, 1);
    if (t < 0) return false;
    this.focusIndex(t, false);
    return true;
  }
}

// ---------------------------------------------------------------- Grid

export interface GridOptions {
  cols: number;
  cellW: number;
  cellH: number;
  gapX: number;
  gapY: number;
  /** distance kept above and below the focused row when scrolling */
  margin?: number;
  render: (i: number) => HTMLElement;
  onFocus?: (i: number) => void;
  remember?: boolean;
}

/** A grid of equal cells where only the rows near the view exist in the page. */
export class Grid implements Zone {
  el: HTMLElement;
  track: HTMLElement;
  count = 0;
  index = -1;
  pos = 0;
  links?: Zone['links'];
  off?: () => boolean;
  private live = new Map<number, HTMLElement>();
  private o: GridOptions;
  private H = 0; // the viewport's height, measured once per setCount
  private waiting = false; // changed while hidden: placed and drawn when it is seen

  private height(): number {
    if (!this.H) this.H = this.el.clientHeight;
    return this.H;
  }

  constructor(viewport: HTMLElement, track: HTMLElement, o: GridOptions) {
    this.el = viewport; this.track = track; this.o = o;
    track.style.position = 'absolute';
  }

  private rowH() { return this.o.cellH + this.o.gapY; }

  setCount(n: number, keep = -1) {
    this.count = n;
    this.H = 0;
    this.live.forEach(el => el.remove());
    this.live.clear();
    this.track.style.height = Math.ceil(n / this.o.cols) * this.rowH() + 'px';
    const had = document.activeElement && this.track.contains(document.activeElement);
    this.index = keep >= 0 && n ? Math.min(keep, n - 1) : -1;
    if (this.index < 0) this.pos = 0;
    this.scrollTo(this.index);
    this.draw();
    if (had && this.index >= 0) this.focusIndex(this.index);
  }

  /** Draw cells again (their data arrived or changed). */
  redraw(from = 0, to = this.count - 1) {
    this.live.forEach((old, i) => {
      if (i < from || i > to) return;
      const el = this.make(i);
      old.parentNode!.replaceChild(el, old);
      this.live.set(i, el);
      if (i === this.index && document.activeElement === old) setFocus(el);
    });
  }

  private make(i: number): HTMLElement {
    const el = this.o.render(i);
    el.style.position = 'absolute';
    el.style.left = (i % this.o.cols) * (this.o.cellW + this.o.gapX) + 'px';
    el.style.top = Math.floor(i / this.o.cols) * this.rowH() + 'px';
    el.style.width = this.o.cellW + 'px';
    return el;
  }

  private draw() {
    const H = this.height(), rh = this.rowH(), cols = this.o.cols;
    const r0 = Math.max(0, Math.floor((this.pos - H * 0.3) / rh));
    const r1 = Math.floor((this.pos + H * 1.4) / rh);
    const a = r0 * cols, b = Math.min(this.count - 1, (r1 + 1) * cols - 1);
    this.live.forEach((el, i) => { if ((i < a || i > b) && i !== this.index) { el.remove(); this.live.delete(i); } });
    for (let i = a; i <= b; i++) {
      if (this.live.has(i)) continue;
      const el = this.make(i);
      this.track.appendChild(el);
      this.live.set(i, el);
    }
  }

  private scrollTo(i: number) {
    const H = this.height(), rh = this.rowH();
    if (!H) {
      if (this.waiting) return;
      this.waiting = true;
      whenSeen(this.el, () => { this.waiting = false; this.scrollTo(this.index); this.draw(); });
      return;
    }
    if (i >= 0) {
      const m = this.o.margin || 0;
      const top = Math.floor(i / this.o.cols) * rh, bot = top + this.o.cellH;
      if (top - this.pos < m) this.pos = top - m;
      if (bot - this.pos > H - m) this.pos = bot - H + m;
    }
    const max = Math.max(0, Math.ceil(this.count / this.o.cols) * rh - this.o.gapY - H + (this.o.margin || 0));
    this.pos = Math.max(0, Math.min(this.pos, max));
    this.track.style.transform = `translateY(${-this.pos}px)`;
  }

  focusIndex(i: number) {
    if (i < 0 || i >= this.count) return;
    this.index = i;
    this.scrollTo(i);
    this.draw();
    const el = this.live.get(i);
    if (el) setFocus(el);
    if (this.o.onFocus) this.o.onFocus(i);
  }

  current(): HTMLElement | null { return this.index >= 0 ? this.live.get(this.index) || null : null; }

  move(dir: Dir): boolean {
    const c = this.o.cols, i = this.index;
    if (i < 0) return false;
    if (dir === 'left') { if (i % c === 0) return false; this.focusIndex(i - 1); return true; }
    if (dir === 'right') { if (i % c === c - 1 || i + 1 >= this.count) return false; this.focusIndex(i + 1); return true; }
    if (dir === 'up') { if (i < c) return false; this.focusIndex(i - c); return true; }
    // down: the cell below, or the last cell when the row below is shorter
    if (Math.floor(i / c) === Math.floor((this.count - 1) / c)) return false;
    this.focusIndex(Math.min(i + c, this.count - 1));
    return true;
  }

  enter(dir: Dir | null, from: Rect | null): boolean {
    if (!this.count) return false;
    let t = this.o.remember !== false && this.index >= 0 ? this.index : -1;
    if (t < 0 && from) {
      // the column nearest to where the focus comes from, in the first row seen
      const vr = this.el.getBoundingClientRect();
      const x = (from.left + from.right) / 2 - vr.left;
      const col = Math.max(0, Math.min(this.o.cols - 1, Math.floor(x / (this.o.cellW + this.o.gapX))));
      const row = Math.ceil(this.pos / this.rowH());
      t = Math.min(this.count - 1, row * this.o.cols + col);
    }
    if (t < 0) t = 0;
    this.focusIndex(t);
    return true;
  }
}
