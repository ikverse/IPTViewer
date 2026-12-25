// A pretend brain over the made-up sample catalogue, shaped like the real one will be:
// every answer is a promise, lists come in pages. Its rules are simple copies of the PC's
// (resume 5 s earlier, finished at 95%, newest first); the real ones come from Session A.

import type { Brain, Provider, ProviderForm, SyncStep, SyncEnd, Home, HomeRow, PosterItem, WideItem, BannerItem, Category, Filter, FilterValue, Choice, Channel, Page, Detail, SearchGroup, SearchItem, PlayInfo, SkipOffer, SettingsData, TitleKind, Season, MatchCard, MatchesData } from '../services.ts';
import { movies, series, channels, COLORS } from './sample.ts';
import { app } from '../app.ts';
import type { SMovie, SSeries, SChannel } from './sample.ts';

const wait = <T>(v: T, ms = 30): Promise<T> => new Promise(r => setTimeout(() => r(v), ms));

export function clock(sec: number): string {
  sec = Math.max(0, Math.floor(sec));
  const h = Math.floor(sec / 3600), m = Math.floor(sec / 60) % 60, s = sec % 60;
  const p = (x: number) => (x < 10 ? '0' : '') + x;
  return h ? `${h}:${p(m)}:${p(s)}` : `${m}:${p(s)}`;
}

type Title = SMovie | SSeries;
const isSeries = (t: Title): t is SSeries => t.id[0] === 's';
const EP_LEN = 50 * 60;

interface Pos { pos: number; len: number; at: number; }

