// The one doorway between the screens and the rest of the app. The screens only ever use
// the shapes below; nothing in samsung/ui/ talks to the TV, the network, storage or the
// WebAssembly brain directly.
//
// Today these are filled by the stand-ins in standin/. When Session A's
// samsung/contract/brain.d.ts and Session B's samsung/contract/platform.d.ts exist, `use()`
// is given adapters over those instead, and only this file and the adapters change.

import type { KeySource } from './focus/keys.ts';

export type TitleKind = 'movie' | 'series';
export type PlayKind = 'live' | 'movie' | 'episode';

/** `imdb` and `votes`: the IMDb badge ("8.8", "2.1M"), empty or missing without a rating */
export interface PosterItem { id: string; kind: TitleKind; title: string; caption: string; color: string; poster?: string; listed: boolean; imdb?: string; votes?: string; }
/** Continue watching: `key` names the saved position (a movie, or a series' episode) */
export interface WideItem {
  id: string; key: string; kind: TitleKind | 'live'; title: string; caption: string; progress: number; color: string; still?: string; listed: boolean;
  /** a "Continue watching live TV" channel (not in the mockup): no bar, a LIVE badge before
   *  the caption, `listed` is its favourite, `version` the quality to play it in */
  live?: boolean; version?: string;
  /** the IMDb badge, as on PosterItem */
  imdb?: string; votes?: string;
}
export interface BannerItem { id: string; title: string; kicker: string; meta: string; color: string; poster?: string; listed: boolean; }
export interface HomeRow { title: string; wide: boolean; items: (PosterItem | WideItem)[]; }
export interface Home { banner: BannerItem[]; rows: HomeRow[]; }

export interface FilterValue { id: string; name: string; count: number; }
export interface Filter { key: string; name: string; }
/** chosen value per filter key; a missing key means All */
export interface Choice { [key: string]: string; }
export interface Page { total: number; offset: number; items: PosterItem[]; }

export interface Category { id: string; name: string; count: number; }
export interface Channel { id: string; num: number; name: string; color: string; catName: string; versions: string[]; fav: boolean; logo?: string; }

export interface Episode { id: string; num: number; title: string; state: string; progress: number; color: string; still?: string; }
export interface Season { num: number; episodes: Episode[]; }
export interface Detail {
  id: string; kind: TitleKind; title: string; kicker: string; meta: string; tags: string;
  color: string; poster?: string; listed: boolean;
  /** "Play", "Resume from 39:29", "Resume S1 E7 from 39:29", "Play S1 E1" */
  playLabel: string; playId: string;
  from: string; listedAs: string;
  seasons: Season[];
  /** movies: "More Comedy" and up to 4 such titles */
  moreTitle: string; more: PosterItem[];
}

export interface SearchItem { id: string; kind: 'live' | 'movie' | 'series' | 'episode'; title: string; sub: string; side: string; color: string; poster?: string; }
export interface SearchGroup { title: string; items: SearchItem[]; }

export interface Provider { id: string; name: string; status: string; state: 'ok' | 'bad' | 'checking'; synced: string; address: string; username: string; }
/** the Sign in form; an empty password on Edit keeps the saved one */
export interface ProviderForm { id?: string; name: string; address: string; username: string; password: string; }
/** A sync screen row. `waiting`: its lists are not answering yet; `bytes`: downloading, this
 *  much in so far. Neither: its count (`done` of `total`), as before. */
export interface SyncStep { label: string; done: number; total: number; bytes?: number; waiting?: boolean; }
export type SyncEnd = 'ok' | 'expired' | 'failed';

export interface SettingsData {
  account: string; synced: string; autoskip: string; audio: string; subs: string; version: string; /** Small, Medium or Large */ textSize: string; /** On or Off */ matches: string;
  /** false: this TV gives apps no USB stick (LG), so Export and Import settings are left out */
  usbFiles?: boolean;
  /** the IPTViewer account's email (null: signed out of sync) and its line ("Last synced today at 20:58") */
  syncEmail: string | null; syncLine: string;
}

