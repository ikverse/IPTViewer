// Small helpers for making page elements, and the PC app's icons (the same drawings as
// pc/crates/ui/ui/components/base.slint, which took them from the mockup).

export type Kids = (Node | string | null | undefined | false)[] | Node | string | null | undefined | false;

/** h('div.a.b', {attrs}, children) */
export function h<K extends keyof HTMLElementTagNameMap>(spec: K | string, attrs?: { [k: string]: any } | null, kids?: Kids): HTMLElement {
  const parts = spec.split('.');
  const el = document.createElement(parts[0] || 'div');
  if (parts.length > 1) el.className = parts.slice(1).join(' ');
  if (attrs) for (const k in attrs) {
    const v = attrs[k];
    if (v === undefined || v === null || v === false) continue;
    if (k === 'style' && typeof v === 'object') Object.keys(v).forEach(s => (el.style as any)[s] = v[s]);
    else if (k === 'text') el.textContent = v;
    else if (k === 'html') el.innerHTML = v;
    else el.setAttribute(k, v === true ? '' : String(v));
  }
  add(el, kids);
  return el;
}

export function add(el: Node, kids: Kids) {
  if (kids === undefined || kids === null || kids === false) return;
  if (!Array.isArray(kids)) kids = [kids];
  for (const k of kids) {
    if (k === undefined || k === null || k === false) continue;
    el.appendChild(typeof k === 'string' ? document.createTextNode(k) : k);
  }
}

/** Remove every child (Chromium 69 has no replaceChildren). */
export function empty(el: Node) {
  while (el.firstChild) el.removeChild(el.firstChild);
}

const AR = /[؀-ۿݐ-ݿࢠ-ࣿﭐ-﷿ﹰ-﻿]/;
export const isArabic = (s: string) => AR.test(s);

/** A text element that names the Arabic font itself when the text is Arabic, so the asked
 *  weight is used (as a fallback font it would be drawn at the regular weight). */
export function txt(spec: string, s: string, attrs?: { [k: string]: any }): HTMLElement {
  const el = h(spec, attrs, s);
  if (isArabic(s)) { el.classList.add('ar'); el.setAttribute('dir', 'auto'); }
  return el;
}

/** Seconds as the PC writes a time: "9:54", "1:18:09". */
export function clock(sec: number): string {
  sec = Math.max(0, Math.floor(sec));
  const hh = Math.floor(sec / 3600), m = Math.floor(sec / 60) % 60, s = sec % 60;
  const p = (x: number) => (x < 10 ? '0' : '') + x;
  return hh ? `${hh}:${p(m)}:${p(s)}` : `${m}:${p(s)}`;
}

// ------------------------------------------------------------------ icons

export type IconKind = 'search' | 'play' | 'pause' | 'back' | 'prev' | 'next' | 'star' | 'star-on' | 'heart' | 'heart-on' | 'cross' | 'gear' | 'rewind' | 'forward' | 'list' | 'layers' | 'refresh' | 'check' | 'warn';

const PATHS: { [k in IconKind]: string } = {
  search: 'M18 11A7 7 0 1 1 4 11A7 7 0 1 1 18 11ZM20 20L16 16',
  play: 'M7 5L19 12L7 19Z',
  pause: 'M6 5H10V19H6ZM14 5H18V19H14Z',
  back: 'M19 12H5M11 6L5 12L11 18',
  prev: 'M6 5H8V19H6ZM20 5V19L9 12Z',
  next: 'M16 5H18V19H16ZM4 5V19L15 12Z',
  star: 'M12 3.5L14.6 8.9L20.5 9.7L16.2 13.8L17.2 19.6L12 16.9L6.8 19.6L7.8 13.8L3.5 9.7L9.4 8.9Z',
  'star-on': 'M12 3.5L14.6 8.9L20.5 9.7L16.2 13.8L17.2 19.6L12 16.9L6.8 19.6L7.8 13.8L3.5 9.7L9.4 8.9Z',
  heart: 'M12 20C12 20 3 14.6 3 8.8A4.6 4.6 0 0 1 12 6.6A4.6 4.6 0 0 1 21 8.8C21 14.6 12 20 12 20Z',
  'heart-on': 'M12 20C12 20 3 14.6 3 8.8A4.6 4.6 0 0 1 12 6.6A4.6 4.6 0 0 1 21 8.8C21 14.6 12 20 12 20Z',
  cross: 'M6.5 6.5L17.5 17.5M17.5 6.5L6.5 17.5',
  gear: 'M19.36 10.11L21.89 10.5L21.89 13.5L19.36 13.89L18.54 15.87L20.05 17.93L17.93 20.05L15.87 18.54L13.89 19.36L13.5 21.89L10.5 21.89L10.11 19.36L8.13 18.54L6.07 20.05L3.95 17.93L5.46 15.87L4.64 13.89L2.11 13.5L2.11 10.5L4.64 10.11L5.46 8.13L3.95 6.07L6.07 3.95L8.13 5.46L10.11 4.64L10.5 2.11L13.5 2.11L13.89 4.64L15.87 5.46L17.93 3.95L20.05 6.07L18.54 8.13ZM15 12A3 3 0 1 1 9 12A3 3 0 1 1 15 12Z',
  rewind: 'M3.5 4V9H8.5M4 9A8.5 8.5 0 1 1 3.6 14.5',
  forward: 'M20.5 4V9H15.5M20 9A8.5 8.5 0 1 0 20.4 14.5',
  list: 'M9 6H20M9 12H20M9 18H20M4.5 6H4.6M4.5 12H4.6M4.5 18H4.6',
  layers: 'M12 3.5L21 8L12 12.5L3 8ZM3 12.5L12 17L21 12.5M3 16.5L12 21L21 16.5',
  // the top bar's refresh button
  refresh: 'M20 11A8.1 8.1 0 0 0 4.5 9M4 5V9H8M4 13A8.1 8.1 0 0 0 19.5 15M20 19V15H16',
  check: 'M5 12.5L10 17.5L19 7',
  warn: 'M12 4L21 19.5H3ZM12 10V14M12 17V17.1',
};
const FILLED: IconKind[] = ['play', 'pause', 'prev', 'next', 'star-on', 'heart-on'];
const STROKED: IconKind[] = ['search', 'back', 'star', 'star-on', 'heart', 'heart-on', 'cross', 'gear', 'rewind', 'forward', 'list', 'layers', 'refresh', 'check', 'warn'];
const ROUND: IconKind[] = ['star', 'star-on', 'heart', 'heart-on', 'gear', 'rewind', 'forward', 'list', 'layers', 'cross', 'refresh', 'check', 'warn'];

export function icon(kind: IconKind, cls = ''): SVGElement {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  if (cls) svg.setAttribute('class', 'ic ' + cls); else svg.setAttribute('class', 'ic');
  const p = document.createElementNS(ns, 'path');
  p.setAttribute('d', PATHS[kind]);
  p.setAttribute('fill', FILLED.indexOf(kind) >= 0 ? 'currentColor' : 'none');
  if (STROKED.indexOf(kind) >= 0) {
    p.setAttribute('stroke', 'currentColor');
    p.setAttribute('stroke-width', '2');
    if (ROUND.indexOf(kind) >= 0) p.setAttribute('stroke-linejoin', 'round');
    if (kind === 'cross' || ['gear', 'rewind', 'forward', 'list', 'layers', 'refresh', 'check', 'warn'].indexOf(kind) >= 0) p.setAttribute('stroke-linecap', 'round');
  }
  svg.appendChild(p);
  return svg;
}
