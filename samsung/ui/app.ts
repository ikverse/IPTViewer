// The app frame: the 1920x1080 stage, the top menu, the no-internet bar, moving between
// screens and what Back does. Screens stay built while hidden, so coming back to one finds
// the focus where it was.

import { h, icon, empty } from './components/dom.ts';
import { engine, Layer, bind } from './focus/engine.ts';
import type { Key } from './focus/keys.ts';
import { FreeZone } from './focus/zones.ts';
import { setStage, toast, menu } from './components/overlays.ts';
import { platform, brain } from './services.ts';

export interface Screen {
  name: string;
  el: HTMLElement;
  layer: Layer;
  /** no top menu (sign in, sync, providers, expired, the player) */
  bare?: boolean;
  /** which top-menu entry is lit */
  nav?: string;
  /** show it; `back` is true when coming back to it with Back */
  show(arg: any, back: boolean): void;
  /** it is being hidden */
  leave?(): void;
  /** the lists were replaced while it was hidden: `show` reads its title again */
  stale?(): void;
}

/** After a refresh: where ids of the lists before are now (null: gone). */
export type Moved = (ids: string[]) => Promise<(string | null)[]>;

interface Entry { s: Screen; arg: any; }

class App {
  stage!: HTMLElement;
  topbar!: HTMLElement;
  topZone!: FreeZone;
  offbar!: HTMLElement;
  private screens: { [n: string]: Screen } = {};
  private hist: Entry[] = [];
  cur: Screen | null = null;
  private exitAsked = 0;
  private navBtns: { [n: string]: HTMLElement } = {};
  private me!: HTMLElement;
  private rf!: HTMLElement;
  private rfBusy = false;
  private rfTimer = 0;
  providerName = 'A';
  /** listeners told when a title's My list mark or Continue watching changes */
  private watchers: (() => void)[] = [];

  init(stage: HTMLElement) {
    this.stage = stage;
    setStage(stage);
    this.buildTopbar();
    this.offbar = h('div', { id: 'offbar' }, 'No internet · showing the catalogue saved today. Playback needs a connection.');
    stage.appendChild(this.offbar);
    const p = platform();
    p.onOnlineChange(on => this.offline(!on));
    if (!p.online()) this.offline(true);
    p.keys.start((k: Key) => engine.handle(k));
  }

  private buildTopbar() {
    const nav = h('div.nav', { style: { display: 'flex', alignItems: 'center' } });
    const entries: [string, string][] = [['search', 'Search'], ['home', 'Home'], ['live', 'Live TV'], ['movies', 'Movies'], ['series', 'Series']];
    for (const [n, label] of entries) {
      const b = h('button.navb.f', { tabindex: -1 }, [n === 'search' ? icon('search') : null, label]);
      bind(b, { ok: () => this.go(n, undefined, true) });
      this.navBtns[n] = b;
      nav.appendChild(b);
    }
    this.clockEl = h('div.clock');
    this.me = h('button.me.f', { tabindex: -1 }, 'A');
    bind(this.me, { ok: () => this.profileMenu() });
    // the refresh button (not in the mockup): refreshes the catalogue in the background; a
    // second press while it runs does nothing
    this.rf = h('button.rf.f', { tabindex: -1, 'aria-label': 'Refresh catalogue' }, icon('refresh'));
    bind(this.rf, { ok: () => { if (!this.rfBusy) brain().refresh(); } });
    this.topbar = h('div', { id: 'topbar' }, [h('div.logo', null, [h('span', { style: { fontWeight: '800' } }, 'IPT'), h('b', null, 'V'), h('span', null, 'iewer')]), nav, this.clockEl, this.rf, this.me]);
    this.stage.appendChild(this.topbar);
    // coming back to the top menu (a screen opened from it keeps the focus there) lands on the
    // open screen's own entry, not on the first one (Search)
    this.topZone = new FreeZone(this.topbar, { remember: false, first: () => this.topbar.querySelector('.navb.on') as HTMLElement | null });
    this.tick();
    window.setInterval(() => this.tick(), 15000);
  }

  private clockEl!: HTMLElement;
  private tick() {
    const d = new Date();
    const days = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'], months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
    const p = (x: number) => (x < 10 ? '0' : '') + x;
    const fixed = (window as any).__clock;
    this.clockEl.textContent = fixed || `${days[d.getDay()]} ${d.getDate()} ${months[d.getMonth()]} · ${p(d.getHours())}:${p(d.getMinutes())}`;
  }