/** Live TV › Matches (not in the mockup; docs/matches.md). Times are Egypt time. */
export interface MatchChan { id: string; name: string; }
export interface MatchCard {
  id: string; home: string; away: string;
  /** logo addresses; none: the initials show */
  homeLogo?: string; awayLogo?: string; homeIni: string; awayIni: string;
  competition: string; time: string; live: boolean;
  /** "since 20:58", "Not in your channels" or "" */
  note: string; chans: MatchChan[];
}
export interface MatchGroup { title: string; cards: MatchCard[]; }
export interface MatchesData {
  /** false: Settings › Matches is off (no Matches entry) */
  on: boolean;
  /** "ok", "loading", "failed" or "empty" */
  state: string; message: string;
  /** "Schedule from 16:10" when an older schedule shows after a failed download */
  stale: string;
  live: number; filters: string[]; filter: string; groups: MatchGroup[];
}

/** One part of the diagnostics screen: a heading and its rows (name, value). */
export interface DiagSection { title: string; rows: [string, string][]; }

export interface PlayInfo {
  id: string; kind: PlayKind; title: string; kicker: string; videoTitle: string; color: string;
  url: string; start: number; length: number;
  /** channel versions or movie copies ("FHD", "HD") */
  versions: string[]; version: string;
  seriesId?: string; season?: number; episode?: number;
  channel?: Channel; catName?: string;
}
export interface SkipOffer { label: string; to: number; next: boolean; }

export interface Brain {
  // providers and sign in
  providers(): Promise<Provider[]>;
  chooseProvider(id: string): Promise<void>;
  removeProvider(id: string): Promise<void>;
  saveProvider(f: ProviderForm): Promise<{ ok: boolean; error?: string }>;
  sync(step: (steps: SyncStep[]) => void): Promise<SyncEnd>;
  /** Refresh the catalogue in the background (the refresh button, Settings › Refresh catalogue
   *  now). How it goes is shown on the refresh button: `app.refreshState`. */
  refresh(): void;
  accountLine(): Promise<string>;
  /** Sign out of the open provider: its login is forgotten, its lists and history stay. */
  signOut(): Promise<void>;
  /** Called when a provider's status line changes (an account check answered). */
  onProvidersChanged(fn: () => void): void;
  /** The Account expired screen's sentence, with the provider's date when it gave one. */
  expiredText(): Promise<string>;
  // browsing
  home(): Promise<Home>;
  liveCategories(c: Choice): Promise<Category[]>;
  liveFilters(): Promise<Filter[]>;
  channels(cat: string, c: Choice): Promise<Channel[]>;
  toggleFavourite(channelId: string): Promise<boolean>;
  filters(kind: TitleKind): Promise<Filter[]>;
  /** One filter's values, counted among what the other chosen filters leave. */
  filterValues(list: TitleKind | 'live', key: string, c: Choice): Promise<FilterValue[]>;
  page(kind: TitleKind, c: Choice, offset: number, limit: number): Promise<Page>;
  myList(): Promise<PosterItem[]>;
  detail(id: string): Promise<Detail>;
  search(q: string): Promise<SearchGroup[]>;
  suggestions(): Promise<string[]>;
  // my list and continue watching
  toggleList(id: string): Promise<boolean>;
  removeContinue(key: string): Promise<void>;
  /** "Continue watching live TV" › Remove (not in the mockup). */
  removeRecentChannel(id: string): Promise<void>;
  // playing
  play(id: string, version?: string): Promise<PlayInfo>;
  savePosition(id: string, pos: number, len: number): Promise<void>;
  nextEpisode(id: string): Promise<string | null>;
  skipOffer(id: string, pos: number): Promise<SkipOffer | null>;
  setMark(id: string, which: 'intro' | 'introEnd' | 'outro', pos: number): Promise<string>;
  hasMarks(id: string): Promise<boolean>;
  clearMarksOf(id: string): Promise<void>;
  // settings
  settings(): Promise<SettingsData>;
  cycleSetting(key: 'autoskip' | 'audio' | 'subs' | 'textsize' | 'matches'): Promise<void>;
  clearHistory(): Promise<void>;
  clearMarks(): Promise<void>;
  /** Settings › Export: writes the settings file to the USB stick; the words to show. */
  exportSettings(): Promise<string>;
  /** Settings › Import, first press: what the file would add (lines), or the words to show. */
  previewImport(): Promise<{ lines: string[]; message?: string }>;
  /** Settings › Import, second press: adds the file; the words to show. */
  importSettings(): Promise<string>;
  /** Called when a poster was found for a title the provider sent none for. */
  onPoster(fn: (id: string, url: string) => void): void;
  /** The IMDb badge of each title, ["8.8", "2.1M"]; ["", ""] when it has none. */
  badges(ids: string[]): Promise<[string, string][]>;
  /** Settings › About: how many titles have details and a rating (null: not looked up here). */
  detailsLines(): Promise<[string, string] | null>;
  /** Called when `detailsLines` changed. */
  onDetailsLines(fn: () => void): void;
  /** Live TV › Matches with a competition filter ("All"). */
  matches(filter: string): Promise<MatchesData>;
  /** Try again (the schedule could not be downloaded). */
  matchesRetry(): void;
  /** Called when the schedule or the logos changed. */
  onMatches(fn: () => void): void;
  /** Settings › Diagnostics. */
  diagnostics(): Promise<DiagSection[]>;
  // the IPTViewer account (not in the mockup, 2026-12-19)
  /** Sign in, or create the account: the words to show when it did not work. */
  accountSignIn(email: string, password: string, create: boolean): Promise<{ ok: boolean; error?: string }>;
  /** Forgot password?: the reset email; the words to show. */
  accountForgot(email: string): Promise<{ ok: boolean; message: string }>;
  /** The signed-in email, or null. */
  accountEmail(): Promise<string | null>;
  syncNow(): void;
  accountSignOut(): Promise<void>;
  /** Called when the account's state changes (signed in or out, a sync started or ended). */
  onAccount(fn: () => void): void;
}

