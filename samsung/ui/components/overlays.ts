// What opens over a screen: the side panel (Back alone on top, the title under it), the
// dialog that asks first, a small menu (the tile menu, the profile menu), the toast line.
// Each one is a layer of its own: while it is open only it gets the keys, and closing it
// gives the focus back to where it was.

import { h, txt, icon, empty } from './dom.ts';
import type { IconKind } from './dom.ts';
import { engine, Layer, bind } from '../focus/engine.ts';
import { FreeZone, Strip } from '../focus/zones.ts';
import { designWidth } from '../fit.ts';

let stage: HTMLElement;
export function setStage(el: HTMLElement) { stage = el; }

// ------------------------------------------------------------------ toast
let toastEl: HTMLElement | null = null, toastTimer = 0;
export function toast(msg: string) {
  if (!toastEl) { toastEl = h('div', { id: 'toast' }); stage.appendChild(toastEl); }
  toastEl.textContent = msg;
  toastEl.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => toastEl!.classList.remove('show'), 2200);
}

// ------------------------------------------------------------------ dialog
/** "Remove from Continue watching?" and the like. Cancel has the focus; Back cancels. */
export function confirm(title: string, line: string, yes: string, onYes: () => void, no = 'Cancel') {
  const l = new Layer('dialog');
  const shade = h('div.shade');
  const yesB = h('button.cta.primary.f', { tabindex: -1 }, yes);
  const noB = h('button.cta.f', { tabindex: -1 }, no);
  const box = h('div.dialog', null, [h('h1', null, title), line ? txt('div.meta', line) : null, h('div.btns', null, [yesB, noB])]);
  stage.appendChild(shade); stage.appendChild(box);
  const close = () => { shade.remove(); box.remove(); engine.pop(l); };
  bind(yesB, { ok: () => { close(); onYes(); } });
  bind(noB, { ok: close });
  l.onBack = () => { close(); return true; };
  const z = l.add(new FreeZone(box, { first: () => noB }));
  engine.push(l);
  engine.focus(l, z, null, null);
}

// ------------------------------------------------------------------ menu
export interface MenuItem { label: string; icon?: IconKind; ok: () => void; }
export interface MenuPlace { left?: number; top?: number; right?: number; id?: string; title?: string; }

/** A small list that opens next to what it is about; Back or choosing closes it. */
export function menu(items: MenuItem[], place: MenuPlace): () => void {
  const l = new Layer('menu');
  const box = h('div.menu', { id: place.id });
  if (place.title) box.appendChild(txt('div.mtitle', place.title));
  const close = () => { box.remove(); engine.pop(l); };
  for (const it of items) {
    const b = h('button.popt.f', { tabindex: -1 }, [it.icon ? icon(it.icon) : null, h('span.rtitle', null, it.label)]);
    bind(b, { ok: () => { close(); it.ok(); } });
    box.appendChild(b);
  }
  if (place.left !== undefined) box.style.left = place.left + 'px';
  if (place.right !== undefined) box.style.right = place.right + 'px';
  if (place.top !== undefined) box.style.top = place.top + 'px';
  stage.appendChild(box);
  // keep it on the screen
  const r = box.getBoundingClientRect(), s = stage.getBoundingClientRect();
  const W = designWidth(stage);
  const scale = s.width / W || 1;
  if (r.bottom > s.bottom - 20 * scale) box.style.top = Math.max(20, (place.top || 0) - (r.bottom - s.bottom) / scale - 20) + 'px';
  if (r.right > s.right - 20 * scale && place.left !== undefined) box.style.left = (W - 20 - r.width / scale) + 'px';
  l.onBack = () => { close(); return true; };
  const z = l.add(new FreeZone(box, { remember: false }));
  engine.push(l);
  engine.focus(l, z, null, null);
  return close;
}

// ------------------------------------------------------------------ side panel
export interface PanelItem { kind: 'opt' | 'head' | 'note'; title: string; num?: string; side?: string; on?: boolean; ok?: () => void; }

/** The player's side panels and the Live TV filter panel: 560 wide on the right. With
 *  `back`, a Back button sits alone on the top row and the title on its own line under it. */
export class SidePanel {
  layer = new Layer('panel');
  el: HTMLElement;
  private title: HTMLElement;
  private strip: Strip;
  private backZone: FreeZone | null = null;
  isOpen = false;
  onBack: () => void = () => this.close();
  onClose: () => void = () => {};

  constructor(parent: HTMLElement, back: boolean, border = false) {
    const list = h('div.plist.vp');
    const track = h('div.track', { style: { left: '0', right: '0' } });
    list.appendChild(track);
    this.title = h('div.ptitle');
    let backBtn: HTMLElement | null = null;
    if (back) {
      backBtn = h('button.pbtn.slim.f', { tabindex: -1 }, [icon('back'), 'Back']);
      bind(backBtn, { ok: () => this.onBack() });
    }
    this.el = h('div.ppanel.closed' + (border ? '.border' : '') + (back ? '' : '.notop'), { hidden: true }, [backBtn ? h('div.pbackrow', null, backBtn) : null, this.title, list]);
    parent.appendChild(this.el);
    if (backBtn) this.backZone = this.layer.add(new FreeZone(this.el.firstChild as HTMLElement));
    this.strip = this.layer.add(new Strip(list, track, { axis: 'v', margin: 76, remember: false }));
    if (this.backZone) { this.backZone.links = { down: this.strip, up: null, left: null, right: null }; this.strip.links = { up: () => this.strip.index === firstFocusable(this.strip) ? this.backZone : null, left: null, right: null }; }
    this.layer.onBack = () => { this.onBack(); return true; };
  }

  /** Fill and open (or refill while open), focusing the item `focus` (or the chosen one). */
  open(title: string, items: PanelItem[], focus = -1) {
    this.title.textContent = title;
    if (focus < 0) focus = items.findIndex(i => i.on && i.kind === 'opt');
    if (focus < 0) focus = items.findIndex(i => i.kind === 'opt');
    this.strip.setItems(items.map(it => ({
      size: it.kind === 'opt' ? 87 : 69,
      focusable: it.kind === 'opt',
      render: () => {
        if (it.kind === 'head') return txt('div.pgroup', it.title);
        if (it.kind === 'note') return txt('div.pgroup.empty', it.title);
        const b = h('div.popt.f' + (it.on ? '.on' : ''), { tabindex: -1 }, [it.num !== undefined ? h('span.pnum', null, it.num) : null, txt('span.rtitle.ell', it.title), it.side ? h('span.rside', null, it.side) : null]);
        bind(b, { ok: () => { if (it.ok) it.ok(); } });
        return b;
      },
    })), -1);
    if (!this.isOpen) {
      this.isOpen = true;
      this.el.hidden = false;
      void this.el.offsetWidth;
      this.el.classList.remove('closed');
      engine.push(this.layer);
    }
    if (focus >= 0) engine.focus(this.layer, this.strip, null, null) && this.strip.focusIndex(focus, false);
    else if (this.backZone) engine.focus(this.layer, this.backZone, null, null);
  }

  close() {
    if (!this.isOpen) return;
    this.isOpen = false;
    this.el.classList.add('closed');
    window.setTimeout(() => { if (!this.isOpen) this.el.hidden = true; }, 150);
    engine.pop(this.layer);
    this.onClose();
  }
}

function firstFocusable(s: Strip): number {
  for (let i = 0; i < s.items.length; i++) if (s.items[i].focusable) return i;
  return -1;
}

export { empty };
