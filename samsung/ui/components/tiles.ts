// Poster tile and wide Continue watching tile, as in the PC app (pc/crates/ui/ui/components/
// tiles.slint): the picture (or a colour block with the title), the name and a caption under
// it. Highlighted, it grows by 5% with a white ring, and shows its round buttons: a heart on a
// poster; the heart on the left and a remove cross in the corner on a Continue watching tile.
// On the PC those are for the mouse; on the TV holding OK opens the tile menu with the same
// actions (components/menus.ts).

import { h, txt, icon } from './dom.ts';
import type { PosterItem, WideItem } from '../services.ts';
import { brain } from '../services.ts';

// About 15% larger than the PC's tiles (the user's request after the first TV pass); a caption
// line is 31 high (app.css .cap).
export const POSTER_W = 230, POSTER_ART_H = 345, POSTER_H = POSTER_ART_H + 10 + 31 + 2 + 31;
export const WIDE_W = 384, WIDE_ART_H = 216, WIDE_H = WIDE_ART_H + 10 + 31 + 2 + 31;
export const TILE_GAP = 24;

/** The colour block with the title in its corner, under the poster picture when there is one. */
export function art(color: string, title: string, picture?: string, showTitle = true): HTMLElement {
  const a = h('div.art', { style: { background: color } });
  if (showTitle && !picture) a.appendChild(txt('span', title));
  if (picture) {
    const img = h('img', { decoding: 'async', alt: '', src: picture }) as HTMLImageElement; // unpacked off the frame
    img.onerror = () => { img.remove(); a.appendChild(txt('span', title)); };
    a.appendChild(img);
  }
  return a;
}

/** A poster found later (TVmaze, Wikipedia) goes into the tiles of that title already drawn. */
let watching = false;
function watchPosters() {
  if (watching) return;
  watching = true;
  brain().onPoster((id, url) => {
    const arts = document.querySelectorAll('.tile[data-id="' + id + '"] > .art');
    for (let i = 0; i < arts.length; i++) {
      const a = arts[i] as HTMLElement;
      if (a.querySelector('img')) continue;
      const name = a.querySelector('span');
      const img = h('img', { decoding: 'async', alt: '', src: url }) as HTMLImageElement;
      img.onload = () => { if (name) name.remove(); };
      img.onerror = () => img.remove();
      a.insertBefore(img, a.firstChild);
    }
  });
}

function heart(on: boolean): HTMLElement {
  return h('i.tbtn.heart' + (on ? '.on' : ''), null, icon(on ? 'heart-on' : 'heart'));
}

/** The IMDb rating at the picture's bottom left (not in the mockup, 2026-12-25). Plain words:
 *  IMDb's logo needs its permission. No <span> in it: `watchPosters` looks for the title's. */
function rate(a: HTMLElement, it: PosterItem | WideItem) {
  if (!it.imdb) return;
  a.classList.add('rated');
  a.appendChild(h('div.imdb', null, [icon('star-on'), h('b', null, 'IMDb ' + it.imdb), h('em', null, '· ' + it.votes)]));
}

export function posterTile(it: PosterItem): HTMLElement {
  watchPosters();
  const a = art(it.color, it.title, it.poster);
  rate(a, it);
  a.appendChild(heart(it.listed));
  return h('div.tile.poster.f', { tabindex: -1, 'data-id': it.id }, [a, txt('div.cap.name', it.title), h('div.cap', null, it.caption)]);
}

export function wideTile(it: WideItem): HTMLElement {
  watchPosters();
  const a = art(it.color, it.title, it.still);
  rate(a, it);
  a.appendChild(heart(it.listed));
  a.appendChild(h('i.tbtn.cross', null, icon('cross')));
  // a "Continue watching live TV" channel: no bar, the LIVE badge before its caption
  if (it.live) {
    return h('div.tile.wide.f', { tabindex: -1, 'data-id': it.id, style: { position: 'relative' } },
      [a, txt('div.cap.name', it.title), h('div.cap', null, [h('span.livebadge', null, 'LIVE'), it.caption])]);
  }
  const bar = h('span.bar', null, h('b', { style: { width: (it.progress * 100).toFixed(1) + '%' } }));
  return h('div.tile.wide.f', { tabindex: -1, 'data-id': it.id, style: { position: 'relative' } }, [a, bar, txt('div.cap.name', it.title), h('div.cap', null, it.caption)]);
}

/** A grid cell whose page has not arrived yet. */
export function placeholderTile(): HTMLElement {
  return h('div.tile.poster.f', { tabindex: -1 }, [h('div.art', { style: { background: '#17171C' } }), h('div.cap.name', null, ' '), h('div.cap', null, ' ')]);
}
