// The focus engine. The screen is split into zones (the top menu, a row of tiles, a list, a
// panel, a set of buttons). A zone knows its own items and moves inside itself; when it has
// nothing more in a direction the engine picks the nearest zone that way, by the same
// distance rule the mockup and the PC app use (gap, then overlap, then alignment).
// Zones live in layers (the screen, a side panel, a menu, a dialog); only the top layer gets
// the keys, and closing a layer gives the focus back to where it was.
//
// A key press only touches the element that loses the focus and the one that gets it.

import type { Dir, Key } from './keys.ts';

export type { Dir, Key };

export interface Rect { left: number; top: number; right: number; bottom: number; }

export interface Zone {
  /** the zone's box, used to find the nearest zone in a direction */
  el: HTMLElement;
  /** move inside the zone; false when there is nothing more that way */
  move(dir: Dir): boolean;
  /** take the focus, coming from `from` going `dir` (both null: its default or remembered item) */
  enter(dir: Dir | null, from: Rect | null): boolean;
  /** the focused (or remembered) item */
  current(): HTMLElement | null;
  /** optional: a fixed neighbour per direction (a zone, or null to stop there) */
  links?: { [d in Dir]?: Zone | null | (() => Zone | null) };
  /** optional: skipped while this says so */
  off?(): boolean;
}

export interface ItemActions { ok?: () => void; hold?: () => void; }
const actions = new WeakMap<Element, ItemActions>();

/** Attach what OK and holding OK do to a focusable element. */
export function bind<T extends HTMLElement>(el: T, a: ItemActions): T {
  actions.set(el, a);
  return el;
}

export class Layer {
  zones: Zone[] = [];
  active: Zone | null = null;
  /** Back: return true when handled (the default closes nothing) */
  onBack: (() => boolean) | null = null;
  /** any key before the zones see it; return true when handled */
  onKey: ((k: Key) => boolean) | null = null;
  /** told whenever another zone takes the focus */
  onZone: ((z: Zone) => void) | null = null;
  readonly name: string;
  constructor(name: string) { this.name = name; }
  add<Z extends Zone>(z: Z): Z { this.zones.push(z); return z; }
  remove(z: Zone) {
    const i = this.zones.indexOf(z);
    if (i >= 0) this.zones.splice(i, 1);
    if (this.active === z) this.active = null;
  }
  clear() { this.zones = []; this.active = null; }
}

let focusedEl: HTMLElement | null = null;

/** Put the browser's focus on an element without the browser scrolling anything. */
export function setFocus(el: HTMLElement | null) {
  if (!el || el === focusedEl && document.activeElement === el) return;
  focusedEl = el;
  if (el.tabIndex < 0 && el.tagName !== 'INPUT' && el.tagName !== 'BUTTON') el.tabIndex = -1;
  el.focus({ preventScroll: true });
}

export function rectOf(el: Element): Rect {
  const r = el.getBoundingClientRect();
  return { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
}

function visible(el: HTMLElement): boolean {
  if (!el.isConnected) return false;
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0;
}

/** The mockup's distance rule (big-screen.js move()): smaller is nearer; Infinity = not that way. */
export function score(a: Rect, b: Rect, dir: Dir, sideways = true): number {
  const horiz = dir === 'left' || dir === 'right';
  const gap = dir === 'right' ? b.left - a.right : dir === 'left' ? a.left - b.right : dir === 'down' ? b.top - a.bottom : a.top - b.bottom;
  if (gap < -6) return Infinity;
  const off = horiz ? Math.max(0, Math.max(a.top, b.top) - Math.min(a.bottom, b.bottom)) : Math.max(0, Math.max(a.left, b.left) - Math.min(a.right, b.right));
  if (horiz && off > 0 && !sideways) return Infinity;
  const align = horiz ? Math.abs(a.top - b.top) : Math.abs(a.left - b.left);
  return Math.max(gap, 0) + off * 4 + (off ? 400 : 0) + align * 0.05;
}

/** The nearest element of a list in a direction (for zones that move freely). */
export function nearest(from: Rect, list: HTMLElement[], dir: Dir | null, sideways = true): HTMLElement | null {
  let best: HTMLElement | null = null, bestS = Infinity;
  for (const el of list) {
    const b = rectOf(el);
    let s: number;
    if (dir) s = score(from, b, dir, sideways);
    else {
      const dx = (b.left + b.right - from.left - from.right) / 2, dy = (b.top + b.bottom - from.top - from.bottom) / 2;
      s = Math.sqrt(dx * dx + dy * dy);
    }
    if (s < bestS) { bestS = s; best = el; }
  }
  return best;
}

class Engine {
  layers: Layer[] = [];

  top(): Layer | null { return this.layers.length ? this.layers[this.layers.length - 1] : null; }

  push(l: Layer) {
    if (this.layers.indexOf(l) < 0) this.layers.push(l);
  }

  /** Close a layer; the layer under it gets its focus back. */
  pop(l: Layer) {
    const i = this.layers.indexOf(l);
    if (i < 0) return;
    this.layers.splice(i, 1);
    const t = this.top();
    if (t && i === this.layers.length) this.restore(t);
  }

  /** Give the layer's focus back to its active zone (or its first zone that takes it). */
  restore(l: Layer) {
    if (l.active && l.zones.indexOf(l.active) >= 0 && this.focus(l, l.active, null, null)) return;
    for (const z of l.zones) if (this.focus(l, z, null, null)) return;
  }

  /** Focus a zone of a layer. */
  focus(l: Layer, z: Zone, dir: Dir | null, from: Rect | null): boolean {
    if (z.off && z.off()) return false;
    if (!z.enter(dir, from)) return false;
    const changed = l.active !== z;
    l.active = z;
    if (changed && l.onZone) l.onZone(z);
    return true;
  }

  /** Move out of the active zone to the nearest zone in a direction. */
  jump(l: Layer, dir: Dir): boolean {
    const cur = l.active;
    const curEl = cur ? cur.current() : null;
    const from = curEl ? rectOf(curEl) : null;
    if (cur && cur.links && dir in cur.links) {
      let t = cur.links[dir];
      if (typeof t === 'function') t = t();
      if (!t) return false;
      return this.focus(l, t, dir, from);
    }
    if (!from) return false;
    const cands: { z: Zone; s: number }[] = [];
    for (const z of l.zones) {
      if (z === cur || (z.off && z.off()) || !visible(z.el)) continue;
      const s = score(from, rectOf(z.el), dir, false);
      if (s < Infinity) cands.push({ z, s });
    }
    cands.sort((a, b) => a.s - b.s);
    for (const c of cands) if (this.focus(l, c.z, dir, from)) return true;
    return false;
  }

  handle(k: Key) {
    const l = this.top();
    if (!l) return;
    if (l.onKey && l.onKey(k)) return;
    if (k === 'up' || k === 'down' || k === 'left' || k === 'right') {
      if (!l.active) { this.restore(l); return; }
      if (!l.active.move(k)) this.jump(l, k);
      return;
    }
    if (k === 'back') { if (l.onBack) l.onBack(); return; }
    if (k === 'ok' || k === 'hold') {
      const el = l.active ? l.active.current() : null;
      if (!el) return;
      // the item itself or the nearest element above it that has actions
      let n: HTMLElement | null = el;
      while (n && !actions.has(n)) n = n.parentElement;
      const a = n ? actions.get(n) : undefined;
      if (!a) return;
      if (k === 'ok' && a.ok) a.ok();
      else if (k === 'hold') { if (a.hold) a.hold(); else if (a.ok) a.ok(); }
    }
  }
}

export const engine = new Engine();
