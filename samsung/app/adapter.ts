// The screens' Brain (ui/services.ts) over the real brain (contract/brain.d.ts) and the
// app's own parts (account.ts). Where the two shapes differ, this bridges them:
// - progress: the brain says 0–100, the screens 0–1; colours: `colour` → `color`
// - channels come from the brain in pages; the screens take a whole category
// - a series' episodes need the provider's episode list first (fetched here)
// - the player's facts (title, versions, resume point, address) come from one call, `play`
// - skip marks: the screens mark points; the brain takes an intro (start, end) and an outro
//   (seconds before the end)

import type { Brain as Core, ChannelRow, Detail as CoreDetail, Facet, FacetValue, Filters, Tile, ContinueTile, RecentChannel } from "../contract/brain";
import type { Network } from "../contract/platform";
import type {
  Brain, Category, Channel, Choice, Detail, Episode, Filter, Home, HomeRow, MatchesData, Page, PlayInfo, PosterItem, SearchGroup,
  SettingsData, SkipOffer, TitleKind, WideItem,
} from "../ui/services.ts";
import { app } from "../ui/app.ts";
import { Account, nowSecs, tzOffset } from "./account";
import type { Backup } from "./backup";
import type { Cloud } from "./cloud";
import type { Diagnostics } from "./diagnostics";
import type { Matches } from "./matches";
import { MATCH_DAYS } from "./matches";
import type { Details } from "./details";
import type { Posters } from "./posters";

const CHANNEL_PAGE = 500;
const EPISODES_MS = 30000;

export function clock(sec: number): string {
  sec = Math.max(0, Math.floor(sec));
  const h = Math.floor(sec / 3600), m = Math.floor(sec / 60) % 60, s = sec % 60;
  const p = (x: number) => (x < 10 ? "0" : "") + x;
  return h ? `${h}:${p(m)}:${p(s)}` : `${m}:${p(s)}`;
}

const year = () => new Date().getFullYear();
/** Today, in days since 1970-01-01, local. */
const today = () => { const d = new Date(); return Math.floor((d.getTime() - d.getTimezoneOffset() * 60000) / 86400000); };
const kindOf = (id: string): TitleKind => (id.charAt(0) === "s" ? "series" : "movie");
const isChannel = (id: string) => /^st/.test(id);
/** The movie or series a position key belongs to: "s3:2:5" → "s3". */
const titleOf = (key: string) => key.split(":")[0];

function channel(c: ChannelRow, catName: string): Channel {
  return { id: c.id, num: c.num, name: c.name, color: c.colour, catName, versions: c.versions.map((v) => v.label), fav: c.fav, logo: c.logo || undefined };
}

/** The screens' category ids: "fav" and "all" stand for the brain's names. */
const categoryName = (cat: string) => (cat === "fav" ? "Favourites" : cat === "all" ? "All" : cat);

export interface AdapterParts {
  core: Core;
  account: Account;
  network: Network;
  /** the playing stream's length in seconds (0 while unknown) */
  playingLength(): number;
  version: string;
  posters: Posters;
  details: Details;
  matches: Matches;
  backup: Backup;
  diagnostics: Diagnostics;
  cloud: Cloud;
  /** false on a TV that gives apps no USB stick (LG): Settings leaves Export and Import out */
  usbFiles?: boolean;
}