export function standInBrain(): Brain {
  const providers: Provider[] = [
    { id: 'p1', name: 'Home', status: 'Active until 14 June 2027', state: 'ok', synced: 'Last synced today at 20:58', address: 'http://provider.example:8080', username: 'family' },
    { id: 'p2', name: 'Holiday flat', status: 'Can’t be reached', state: 'bad', synced: 'Last synced 3 days ago', address: 'http://other.example', username: 'flat' },
  ];
  const listed: { [id: string]: boolean } = { m3: true, m50: true, s2: true };
  const favs: { [id: string]: boolean } = { c1: true, c2: true, c7: true, c12: true };
  /** Continue watching live TV: (channel id, version), newest first */
  let recent: [string, string][] = [];
  let t0 = 100;
  const positions: { [key: string]: Pos } = {
    'm5': { pos: 53 * 60 + 36, len: 97 * 60 + 34, at: t0++ },
    's1:1:7': { pos: 39 * 60 + 29, len: EP_LEN, at: t0++ },
    'm52': { pos: 20 * 60, len: 104 * 60, at: t0++ },
    's4:1:2': { pos: 15 * 60, len: EP_LEN, at: t0++ },
    's3:1:4': { pos: 26 * 60, len: EP_LEN, at: t0++ },
  };
  const watched: { [key: string]: boolean } = { 's1:1:1': true, 's1:1:2': true, 's1:1:3': true, 's1:1:4': true, 's1:1:5': true, 's1:1:6': true };
  const marks: { [id: string]: { intro?: number; introEnd?: number; outro?: number } } = {};
  const settings: { [k: string]: string } = { autoskip: 'Off', audio: 'Arabic', subs: 'Off', textsize: 'Medium', matches: 'On' };
  let syncEmail: string | null = null;
  const accountFns: (() => void)[] = [];
  let synced = false;

  const all = (): Title[] => (movies as Title[]).concat(series);
  const find = (id: string): Title | undefined => all().find(t => t.id === id);
  const quality = (t: Title) => t.quality.join(' / ');
  /** a made-up IMDb rating on most titles */
  const imdbOf = (t: Title) => {
    const n = t.title.length;
    return n % 5 ? { imdb: (5 + (n * 7 % 40) / 10).toFixed(1), votes: ['950', '12K', '184K', '2.1M'][n % 4] } : {};
  };
  const posterOf = (t: Title): PosterItem => ({ id: t.id, kind: isSeries(t) ? 'series' : 'movie', title: t.title, caption: `${t.year} · ${t.genre}`, color: t.color, listed: !!listed[t.id], ...imdbOf(t) });
  const notShow = (t: Title) => t.genre !== 'Wrestling' && t.genre !== 'Sports';

  function continueItems(): WideItem[] {
    const out: WideItem[] = [];
    Object.keys(positions).sort((a, b) => positions[b].at - positions[a].at).forEach(key => {
      const p = positions[key];
      if (p.pos / p.len >= 0.95) return;
      const [id, se, ep] = key.split(':');
      const t = find(id);
      if (!t) return;
      const left = clock(p.len - p.pos) + ' left';
      out.push({ id, key, kind: isSeries(t) ? 'series' : 'movie', title: t.title, caption: se ? `S${se} E${ep} · ${left}` : left, progress: p.pos / p.len, color: t.color, listed: !!listed[id], ...imdbOf(t) });
    });
    return out;
  }

  // ------------------------------------------------------------- filters
  const KEYS: [string, string][] = [['lang', 'Language'], ['year', 'Year'], ['genre', 'Genre'], ['quality', 'Quality'], ['country', 'Country'], ['collection', 'Collection'], ['actor', 'Actor'], ['audio', 'Audio']];
  const valuesOf = (t: Title, key: string): string[] => {
    switch (key) {
      case 'lang': return [t.lang];
      case 'year': return [String(t.year)];
      case 'genre': return [t.genre];
      case 'quality': return t.quality;
      case 'country': return t.country === 'USA' || t.country === 'UK' ? [] : [t.country];
      case 'collection': return t.collection ? [t.collection] : [];
      case 'actor': return t.actors;
      case 'audio': return [t.audio];
    }
    return [];
  };
  const matches = (t: Title, c: Choice) => Object.keys(c).every(k => {
    const v = valuesOf(t, k);
    return c[k] === 'Other' ? v.length === 0 : v.indexOf(c[k]) >= 0;
  });
  type Counted = Filter & { values: FilterValue[] };
  const others = (c: Choice, key: string): Choice => { const o: Choice = {}; Object.keys(c).forEach(k => { if (k !== key) o[k] = c[k]; }); return o; };
  function filtersFor(list: Title[]): Counted[] {
    const out: Counted[] = [];
    for (const [key, name] of KEYS) {
      const counts: { [v: string]: number } = {};
      let other = 0;
      for (const t of list) {
        const v = valuesOf(t, key);
        if (!v.length) other++;
        v.forEach(x => counts[x] = (counts[x] || 0) + 1);
      }
      const values = Object.keys(counts).sort((a, b) => key === 'year' ? Number(b) - Number(a) : counts[b] - counts[a] || (a < b ? -1 : 1)).map(v => ({ id: v, name: v, count: counts[v] }));
      if (!values.length) continue;
      if (other && other < list.length) values.push({ id: 'Other', name: 'Other', count: other });
      out.push({ key, name, values });
    }
    return out;
  }
  const chFilters = (list = channels): Counted[] => {
    const f = (key: keyof SChannel, name: string): Counted => {
      const counts: { [v: string]: number } = {};
      list.forEach(c => counts[c[key] as string] = (counts[c[key] as string] || 0) + 1);
      return { key, name, values: Object.keys(counts).sort().map(v => ({ id: v, name: v, count: counts[v] })) };
    };
    const q: { [v: string]: number } = {};
    list.forEach(c => c.versions.forEach(v => q[v] = (q[v] || 0) + 1));
    return [f('country', 'Country'), f('genre', 'Genre'), { key: 'quality', name: 'Quality', values: Object.keys(q).map(v => ({ id: v, name: v, count: q[v] })) }];
  };
  const chMatch = (c: SChannel, ch: Choice) => Object.keys(ch).every(k => k === 'quality' ? c.versions.indexOf(ch[k]) >= 0 : (c as any)[k] === ch[k]);
  const chOut = (c: SChannel): Channel => ({ id: c.id, num: c.num, name: c.name, color: c.color, catName: c.cat, versions: c.versions, fav: !!favs[c.id] });

  function episodesOf(s: SSeries): Season[] {
    return s.seasons.map((n, si) => ({
      num: si + 1,
      episodes: Array.from({ length: n }, (_, e) => {
        const key = `${s.id}:${si + 1}:${e + 1}`;
        const p = positions[key];
        const len = EP_LEN - ((e * 97) % 600);
        let state = clock(len), progress = 0;
        if (watched[key]) { state = 'Watched'; progress = 1; }
        else if (p) { state = clock(p.len - p.pos) + ' left'; progress = p.pos / p.len; }
        return { id: key, num: e + 1, title: `Episode ${e + 1}`, state, progress, color: s.color };
      }),
    }));
  }

  const brain: Brain = {
    providers: () => wait(providers.slice()),
    chooseProvider: () => wait(undefined),
    removeProvider: id => { const i = providers.findIndex(p => p.id === id); if (i >= 0) providers.splice(i, 1); return wait(undefined); },
    saveProvider: (f: ProviderForm) => {
      if (!/^https?:\/\/[^\s/]+/.test(f.address)) return wait({ ok: false, error: 'The address should look like http://provider.example:8080' }, 400);
      if (!f.username) return wait({ ok: false, error: 'Type the username your provider gave you.' }, 300);
      if (f.username === 'wrong') return wait({ ok: false, error: 'The provider did not accept this username and password.' }, 700);
      const old = f.id ? providers.find(p => p.id === f.id) : undefined;
      if (old) { old.name = f.name || old.name; old.address = f.address; old.username = f.username; }
      else providers.push({ id: 'p' + (providers.length + 9), name: f.name || 'My provider', status: 'Active until 14 June 2027', state: 'ok', synced: 'Not synced yet', address: f.address, username: f.username });
      return wait({ ok: true }, 600);
    },
    sync: (step: (s: SyncStep[]) => void): Promise<SyncEnd> => new Promise(done => {
      const steps: SyncStep[] = [{ label: 'Channels', done: 0, total: channels.length }, { label: 'Movies', done: 0, total: movies.length }, { label: 'Series', done: 0, total: series.length }, { label: 'Reading names and tags', done: 0, total: 0 }];
      let i = 0;
      const tick = () => {
        const s = steps[i];
        if (s.total) s.done = Math.min(s.total, s.done + Math.ceil(s.total / 4));
        else s.done = 1;
        if (s.done >= s.total) i++;
        step(steps.map(x => ({ label: x.label, done: x.done, total: x.total })));
        if (i < steps.length) setTimeout(tick, 220); else { synced = true; setTimeout(() => done((window as any).__expired ? 'expired' : 'ok'), 300); }
      };
      setTimeout(tick, 200);
    }),
    refresh: () => {
      app.refreshState('busy');
      setTimeout(() => { app.refreshState((window as any).__refreshFails ? 'failed' : 'ok', true); app.changed(); }, 1500);
    },
    accountLine: () => wait('Active until 14 June 2027'),
    signOut: () => wait(undefined),
    onProvidersChanged: () => { /* the stand-in's statuses never change */ },
    expiredText: () => wait('The provider says this account ended on 1 December 2026. Renew it with your provider, then try again.'),

    home: () => {
      const byNew = (l: Title[]) => l.slice().sort((a, b) => b.added - a.added);
      const mv = byNew(movies.filter(notShow));
      const banner: BannerItem[] = mv.slice(0, 5).map(t => ({ id: t.id, title: t.title, kicker: 'Movie · Recently added', meta: `${t.year} · ${quality(t)} · ${t.lang} · ${t.genre} · Recently added`, color: t.color, listed: !!listed[t.id] }));
      const first = banner.length ? banner[0].id : '';
      const rows: HomeRow[] = [];
      const add = (title: string, items: (PosterItem | WideItem)[], wide = false) => { if (items.length) rows.push({ title, wide, items }); };
      add('Continue watching', continueItems(), true);
      const recentItems: WideItem[] = [];
      recent.forEach(([cid, v]) => {
        const c = channels.find(x => x.id === cid);
        if (c) recentItems.push({ id: c.id, key: c.id, kind: 'live', title: c.name, caption: `${c.num} · ${c.cat}`, progress: 0, color: c.color, listed: !!favs[c.id], live: true, version: v });
      });
      add('Continue watching live TV', recentItems, true);
      add('Recently added Arabic movies', mv.filter(t => t.lang === 'Arabic' && t.id !== first).slice(0, 20).map(posterOf));
      add('Recently added English movies', mv.filter(t => t.lang === 'English' && t.id !== first).slice(0, 20).map(posterOf));
      add('Recently added Arabic series', byNew(series.filter(t => t.lang === 'Arabic')).slice(0, 20).map(posterOf));
      add('Recently added English series', byNew(series.filter(t => t.lang === 'English')).slice(0, 20).map(posterOf));
      add('My list', all().filter(t => listed[t.id]).map(posterOf));
      add('Because you watched ' + find('m5')!.title, movies.filter(t => t.genre === find('m5')!.genre && t.id !== 'm5').map(posterOf));
      add('With Nour Selim', all().filter(t => t.actors.indexOf('Nour Selim') >= 0).map(posterOf));
      add('Ramadan 2026', all().filter(t => t.collection === 'Ramadan 2026').map(posterOf));
      add('Top rated', movies.filter(notShow).filter((_, i) => i % 4 === 1).map(posterOf));
      return wait({ banner, rows }, 60);
    },

    liveCategories: (c: Choice) => {
      const list = channels.filter(x => chMatch(x, c));
      const cats: Category[] = [{ id: 'fav', name: 'Favourites', count: list.filter(x => favs[x.id]).length }, { id: 'all', name: 'All', count: list.length }];
      const seen: string[] = [];
      list.forEach(x => { if (seen.indexOf(x.cat) < 0) seen.push(x.cat); });
      seen.forEach(name => cats.push({ id: name, name, count: list.filter(x => x.cat === name).length }));
      return wait(cats);
    },
    liveFilters: () => wait(chFilters()),
    channels: (cat: string, c: Choice) => wait(channels.filter(x => chMatch(x, c) && (cat === 'all' || (cat === 'fav' ? favs[x.id] : x.cat === cat))).map(chOut)),
    toggleFavourite: id => { favs[id] = !favs[id]; return wait(favs[id]); },

    filters: (kind: TitleKind) => wait(filtersFor(kind === 'movie' ? movies : series)),
    filterValues: (list: TitleKind | 'live', key: string, c: Choice) => {
      const rest = others(c, key);
      const all = list === 'live' ? chFilters(channels.filter(x => chMatch(x, rest))) : filtersFor((list === 'movie' ? movies as Title[] : series as Title[]).filter(t => matches(t, rest)));
      const f = all.find(x => x.key === key);
      return wait(f ? f.values : []);
    },
    page: (kind: TitleKind, c: Choice, offset: number, limit: number): Promise<Page> => {
      const list = (kind === 'movie' ? movies as Title[] : series as Title[]).filter(t => matches(t, c)).sort((a, b) => b.added - a.added);
      return wait({ total: list.length, offset, items: list.slice(offset, offset + limit).map(posterOf) }, 80);
    },
    myList: () => wait(all().filter(t => listed[t.id]).map(posterOf)),

    detail: (id: string): Promise<Detail> => {
      const t = find(id)!;
      let playLabel = 'Play', playId = id;
      const seasons = isSeries(t) ? episodesOf(t) : [];
      if (isSeries(t)) {
        const keys = Object.keys(positions).filter(k => k.indexOf(id + ':') === 0).sort((a, b) => positions[b].at - positions[a].at);
        if (keys.length) { const [, se, ep] = keys[0].split(':'); playLabel = `Resume S${se} E${ep} from ${clock(positions[keys[0]].pos)}`; playId = keys[0]; }
        else { playLabel = 'Play S1 E1'; playId = `${id}:1:1`; }
      } else if (positions[id]) playLabel = `Resume from ${clock(positions[id].pos)}`;
      return wait({
        id, kind: isSeries(t) ? 'series' : 'movie', title: t.title, kicker: (isSeries(t) ? 'Series' : 'Movie') + ' · ' + t.genre,
        meta: `${t.year} · ${quality(t)}`, tags: [t.lang, t.country === 'USA' || t.country === 'UK' ? '' : t.country, t.genre, t.collection].filter(Boolean).join(' · '),
        color: t.color, listed: !!listed[id], playLabel, playId,
        from: 'Provider category: ' + t.cat, listedAs: 'Listed as: ' + t.quality.map(q => `${q} ${t.title}`).join('  /  '), seasons,
        moreTitle: isSeries(t) ? '' : 'More ' + t.genre, more: isSeries(t) ? [] : movies.filter(x => x.genre === t.genre && x.id !== id).slice(0, 4).map(posterOf),
      });
    },

    search: (q: string): Promise<SearchGroup[]> => {
      const w = q.trim().toLowerCase();
      if (!w) return wait([]);
      const words = w.split(/\s+/);
      const hit = (s: string) => words.every(x => s.toLowerCase().indexOf(x) >= 0);
      const groups: SearchGroup[] = [];
      const ch: SearchItem[] = channels.filter(c => hit(c.name + ' ' + c.cat)).map(c => ({ id: c.id, kind: 'live', title: c.name, sub: `${c.num} · ${c.cat}`, side: c.versions.join(' · '), color: c.color }));
      const mv: SearchItem[] = movies.filter(t => hit([t.title, t.lang, t.genre, t.year, t.actors.join(' ')].join(' '))).map(t => ({ id: t.id, kind: 'movie', title: t.title, sub: `${t.year} · ${t.lang} · ${t.genre}`, side: quality(t), color: t.color }));
      const se: SearchItem[] = series.filter(t => hit([t.title, t.lang, t.genre, t.year, t.actors.join(' ')].join(' '))).map(t => ({ id: t.id, kind: 'series', title: t.title, sub: `${t.year} · ${t.lang} · ${t.genre}`, side: t.seasons.length + (t.seasons.length > 1 ? ' seasons' : ' season'), color: t.color }));
      if (ch.length) groups.push({ title: 'Channels', items: ch });
      if (mv.length) groups.push({ title: 'Movies', items: mv });
      if (se.length) groups.push({ title: 'Series', items: se });
      return wait(groups, 50);
    },
    suggestions: () => wait(['stadium 1', 'ramadan 2026', 'arabic comedy movies', 'maya corran', 'مسلسلات تركي', 'english horror 2026', 'delta channels']),

    toggleList: id => { listed[id] = !listed[id]; return wait(listed[id]); },
    removeContinue: key => { delete positions[key]; return wait(undefined); },
    removeRecentChannel: id => { recent = recent.filter(r => r[0] !== id); return wait(undefined); },

    play: (id: string, version?: string): Promise<PlayInfo> => {
      if (id[0] === 'c') {
        const c = channels.find(x => x.id === id)!;
        const v = version || c.versions[0];
        recent = [[id, v] as [string, string]].concat(recent.filter(r => r[0] !== id)).slice(0, 10);
        return wait({ id, kind: 'live', title: c.name, kicker: `${c.num} · ${c.cat} · ${v}`, videoTitle: c.name.replace(/ \d+$/, ''), color: c.color, url: c.name === 'OFF AIR TEST' ? 'standin://broken' : 'standin://live/' + id, start: 0, length: 0, versions: c.versions, version: v, channel: chOut(c), catName: c.cat });
      }
      const [tid, se, ep] = id.split(':');
      const t = find(tid)!;
      const key = id;
      const p = positions[key];
      const len = se ? EP_LEN : (t as SMovie).minutes * 60 + 34;
      const start = p && p.pos / p.len < 0.95 ? Math.max(0, p.pos - 5) : 0;
      const v = version || t.quality[0];
      return wait({
        id, kind: se ? 'episode' : 'movie', title: se ? `Episode ${ep}` : t.title,
        kicker: se ? `${t.title} · Season ${se} · Episode ${ep}` : `${t.year} · ${quality(t)}`, videoTitle: t.title,
        color: t.color, url: 'standin://vod/' + id, start, length: len, versions: t.quality, version: v,
        seriesId: se ? tid : undefined, season: se ? Number(se) : undefined, episode: ep ? Number(ep) : undefined,
      });
    },
    savePosition: (id, pos, len) => {
      if (id[0] === 'c' || !len) return wait(undefined);
      if (pos / len >= 0.95) { delete positions[id]; watched[id] = true; }
      else if (pos > 10) positions[id] = { pos, len, at: ++t0 };
      return wait(undefined);
    },
    nextEpisode: (id: string) => {
      const [tid, se, ep] = id.split(':');
      const s = series.find(x => x.id === tid);
      if (!s || !se) return wait(null);
      const sn = Number(se), en = Number(ep);
      if (en < s.seasons[sn - 1]) return wait(`${tid}:${sn}:${en + 1}`);
      if (sn < s.seasons.length) return wait(`${tid}:${sn + 1}:1`);
      return wait(null);
    },
    skipOffer: (id: string, pos: number): Promise<SkipOffer | null> => {
      const m = marks[id.split(':')[0]];
      if (!m) return wait(null, 0);
      if (m.intro !== undefined && m.introEnd !== undefined && pos >= m.intro && pos < m.introEnd) return wait({ label: 'Skip intro', to: m.introEnd, next: false }, 0);
      if (m.outro !== undefined && pos >= m.outro) return wait({ label: id.indexOf(':') > 0 ? 'Next episode' : 'Skip credits', to: 0, next: id.indexOf(':') > 0 }, 0);
      return wait(null, 0);
    },
    setMark: (id, which, pos) => {
      const k = id.split(':')[0];
      const m = marks[k] || (marks[k] = {});
      m[which] = pos;
      return wait(which === 'intro' ? `Intro start marked: ${clock(pos)}` : which === 'introEnd' ? `Intro marked: ${clock(m.intro || 0)} – ${clock(pos)}` : `Credits marked: the last ${clock(0)}`);
    },
    hasMarks: id => wait(!!marks[id.split(':')[0]]),
    clearMarksOf: id => { delete marks[id.split(':')[0]]; return wait(undefined); },

    settings: (): Promise<SettingsData> => wait({ account: 'Active until 14 June 2027', synced: `Today 20:58 · ${channels.length} channels · ${movies.length} movies · ${series.length} series`, autoskip: settings.autoskip, audio: settings.audio, subs: settings.subs, version: '0.1 (sample data)', textSize: settings.textsize, matches: settings.matches, syncEmail: syncEmail, syncLine: syncEmail ? 'Last synced today at 20:58' : '' }),
    cycleSetting: key => {
      const loops: { [k: string]: string[] } = { autoskip: ['Off', 'On'], audio: ['Arabic', 'English', 'Original'], subs: ['Off', 'Arabic', 'English'], textsize: ['Small', 'Medium', 'Large'], matches: ['On', 'Off'] };
      const l = loops[key];
      settings[key] = l[(l.indexOf(settings[key]) + 1) % l.length];
      return wait(undefined);
    },
    clearHistory: () => { Object.keys(positions).forEach(k => delete positions[k]); Object.keys(watched).forEach(k => delete watched[k]); return wait(undefined); },
    clearMarks: () => { Object.keys(marks).forEach(k => delete marks[k]); return wait(undefined); },
    exportSettings: () => wait('Settings saved to IPTViewer-settings.json'),
    previewImport: () => wait({ lines: ['Home: 2 in My list, 3 watch positions'] }),
    importSettings: () => wait('Settings imported'),
    onPoster: () => { /* the stand-in finds no posters */ },
    badges: ids => wait(ids.map(() => ['', ''] as [string, string])),
    detailsLines: () => wait(null),
    onDetailsLines: () => { /* nothing is looked up */ },
    matches: (filter: string): Promise<MatchesData> => {
      // made-up matches on the sample's sports channels (STADIUM 1, STADIUM 2, VALLEY SPORT)
      const ch = (id: string) => ({ id, name: channels.find(c => c.id === id)!.name });
      const card = (id: string, home: string, away: string, competition: string, time: string, live: boolean, chans: string[], note = ''): MatchCard => ({
        id, home, away, homeIni: home.slice(0, 2).toUpperCase(), awayIni: away.slice(0, 2).toUpperCase(), competition, time, live, chans: chans.map(ch),
        note: note || (live ? 'since ' + time : chans.length ? '' : 'Not in your channels'),
      });
      const groups = [
        { title: 'Live now', cards: [card('k1', 'Arsenal', 'Manchester United', 'Premier League', '20:58', true, ['c1', 'c2']), card('k2', 'Al Ahly', 'Esperance de Tunis', 'CAF Champions League', '20:58', true, ['c5'])] },
        { title: 'Today', cards: [card('k3', 'Real Madrid', 'Sevilla', 'LaLiga', '21:43', false, ['c2']), card('k4', 'Inter', 'Napoli', 'Serie A', '21:28', false, ['c1'])] },
        { title: 'Tomorrow · Sat 19 Dec', cards: [card('k5', 'Liverpool', 'Chelsea', 'Premier League', '17:58', false, ['c1']), card('k6', 'Zamalek', 'Simba', 'CAF Confederation Cup', '18:58', false, ['c5']), card('k7', 'Barcelona', 'Valencia', 'LaLiga', '22:43', false, [])] },
      ];
      const filters = ['All', 'Premier League', 'CAF Champions League', 'LaLiga', 'Serie A', 'CAF Confederation Cup'];
      const f = filters.indexOf(filter) >= 0 ? filter : 'All';
      const shown = groups.map(g => ({ title: g.title, cards: g.cards.filter(c => f === 'All' || c.competition === f) })).filter(g => g.cards.length);
      return wait({ on: settings.matches !== 'Off', state: 'ok', message: '', stale: '', live: 2, filters, filter: f, groups: shown });
    },
    matchesRetry: () => { /* the stand-in has nothing to download */ },
    onMatches: () => { /* the stand-in's matches do not change */ },
    // the IPTViewer account: the stand-in signs in with any valid-looking email
    accountSignIn: (email: string, password: string) => {
      if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email.trim())) return wait({ ok: false, error: 'Enter a valid email address.' });
      if (password.length < 8) return wait({ ok: false, error: 'Use a password of at least 8 characters.' });
      syncEmail = email.trim();
      accountFns.forEach(f => f());
      return wait({ ok: true });
    },
    accountForgot: () => wait({ ok: true, message: 'If an account uses this email, a link to reset its password is on its way.' }),
    accountEmail: () => wait(syncEmail),
    syncNow: () => { /* nothing to sync in the sample */ },
    accountSignOut: () => { syncEmail = null; accountFns.forEach(f => f()); return wait(undefined); },
    onAccount: (fn: () => void) => { accountFns.push(fn); },
    diagnostics: () => wait([{ title: 'Start-up', rows: [['First screen shown', '0.40 s from launch'] as [string, string]] }, { title: 'This TV', rows: [['Login storage', 'Stand-in'] as [string, string]] }]),
  };
  void synced; void COLORS;
  return brain;
}
