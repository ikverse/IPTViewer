// What OK and holding OK do on a tile. A short OK opens the title (a Continue watching tile
// plays from where it stopped). Holding OK opens the tile menu: "Add to my list" / "Remove
// from my list", and on a Continue watching tile "Remove from Continue watching", which asks
// first as on the PC.

import { bind } from '../focus/engine.ts';
import { menu, confirm, toast } from './overlays.ts';
import type { MenuItem } from './overlays.ts';
import { brain } from '../services.ts';
import type { PosterItem, WideItem } from '../services.ts';
import { app } from '../app.ts';
import { designWidth } from '../fit.ts';

export function toggleList(id: string, title?: string) {
  brain().toggleList(id).then(on => {
    toast(on ? 'Added to My list' : 'Removed from My list');
    app.changed();
  });
  void title;
}

export function removeContinue(it: WideItem) {
  confirm('Remove from Continue watching?', it.title, 'Remove', () => {
    brain().removeContinue(it.key).then(() => {
      toast('Removed from Continue watching');
      app.changed();
    });
  });
}

export function removeRecentChannel(it: WideItem) {
  confirm('Remove from Continue watching live TV?', it.title, 'Remove', () => {
    brain().removeRecentChannel(it.id).then(() => {
      toast('Removed from Continue watching live TV');
      app.changed();
    });
  });
}

function toggleFavourite(id: string) {
  brain().toggleFavourite(id).then(on => {
    toast(on ? 'Added to favourites' : 'Removed from favourites');
    app.changed();
  });
}

function placeOf(el: HTMLElement) {
  const r = el.getBoundingClientRect(), s = app.stage.getBoundingClientRect();
  const k = designWidth(app.stage) / (s.width || 1920);
  return { left: Math.round((r.left - s.left) * k), top: Math.round((r.bottom - s.top) * k) + 14 };
}

export function tileMenu(it: PosterItem | WideItem, el: HTMLElement, wide: boolean) {
  if (wide && (it as WideItem).live) {
    const w = it as WideItem;
    menu([
      { label: w.listed ? 'Remove from favourites' : 'Add to favourites', icon: w.listed ? 'heart-on' : 'heart', ok: () => toggleFavourite(w.id) },
      { label: 'Remove from Continue watching live TV', icon: 'cross', ok: () => removeRecentChannel(w) },
    ], Object.assign(placeOf(el), { title: it.title }));
    return;
  }
  const items: MenuItem[] = [{ label: it.listed ? 'Remove from my list' : 'Add to my list', icon: it.listed ? 'heart-on' : 'heart', ok: () => toggleList(it.id, it.title) }];
  if (wide) items.push({ label: 'Remove from Continue watching', icon: 'cross', ok: () => removeContinue(it as WideItem) });
  menu(items, Object.assign(placeOf(el), { title: it.title }));
}

export function bindPoster(el: HTMLElement, it: PosterItem): HTMLElement {
  return bind(el, { ok: () => app.go('detail', it.id), hold: () => tileMenu(it, el, false) });
}

export function bindWide(el: HTMLElement, it: WideItem): HTMLElement {
  const ok = it.live ? () => app.go('player', { id: it.id, version: it.version }) : () => app.go('player', { id: it.key });
  return bind(el, { ok, hold: () => tileMenu(it, el, true) });
}