export function screenBrain(x: AdapterParts): Brain {
  const { core, account, network, posters, details, backup } = x;

  /** the provider's poster, else one found on TVmaze or Wikipedia (asked for in the background) */
  const pic = (id: string, kind: string, title: string, provider: string) => posters.pick(id, kind, title, provider);
  const poster = (t: Tile): PosterItem =>
    ({ id: t.id, kind: t.kind, title: t.title, caption: t.caption, color: t.colour, poster: pic(t.id, t.kind, t.title, t.poster), listed: t.listed, imdb: t.imdb, votes: t.votes });
  const wide = (t: ContinueTile): WideItem =>
    ({ id: t.id, key: t.key, kind: kindOf(t.id), title: t.title, caption: t.sub, progress: t.pct / 100, color: t.colour, still: pic(t.id, kindOf(t.id), t.title, t.poster), listed: t.listed, imdb: t.imdb, votes: t.votes });
  /** a "Continue watching live TV" channel: its colour and name, as Live TV's preview */
  const recent = (c: RecentChannel): WideItem =>
    ({ id: c.id, key: c.id, kind: "live", title: c.name, caption: c.sub, progress: 0, color: c.colour, listed: c.fav, live: true, version: (c.versions[c.version] || c.versions[0] || { label: "" }).label || undefined });
  /** browsing waits for the saved catalogue to load */
  const ready = () => account.ready;
  /** the category the Live TV screen showed last (the player's channel list) */
  let lastCategory = "All";
  /** where an intro mark started, per title */
  const introStart: { [id: string]: number } = {};

  async function episodes(seriesId: string): Promise<void> {
    if (account.episodesRead.has(seriesId)) return;
    const url = await core.episodesRequest(seriesId);
    const text = await network.getText(url, { timeoutMs: EPISODES_MS });
    await core.readEpisodes(seriesId, text);
    account.episodesRead.add(seriesId);
  }

  async function facetFilters(list: "live" | "movies" | "series"): Promise<Filter[]> {
    return (await core.filters(list, {})).map((f) => ({ key: f.facet, name: f.facet }));
  }

  const filtersOf = (c: Choice): Filters => {
    const out: Filters = {};
    Object.keys(c).forEach((k) => (out[k as Facet] = c[k]));
    return out;
  };

  function episodeRows(d: CoreDetail): Episode[] {
    return d.episodes.map((e) => ({ id: e.key, num: e.num, title: e.title, state: e.state, progress: e.pct / 100, color: d.colour, still: e.picture || undefined }));
  }

  async function detail(id: string): Promise<Detail> {
    await ready();
    if (kindOf(id) === "series") await episodes(id).catch(() => undefined);
    const d = await core.detail(id);
    // every season's episodes, so moving between seasons needs no wait
    const seasons = await Promise.all(d.seasons.map((_, i) => (i + 1 === d.season ? Promise.resolve(d) : core.detail(id, i + 1))));
    return {
      id: d.id, kind: d.kind, title: d.title, kicker: d.kicker, meta: d.meta, tags: d.tagline,
      color: d.colour, poster: pic(d.id, d.kind, d.title, d.poster), listed: d.listed,
      playLabel: d.play.label, playId: d.play.key,
      from: d.fromCategories, listedAs: d.fromListed,
      seasons: seasons.map((s, i) => ({ num: i + 1, episodes: episodeRows(s) })),
      moreTitle: d.moreTitle, more: d.more.map(poster),
    };
  }

  async function play(id: string, version?: string): Promise<PlayInfo> {
    await ready();
    if (isChannel(id)) {
      const c = await core.channel(id);
      const labels = c.versions.map((v) => v.label);
      const i = Math.max(0, version ? labels.indexOf(version) : 0);
      const v = labels[i] || "";
      // it heads Home's "Continue watching live TV", with this version
      await core.watchedChannel(id, i, nowSecs()).catch(() => undefined);
      return {
        id, kind: "live", title: c.name, kicker: [String(c.num), lastCategory, v].filter(Boolean).join(" · "), videoTitle: c.name, color: c.colour,
        url: await core.liveUrl(id, i), start: 0, length: 0, versions: labels, version: v,
        channel: channel(c, lastCategory), catName: lastCategory,
      };
    }
    // a series alone plays the episode its page offers
    if (kindOf(id) === "series" && id.indexOf(":") < 0) id = (await detail(id)).playId;
    if (id.indexOf(":") > 0) {
      const [sid, se, ep] = id.split(":");
      await episodes(sid);
      const d = await core.detail(sid, Number(se));
      const row = d.episodes.filter((e) => e.key === id)[0];
      return {
        id, kind: "episode", title: row ? row.title : `Episode ${ep}`,
        kicker: `${d.title} · Season ${se} · Episode ${ep}`, videoTitle: d.title, color: d.colour,
        url: await core.episodeUrl(id), start: await core.startPosition(id), length: 0,
        versions: [], version: "", seriesId: sid, season: Number(se), episode: Number(ep),
      };
    }
    const d = await core.detail(id);
    const labels = d.copies.map((c) => c.label);
    const i = Math.max(0, version ? labels.indexOf(version) : 0);
    return {
      id, kind: "movie", title: d.title, kicker: d.meta, videoTitle: d.title, color: d.colour,
      url: await core.movieUrl(id, i), start: await core.startPosition(id), length: 0,
      versions: labels, version: labels[i] || "",
    };
  }

  return {
    // ----- providers and sign in
    providers: () => account.rows(),
    chooseProvider: async (id) => {
      const to = await account.choose(id);
      if (to === "home") return;
      // the screens go Home after this; elsewhere the app goes itself and this never ends
      if (to === "sync") app.go("sync", {});
      else {
        const rows = await account.rows();
        // a provider with no password on this TV: Sign in, with what is known filled in
        app.go("signin", { edit: rows.filter((r) => r.id === id)[0], back: true, again: true });
      }
      return new Promise<void>(() => undefined);
    },
    removeProvider: (id) => account.remove(id).then(() => posters.forget(id)),
    saveProvider: (f) => account.save(f),
    sync: (step) => account.sync(step),
    refresh: () => account.refresh(),
    accountLine: async () => account.accountLine(),
    signOut: () => account.signOut(),
    onProvidersChanged: (fn) => account.onChanged(fn),
    expiredText: async () => account.expiredText(),

    // ----- browsing
    home: async (): Promise<Home> => {
      await ready();
      if (!account.summary) return { banner: [], rows: [] };
      const h = await core.home(today());
      return {
        banner: h.banner.map((b) => ({ id: b.id, title: b.title, kicker: b.kicker, meta: b.meta, color: b.colour, poster: pic(b.id, "movie", b.title, b.poster), listed: b.listed })),
        rows: h.rows.map((r): HomeRow =>
          r.kind === "continue" ? { title: r.title, wide: true, items: r.tiles.map(wide) }
          : r.kind === "live" ? { title: r.title, wide: true, items: r.tiles.map(recent) }
          : { title: r.title, wide: false, items: r.tiles.map(poster) }),
      };
    },
    liveCategories: async (c): Promise<Category[]> => {
      await ready();
      const cats = await core.liveCategories(filtersOf(c));
      return cats.map((k) => ({ id: k.name, name: k.name, count: k.count }));
    },
    liveFilters: async () => {
      await ready();
      return facetFilters("live");
    },
    channels: async (cat, c): Promise<Channel[]> => {
      await ready();
      const name = categoryName(cat);
      lastCategory = name;
      const out: Channel[] = [];
      for (let from = 0; ; from += CHANNEL_PAGE) {
        const pg = await core.channels(name, filtersOf(c), from, CHANNEL_PAGE);
        pg.items.forEach((r) => out.push(channel(r, name)));
        if (!pg.items.length || from + pg.items.length >= pg.total) break;
      }
      return out;
    },
    toggleFavourite: async (id) => core.setFavourite(id, !(await core.isFavourite(id)), nowSecs()),
    filters: async (kind) => {
      await ready();
      return facetFilters(kind === "movie" ? "movies" : "series");
    },
    filterValues: async (list, key, c) => {
      await ready();
      const got = await core.filterValues(list === "movie" ? "movies" : list, key as Facet, filtersOf(c));
      return got.map((v: FacetValue) => ({ id: v.value, name: v.label, count: v.count }));
    },
    page: async (kind, c, offset, limit): Promise<Page> => {
      await ready();
      const pg = await core.titles(kind === "movie" ? "movies" : "series", filtersOf(c), offset, limit);
      return { total: pg.total, offset: pg.from, items: pg.items.map(poster) };
    },
    myList: async () => {
      await ready();
      return (await core.myList()).map(poster);
    },
    detail,
    search: async (q): Promise<SearchGroup[]> => {
      await ready();
      const r = await core.search(q);
      // a newer search overtook this one: the screen drops this answer anyway
      if (!r) return [];
      const groups: SearchGroup[] = [];
      if (r.channels.length) groups.push({ title: "Channels", items: r.channels.map((c) => ({ id: c.id, kind: "live" as const, title: c.name, sub: String(c.num), side: c.versionsLine, color: c.colour, poster: c.logo || undefined })) });
      if (r.movies.length) groups.push({ title: "Movies", items: r.movies.map((t) => ({ id: t.id, kind: "movie" as const, title: t.title, sub: t.caption, side: "", color: t.colour, poster: pic(t.id, t.kind, t.title, t.poster) })) });
      if (r.series.length) groups.push({ title: "Series", items: r.series.map((t) => ({ id: t.id, kind: "series" as const, title: t.title, sub: t.caption, side: "", color: t.colour, poster: pic(t.id, t.kind, t.title, t.poster) })) });
      return groups;
    },
    suggestions: async () => {
      await ready();
      return core.suggestions(year());
    },

    // ----- my list and continue watching
    toggleList: async (id) => core.setInMyList(id, !(await core.isInMyList(id)), nowSecs()),
    removeContinue: (key) => core.removeFromContinue(key),
    removeRecentChannel: (id) => core.removeRecentChannel(id),

    // ----- playing
    play,
    savePosition: async (id, pos, len) => {
      if (isChannel(id)) return;
      await core.savePosition(id, pos, len, nowSecs());
    },
    nextEpisode: async (id) => {
      if (id.indexOf(":") < 0) return null;
      await episodes(titleOf(id)).catch(() => undefined);
      return core.nextEpisode(id);
    },
    skipOffer: async (id, pos): Promise<SkipOffer | null> => {
      if (isChannel(id)) return null;
      const len = x.playingLength();
      if (!len) return null;
      const o = await core.skipOffer(id, pos, len);
      if (!o) return null;
      if (o.label === "Skip intro") return { label: o.label, to: o.to, next: false };
      return { label: o.label, to: 0, next: !!o.next };
    },
    setMark: async (id, which, pos) => {
      const t = titleOf(id);
      const series = id.indexOf(":") > 0;
      if (which === "intro") {
        introStart[t] = pos;
        return `Intro starts at ${clock(pos)} · press again where it ends`;
      }
      if (which === "introEnd") {
        const from = introStart[t] || 0;
        delete introStart[t];
        await core.setIntro(t, from, pos);
        return `Intro marked ${clock(from)} – ${clock(pos)}` + (series ? " for every episode" : "");
      }
      const fromEnd = Math.max(0, x.playingLength() - pos);
      await core.setOutro(t, fromEnd);
      return `Credits marked: the last ${clock(fromEnd)}` + (series ? " of every episode" : "");
    },
    hasMarks: async (id) => {
      const m = await core.marks(titleOf(id));
      return !!m.intro || m.outro !== null;
    },
    clearMarksOf: (id) => core.clearMarks(titleOf(id)),

    // ----- settings
    settings: async (): Promise<SettingsData> => {
      const all = await core.settings();
      const value = (k: string) => {
        const s = all.filter((x) => x.key === k)[0];
        return s ? s.value : "";
      };
      const sum = account.summary;
      const synced = sum && sum.lastSynced ? await core.syncedLabel(sum.lastSynced, nowSecs(), tzOffset()) : "Never";
      return {
        account: account.accountLine(), synced, autoskip: value("autoskip"), audio: value("audio"), subs: value("subs"), version: x.version, textSize: value("textsize") || "Medium", matches: value("matches") || "On",
        usbFiles: x.usbFiles !== false,
        syncEmail: x.cloud.email, syncLine: x.cloud.email ? await x.cloud.line() : "",
      };
    },
    cycleSetting: async (key) => {
      const was = key === "matches" ? await x.matches.on() : true;
      await core.cycleSetting(key);
      // turned on: the schedule at once
      if (!was) void x.matches.run(true);
      if (key === "matches") app.changed();
    },
    clearHistory: () => core.clearHistory(),
    clearMarks: () => core.clearAllMarks(),
    exportSettings: () => backup.exportFile(),
    previewImport: () => backup.preview(),
    importSettings: () => backup.apply(),
    onPoster: (fn) => posters.onFound(fn),
    badges: (ids) => core.badges(ids),
    detailsLines: () => details.lines(),
    onDetailsLines: (fn) => details.onLines(fn),
    matches: async (filter): Promise<MatchesData> => {
      const off: MatchesData = { on: false, state: "empty", message: "", stale: "", live: 0, filters: [], filter, groups: [] };
      if (!(await x.matches.on())) return off;
      const v = await core.matchesView(filter, nowSecs(), MATCH_DAYS);
      x.matches.shown(v.filter);
      return {
        on: true, state: v.state, message: v.message, stale: v.stale, live: v.live, filters: v.filters, filter: v.filter,
        groups: v.groups.map((g) => ({
          title: g.title,
          cards: g.cards.map((c) => ({
            id: c.id, home: c.home, away: c.away, homeLogo: c.home_logo || undefined, awayLogo: c.away_logo || undefined,
            homeIni: c.home_initials, awayIni: c.away_initials, competition: c.competition, time: c.time, live: c.live,
            note: c.note, chans: c.channels.map((ch) => ({ id: ch.id, name: ch.name })),
          })),
        })),
      };
    },
    matchesRetry: () => void x.matches.run(true),
    onMatches: (fn) => x.matches.onChange(fn),
    diagnostics: async () => x.diagnostics.sections(),
    accountSignIn: (email, password, create) => x.cloud.signIn(email, password, create),
    accountForgot: (email) => x.cloud.forgot(email),
    accountEmail: async () => x.cloud.email,
    syncNow: () => x.cloud.sync(),
    accountSignOut: () => x.cloud.signOut(),
    onAccount: (fn) => x.cloud.onChanged(fn),
  };
}