  setProvider(name: string) {
    this.providerName = name;
    this.me.textContent = (name.trim()[0] || 'A').toUpperCase();
  }

  /**
   * How the background refresh of the catalogue goes, on the refresh button: its arrows turn
   * while it runs ('busy'), then a tick ('ok') or a warning sign ('failed') shows for a moment.
   * `say`: with a toast (a refresh the viewer asked for; none for the app's own).
   */
  refreshState(state: 'idle' | 'busy' | 'ok' | 'failed', say = false) {
    if (!this.rf) return;
    clearTimeout(this.rfTimer);
    this.rfBusy = state === 'busy';
    this.rf.classList.toggle('busy', state === 'busy');
    this.rf.classList.toggle('ok', state === 'ok');
    this.rf.classList.toggle('bad', state === 'failed');
    empty(this.rf);
    this.rf.appendChild(icon(state === 'ok' ? 'check' : state === 'failed' ? 'warn' : 'refresh'));
    if (state === 'ok' || state === 'failed') {
      if (say) toast(state === 'ok' ? 'Catalogue updated' : "Couldn't refresh. Your saved catalogue is still here.");
      this.rfTimer = window.setTimeout(() => this.refreshState('idle'), 3000);
    }
  }

  // Refresh catalogue left this menu for the top bar's refresh button
  private profileMenu() {
    menu([
      { label: 'My list', ok: () => this.go('mylist') },
      { label: 'Settings', ok: () => this.go('settings') },
      { label: 'Switch provider', ok: () => this.go('providers', undefined, true) },
      { label: 'Sign out', ok: () => brain().signOut().then(() => this.go('providers', undefined, true)) },
    ], { id: 'pmenu' });
  }

  register(s: Screen) {
    this.screens[s.name] = s;
    s.el.hidden = true;
    this.stage.insertBefore(s.el, this.topbar);
    const back = s.layer.onBack;
    s.layer.onBack = () => (back && back()) || this.back();
  }

  screen(n: string): Screen { return this.screens[n]; }

  /** Open a screen. `top`: a top-menu entry, which starts a fresh history from Home. */
  go(n: string, arg?: any, top = false) {
    const s = this.screens[n];
    if (!s) return;
    const mine = ++this.goNo;
    if (this.swap && (n === 'player' || n === 'detail')) {
      // the lists are being replaced: it opens when they are in, at the title's new id
      this.swap.then(async moved => {
        const id = n === 'detail' ? arg : arg && arg.id;
        if (moved && id) {
          const ids = await moved([id as string].concat((n === 'player' && arg.list) || []));
          if (!ids[0]) return;
          arg = n === 'detail' ? ids[0] : Object.assign({}, arg, { id: ids[0] }, arg.list ? { list: ids.slice(1).filter(x => x) } : {});
        }
        if (mine === this.goNo) this.go(n, arg, top);
      }).catch(() => undefined);
      return;
    }
    if (top) {
      const home = this.hist.length ? this.hist[0] : null;
      this.hist = home && home.s.name === 'home' && n !== 'home' && !s.bare ? [home] : [];
    }
    this.hist.push({ s, arg });
    this.showEntry(this.hist[this.hist.length - 1], false);
  }

  /** Replace the current screen without keeping it in the history. */
  replace(n: string, arg?: any) {
    this.hist.pop();
    this.go(n, arg);
  }

  /** Back: the previous screen; on Home, "Press Back again to exit". */
  back(): boolean {
    this.goNo++;
    if (this.hist.length > 1) {
      this.hist.pop();
      this.showEntry(this.hist[this.hist.length - 1], true);
      return true;
    }
    if (this.cur && this.cur.name !== 'home' && !this.cur.bare) { this.go('home', undefined, true); return true; }
    const now = Date.now();
    if (now - this.exitAsked < 2500) { platform().exit(); return true; }
    this.exitAsked = now;
    toast('Press Back again to exit');
    return true;
  }

