// Settings › Diagnostics: the app's own numbers for checking speed on the TV (start-up times,
// the brain's time next to the total for each kind of call, memory if the TV reports it, the
// last key pressed, which login storage is in use). It never shows a login or an address.
// Drawn like Settings (its places are set here, as app.css sets Settings'), but wider for
// the long lines; "Refresh" at the top reads the numbers again.

const HEAD = { position: 'absolute', left: '80px', top: '112px', fontSize: '44px', lineHeight: '56px', fontWeight: '800' };
const LIST = { left: '68px', top: '180px', width: '1780px', height: '900px' };
const ROW = { width: '1756px' };

import { h, txt } from '../components/dom.ts';
import { Layer, bind, engine } from '../focus/engine.ts';
import { Strip } from '../focus/zones.ts';
import type { StripItem } from '../focus/zones.ts';
import { brain } from '../services.ts';
import type { DiagSection } from '../services.ts';
import { app } from '../app.ts';
import type { Screen } from '../app.ts';

export function diagnosticsScreen(): Screen {
  const layer = new Layer('diagnostics');
  const listVp = h('div.slist.vp', { style: LIST }), listTrack = h('div.track', { style: { left: '0', right: '0' } });
  listVp.appendChild(listTrack);
  const el = h('div.screen', { id: 'diagnostics' }, [h('div.head', { style: HEAD }, 'Diagnostics'), listVp]);
  const list = layer.add(new Strip(listVp, listTrack, { axis: 'v', margin: 80 }));
  list.links = { right: null, left: null };

  function draw(parts: DiagSection[], keep: number) {
    const items: StripItem[] = [];
    items.push({ size: 78, focusable: true, render: () => bind(h('div.srow.f', { tabindex: -1, style: ROW }, [h('span.rtitle', null, 'Refresh'), h('span.rside', null, '')]), { ok: refresh }) });
    for (const p of parts) {
      items.push({ size: 74, focusable: false, render: () => h('div.shead', null, p.title) });
      // the rows can be moved through, so a long list scrolls with the remote
      for (const [name, value] of p.rows) items.push({ size: 78, focusable: true, render: () => h('div.srow.info.f', { tabindex: -1, style: ROW }, [txt('span.rtitle', name), txt('span.rside', value)]) });
    }
    list.setItems(items, keep);
  }

  async function refresh() {
    const keep = list.index;
    draw(await brain().diagnostics(), keep);
    engine.restore(layer);
  }

  return {
    name: 'diagnostics', el, layer,
    async show() {
      app.solidTop(false);
      app.lightNav('');
      draw(await brain().diagnostics(), -1);
      layer.active = null;
      engine.focus(layer, list, null, null);
    },
  };
}