/** One audio or subtitle track: its id, and the name to show as it is (the contract's `label`). */
export interface TrackItem { id: number; label: string; }
/** The stream's tracks; `subsOn` is null when subtitles are off. */
export interface Tracks { audio: TrackItem[]; subs: TrackItem[]; audioOn: number; subsOn: number | null; }
export type PlayerEvent = 'time' | 'ended' | 'error' | 'buffering';

export interface Player {
  /** true for the PC stand-in, which has no real picture: the screen then draws one */
  standIn: boolean;
  open(url: string, start: number, length: number): void;
  play(): void;
  pause(): void;
  paused(): boolean;
  seek(sec: number): void;
  stop(): void;
  position(): number;
  length(): number;
  tracks(): Tracks;
  setAudio(id: number): void;
  /** null turns subtitles off */
  setSubs(id: number | null): void;
  on(ev: PlayerEvent, fn: () => void): void;
  /** why the last stream failed, in the player's words ("" when it gave none); never a login */
  why(): string;
  /** a subtitle line to draw for `ms`; an empty text clears it (the contract's "subtitle" event) */
  onSubtitle(fn: (text: string, ms: number) => void): void;
}

export interface Platform {
  keys: KeySource;
  /** called with false when the connection is lost, true when it comes back; returns a way to stop */
  onOnlineChange(fn: (online: boolean) => void): () => void;
  online(): boolean;
  /** the app went to the background (true) or came back (false) */
  onBackground(fn: (hidden: boolean) => void): void;
  /** the screen saver: off while something plays */
  screenSaver(on: boolean): void;
  exit(): void;
}

export interface Services { brain: Brain; player: Player; platform: Platform; }

let s: Services | null = null;
export function use(x: Services) { s = x; }
export function brain(): Brain { return s!.brain; }
export function player(): Player { return s!.player; }
export function platform(): Platform { return s!.platform; }