  private showEntry(e: Entry, back: boolean) {
    const old = this.cur;
    if (old && old !== e.s) {
      this.takeDetails(); // before the new screen reads its lists
      if (old.leave) old.leave();
      old.el.hidden = true;
      engine.pop(old.layer);
    }
    // whatever was open over the old screen (a menu, a panel) closes with it
    engine.layers.slice().forEach(l => { if (l !== e.s.layer) engine.pop(l); });
    this.cur = e.s;
    this.topbar.hidden = !!e.s.bare;
    this.offbar.style.display = e.s.bare ? 'none' : '';
    Object.keys(this.navBtns).forEach(k => this.navBtns[k].classList.toggle('on', k === e.s.nav));
    if (!e.s.bare && e.s.layer.zones.indexOf(this.topZone) < 0) e.s.layer.add(this.topZone);
    // the TV draws the video behind the page: nothing opaque may cover it while the player shows
    document.documentElement.classList.toggle('seethrough', e.s.name === 'player');
    e.s.el.hidden = false;
    engine.push(e.s.layer);
    e.s.show(e.arg, back);
    this.shows.forEach(f => f());
  }

  private shows: (() => void)[] = [];
  /** `f` runs whenever a screen is shown. */
  onShow(f: () => void) { this.shows.push(f); }

  // ----- the lists replaced by a refresh in the background
  /** going on now; a title opened meanwhile waits for it */
  private swap: Promise<Moved | null> | null = null;
  private goNo = 0;
  private refreshers: ((moved: Moved | null) => void | Promise<void>)[] = [];
  /** `f` runs after a refresh: `moved` says where the ids went, null when the lists are as they were. */
  onRefreshed(f: (moved: Moved | null) => void | Promise<void>) { this.refreshers.push(f); }

  /** Replaces the lists with `work`, then every open title page and list follows its titles. */
  async replaceLists(work: () => Promise<Moved | null>): Promise<void> {
    const all = (async () => {
      try {
        const moved = await work();
        if (moved) await this.follow(moved);
        return moved;
      } finally {
        this.swap = null;
      }
    })();
    this.swap = all;
    const moved = await all;
    this.refreshers.forEach(f => {
      const p = f(moved);
      if (p) p.catch(e => console.warn('After the refresh: ' + (e && e.message)));
    });
  }

  /** The title pages open now or behind the open screen get their new ids; one whose title is gone closes. */
  private async follow(moved: Moved) {
    // a tile's menu names its title by the old id
    engine.layers.slice().forEach(l => { if (l.name === 'menu' || l.name === 'dialog') engine.pop(l); });
    const pages = this.hist.filter(e => e.s.name === 'detail');
    if (!pages.length) return;
    const ids = await moved(pages.map(e => e.arg as string));
    const gone = pages.filter((e, i) => { if (ids[i]) e.arg = ids[i]; return !ids[i]; });
    const last = this.hist[this.hist.length - 1];
    this.hist = this.hist.filter(e => gone.indexOf(e) < 0);
    const closes = gone.indexOf(last) >= 0;
    if ((closes || last.s.name !== 'detail') && pages[0].s.stale) pages[0].s.stale();
    if (!closes) return;
    if (this.hist.length) this.showEntry(this.hist[this.hist.length - 1], true);
    else this.go('home', undefined, true);
  }

  /** Light a top-menu entry (a screen that belongs to Movies or Series). */
  lightNav(n: string) { Object.keys(this.navBtns).forEach(k => this.navBtns[k].classList.toggle('on', k === n)); }

  /** The top bar turns solid once the page has scrolled. */
  solidTop(on: boolean) { this.topbar.classList.toggle('solid', on); }

  offline(on: boolean) { this.offbar.classList.toggle('show', on); }

  /** Something in My list, favourites or Continue watching changed. */
  changed() { this.watchers.forEach(f => f()); }
  onChange(f: () => void) { this.watchers.push(f); }

  // Details found while the app is open (years, genres, …) change filters and Home's rows. They
  // go into the lists when the screen showing them is left or a filter is opened, as on the PC.
  private fill: (() => Promise<void>) | null = null;
  private filled: (() => Promise<void>)[] = [];
  /** `fill` puts them into the lists. */
  newDetails(fill: () => Promise<void>) {
    this.fill = fill;
    if (!this.cur || ['home', 'movies', 'series', 'mylist', 'search'].indexOf(this.cur.name) < 0) this.takeDetails();
  }
  /** Puts them in now, if any wait; done once every screen has read its lists again. */
  takeDetails(): Promise<void> {
    const f = this.fill;
    if (!f) return Promise.resolve();
    this.fill = null;
    return f().then(() => Promise.all(this.filled.map(x => x()))).then(() => this.changed()).catch(() => undefined);
  }
  get detailsWait(): boolean { return !!this.fill; }
  /** `f` runs when they are in. */
  onDetails(f: () => Promise<void>) { this.filled.push(f); }
}

export const app = new App();
export { toast };
