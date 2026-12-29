// IPTViewer Samsung TV: what the brain offers (Session A).
//
// The brain is the shared Rust core (`core/`) built to WebAssembly and run in a Web Worker.
// The screens and the app reach it only through `Brain` below. Every call is a message to
// the worker and an answer back, so every call returns a Promise and nothing freezes the
// screen. The brain never touches the network or storage: the platform fetches what the
// brain names and hands the text back; the brain announces what to save (see `onSave`).
//
// The shapes follow what the PC app's controller feeds its screens
// (`pc/crates/ui/src/controller.rs`, `pc/crates/ui/ui/models.slint`), so the TV shows the
// same words, the same order and the same rules.
//
// SAFETY: the login lives in the worker after `setLogin`. No answer, error text or saved
// byte from the brain contains the password, with one exception: stream addresses
// (`Streams`) and the provider request addresses (`ProviderRequests`) must contain it
// (that is the Xtream format). Never log, show or save those addresses.

// ---------------------------------------------------------------------------------------
// Names used everywhere
// ---------------------------------------------------------------------------------------

/**
 * A title or channel, as the PC names them: "m12" (movie), "s3" (series), "st40"
 * (channel): the kind and the place in its list. Valid until the next catalogue build or
 * load; watch state, My list, favourites and marks are kept under the core's stable keys,
 * so they survive every sync.
 */
export type Id = string;

/**
 * A watch position: "m12" for a movie, "s3:2:5" for season 2 episode 5 of series s3.
 * Seasons and episodes count from 1 in the provider's sorted order (the second season the
 * provider lists is season 2), exactly as on the PC.
 */
export type PosKey = string;

/** The eight filters, in this order everywhere. */
export type Facet = "Language" | "Country" | "Year" | "Genre" | "Quality" | "Collection" | "Actor" | "Audio";

/**
 * The filter value "Other": titles with no value for that filter. Kept apart from a
 * provider value really called "Other". Screens show it as "Other" (`FacetValue.label`).
 */
export type Other = "\u0001Other";

/** The filters chosen on one list: at most one value per facet. */
export type Filters = Partial<Record<Facet, string>>;

/** Which list a filter belongs to. */
export type ListName = "live" | "movies" | "series";

/** A colour as "#8A4B2A": the tile's colour while it has no picture. */
export type Colour = string;

/** Unix seconds. */
export type Seconds = number;

/**
 * The difference between the TV's local time and UTC, in seconds (e.g. 7200 for UTC+2).
 * The platform knows it; the brain uses it to write dates and clocks.
 */
export type TzOffset = number;

/** A page of a long list. Lists cross to the screens in pages, never whole. */
export interface Page<T> {
  /** where this page starts in the full list */
  from: number;
  items: T[];
  /** the length of the full list */
  total: number;
}

/**
 * Why a call failed. The message never contains the password and can be shown as it is.
 * - "parse": a provider answer could not be read (wrong address, not an Xtream provider)
 * - "invalid": a request that makes no sense (unknown id, an intro ending before it starts)
 * - "file": a settings file that is not one, or is from a newer IPTViewer
 * - "no-catalogue": a browsing call before a catalogue was built or loaded
 * - "no-login": a call that needs `setLogin` first
 */
export interface BrainError {
  kind: "parse" | "invalid" | "file" | "no-catalogue" | "no-login";
  message: string;
}

// ---------------------------------------------------------------------------------------
// Provider
// ---------------------------------------------------------------------------------------

/** The login, as typed on the Sign in screen. Kept only in the worker's memory. */
export interface Login {
  /** "http://line.example.com:8080" */
  server: string;
  username: string;
  password: string;
}

/** The six lists, as the Xtream "action" names them. */
export type ListAction =
  | "get_live_categories"
  | "get_live_streams"
  | "get_vod_categories"
  | "get_vod_streams"
  | "get_series_categories"
  | "get_series";

/** Addresses for the platform to fetch. They contain the login: never log them. */
export interface ProviderRequests {
  /** the account check (player_api.php with no action) */
  account: string;
  /** the six lists, in the order the sync screen counts them */
  lists: { action: ListAction; url: string }[];
}

/** What the account answer says. */
export interface AccountCheck {
  /**
   * - "active": the login works
   * - "expired": the account has ended (or is banned or disabled)
   * - "refused": the provider refused the login
   */
  state: "active" | "expired" | "refused";
  /** when the account ends (null: no end date) */
  expires: Seconds | null;
  /** Settings › Provider › Account: "Active until 14 June 2027", "Active, with no end date" */
  accountLine: string;
  /** the Account expired screen's sentence, with the provider's date */
  expiredSentence: string;
  /** the Sign in screen's text when `state` is "refused" ("" otherwise) */
  refusedText: string;
}

/** What the Providers screen shows under a provider's name. */
export type ProviderState =
  | { kind: "checking" }
  | { kind: "signed-out" }
  | { kind: "unreachable" }
  | { kind: "checked"; check: AccountCheck };

export interface ProviderLine {
  /** "Active until 1 January 2030", "Active, with no end date", "Expired",
   *  "Can't be reached", "Checking…", "Signed out" */
  status: string;
  /** 0 neutral (checking), 1 fine, 2 a problem: the same as the PC's tones */
  tone: 0 | 1 | 2;
}

// ---------------------------------------------------------------------------------------
// Catalogue
// ---------------------------------------------------------------------------------------

export interface CatalogueSummary {
  channels: number;
  movies: number;
  series: number;
  /** when the lists were fetched (null: never) */
  lastSynced: Seconds | null;
  /** only from `buildCatalogue`: false when the lists hold just what the catalogue before held */
  changed?: boolean;
}

// ---------------------------------------------------------------------------------------
// Tiles and rows (what the screens draw)
// ---------------------------------------------------------------------------------------

/** A movie or series poster tile (the PC's PosterVM). */
export interface Tile {
  id: Id;
  kind: "movie" | "series";
  title: string;
  /** under the name: "2026 · Action" */
  caption: string;
  colour: Colour;
  /**
   * The provider's poster address, "" when it sends none (then ask `posterLookup`). Poster
   * addresses never contain the login.
   */
  poster: string;
  /** in My list: the heart is filled */
  listed: boolean;
  /** the IMDb badge: "8.8" and its votes "2.1M", "" when the title has no rating */
  imdb: string;
  votes: string;
}

/** A Continue watching tile (the PC's WideVM). */
export interface ContinueTile {
  /** the movie, or the episode's series (for My list) */
  id: Id;
  /** the saved position to play from */
  key: PosKey;
  title: string;
  /** "S1 E4 · 26:34 left" or "1:02:03 left" */
  sub: string;
  colour: Colour;
  /** the poster address, "" when none (the TV has no left-off picture: AVPlay cannot save frames) */
  poster: string;
  /** 0–100 */
  pct: number;
  listed: boolean;
  /** the IMDb badge, as on Tile */
  imdb: string;
  votes: string;
}

/** One banner movie on Home (the PC's HeroVM). */
export interface BannerMovie {
  id: Id;
  /** "Movie · Recently added" */
  kicker: string;
  title: string;
  /** "2026 · FHD · Arabic · Egypt · Comedy": meta line and tag line joined */
  meta: string;
  colour: Colour;
  poster: string;
  /** "In my list" or "Add to my list" */
  listLabel: string;
  listed: boolean;
}

export type HomeRow =
  | { kind: "continue"; title: "Continue watching"; tiles: ContinueTile[] }
  | { kind: "live"; title: "Continue watching live TV"; tiles: RecentChannel[] }
  | { kind: "posters"; title: string; tiles: Tile[] };

/**
 * A "Continue watching live TV" tile (not in the mockup): the channel (as a ChannelRow), its
 * category, the caption after its LIVE badge ("7 · Nile Sports") and the version last played.
 */
export interface RecentChannel extends ChannelRow {
  shelf: string;
  sub: string;
  /** index into `versions`: the one last picked (0 when it is gone) */
  version: number;
}

/**
 * Home, already decided and ordered by the PC's rules. The banner turns through `banner`
 * (at most 5) every 8 seconds; with one or none it stays still. The rows, in order:
 * Continue watching; Recently added Arabic movies, English movies, Arabic series, English
 * series; My list; Because you watched X; an actor's row; Ramadan {year}; Top rated. Empty
 * rows are left out. Each catalogue row holds at most 60 titles. The rows leave out the
 * banner's first movie only.
 */
export interface Home {
  banner: BannerMovie[];
  rows: HomeRow[];
}

// ---------------------------------------------------------------------------------------
// Live TV
// ---------------------------------------------------------------------------------------

/** One entry of the Live TV category list. "Favourites" and "All" come first. */
export interface LiveCategory {
  name: string;
  /** channels in it */
  count: number;
}

/** One playable version of a channel. */
export interface ChannelVersion {
  /** "FHD", "H265 FHD", "LOW 2M", "Standard" … */
  label: string;
  /** "4K", "FHD", "HD", "SD", "CAM" or "" */
  quality: string;
}

/** One row of the channel list, also the preview and the player's channel list. */
export interface ChannelRow {
  id: Id;
  /** the channel number shown in its fixed column */
  num: number;
  name: string;
  /** the dot's colour */
  colour: Colour;
  /** the provider's logo address, "" when none */
  logo: string;
  /** favourite: the star is on */
  fav: boolean;
  /** best first; play with `Streams.live(id, index)` */
  versions: ChannelVersion[];
  /** the preview's line: "FHD · HD · SD", or "10 versions" when more than 3 */
  versionsLine: string;
}

// ---------------------------------------------------------------------------------------
// Filters
// ---------------------------------------------------------------------------------------

/** A filter worth offering on a list (two or more choices, "Other" counting as one). */
export interface FilterInfo {
  facet: Facet;
  /** the chosen value, null for All */
  value: string | Other | null;
  /** what the filter row shows beside the name: "All", "Arabic", "Other" */
  shown: string;
}

/** One value of a filter, with how many titles the other chosen filters leave for it. */
export interface FacetValue {
  value: string | Other;
  /** "Other" for the Other value, else the value */
  label: string;
  count: number;
}

// ---------------------------------------------------------------------------------------
// Detail page
// ---------------------------------------------------------------------------------------

export interface EpisodeRow {
  key: PosKey;
  /** 1, 2, 3 … */
  num: number;
  /** the provider's episode name without the series name and "S01E02", else "Episode n" */
  title: string;
  /** "Watched", "12:34 left", the episode's length "42:10", or "" */
  state: string;
  /** 0–100 */
  pct: number;
  /** the provider's picture for the episode, "" when none */
  picture: string;
}

/** One provider copy of a movie, for the player's Quality button. */
export interface CopyInfo {
  /** "FHD", "4K · H265" …, "Copy 2" when the name gives nothing */
  label: string;
}

export interface Detail {
  id: Id;
  kind: "movie" | "series";
  title: string;
  /** "Movie · Action · Comedy" / "Series · Drama" */
  kicker: string;
  /** "2026 · FHD / HD" */
  meta: string;
  /** "Arabic · Egypt · Comedy · Ramadan 2026 · …" */
  tagline: string;
  colour: Colour;
  poster: string;
  /** what the big button plays, and its words: "Play", "Resume from 12:34",
   *  "Play S1 E1", "Resume S2 E5 from 3:10" */
  play: { key: PosKey; label: string };
  listed: boolean;
  /** "In my list" or "Add to my list" */
  listLabel: string;
  /** "Provider category: …" */
  fromCategories: string;
  /** "Listed as: …" */
  fromListed: string;
  /** movies: the copies to choose from in the player */
  copies: CopyInfo[];
  /**
   * series: "Season 1", "Season 2" …; empty until `readEpisodes` has been given the
   * provider's answer for this series.
   */
  seasons: string[];
  /** series: the season shown, counted from 1 (0 for a movie) */
  season: number;
  /** series: the episodes of `season` */
  episodes: EpisodeRow[];
  /** movies: "More Comedy" and up to 4 such titles ("" and [] when none) */
  moreTitle: string;
  more: Tile[];
}

// ---------------------------------------------------------------------------------------
// Search
// ---------------------------------------------------------------------------------------

export interface SearchResults {
  query: string;
  /** the words the query was read as: "Arabic", "Comedy", "Movies"; empty for a plain name */
  tags: string[];
  channels: ChannelRow[];
  movies: Tile[];
  series: Tile[];
  /**
   * Episodes are not searched by the core yet (it has no episode list until a series is
   * opened), so this is always empty for now. Kept so the screens need no change later.
   */
  episodes: { key: PosKey; series: string; title: string }[];
}

// ---------------------------------------------------------------------------------------
// Watch state, skip marks
// ---------------------------------------------------------------------------------------

export interface Progress {
  /** seconds */
  pos: number;
  len: number;
  /** 0–100 */
  pct: number;
  /** watched to 95% or more */
  finished: boolean;
}

export interface HistoryEntry {
  /** the movie or series */
  id: Id;
  /** the last position watched in it */
  key: PosKey;
  at: Seconds;
  /** it, or one of its episodes, was finished */
  finished: boolean;
}

export interface SkipMarks {
  /** intro start and end, seconds from the beginning */
  intro: { start: number; end: number } | null;
  /** outro length, seconds back from the end */
  outro: number | null;
}

/** The skip button to show at a moment, or null for none. */
export type SkipOffer =
  | { label: "Skip intro"; to: number }
  /** "Next episode", or "Skip credits" on the last episode or a movie */
  | { label: "Next episode" | "Skip credits"; next: PosKey | null };

// ---------------------------------------------------------------------------------------
// Posters
// ---------------------------------------------------------------------------------------

/** One question to a poster service. The address holds only the title. */
export interface PosterStep {
  service: "tvmaze" | "wikipedia-ar" | "wikipedia-en";
  url: string;
}

/**
 * How to find a poster for a title the provider sends none for, in the PC's order:
 * series ask TVmaze first; then Wikipedia (Arabic titles ask Arabic Wikipedia, then
 * English; others English only). The platform asks the steps one by one, at least half a
 * second apart per service, and gives each answer to `posterFromAnswer`; the first picture
 * address found wins. Pictures are fetched only from `pictureHosts`. TVmaze's pictures are
 * CC BY-SA: Settings › About credits it.
 */
export interface PosterLookup {
  steps: PosterStep[];
  /** the only address starts pictures may come from */
  pictureHosts: string[];
}

// ---------------------------------------------------------------------------------------
// Missing details
// ---------------------------------------------------------------------------------------

/** What to read: the names of the packed files with details of every movie and series known to
 *  free sources (none when no title is looked up), then, after the questions, IMDb's ratings
 *  file (its address), given to the brain as "ratings". */
export interface DetailsPlan {
  files: string[];
  ratings: string | null;
}

/** A question to Wikidata or TVmaze, about titles the provider added after the packed files
 *  were made. */
export interface DetailsQuestion {
  url: string;
  /** given: sent as the form field `query` (POST), asking for application/sparql-results+json */
  query: string | null;
  /** seconds to leave the service alone before it */
  pause: number;
}

// ---------------------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------------------

export type SettingKey = "autoskip" | "audio" | "subs" | "textsize" | "matches";

export interface Setting {
  key: SettingKey;
  /** "Skip intro automatically", "Preferred audio", "Subtitles by default" */
  title: string;
  /** the current choice: "Off", "Arabic" … */
  value: string;
  /** every choice, in the order Enter moves through them */
  choices: string[];
}

/** One provider's saved watch state, as the platform keeps it. */
export interface ProviderLibrary {
  /** the provider's name, as on the Providers screen (the file matches providers by name) */
  name: string;
  /** what `onSave` gave for it; null when it has none yet */
  library: Uint8Array | null;
}

export interface ImportPreview {
  /** one line per provider and one for the settings: "Home: 12 in My list, 40 watch
   *  positions", "Home: nothing new" */
  lines: string[];
  /** false when the file would change nothing */
  changes: boolean;
}

export interface ImportResult {
  lines: string[];
  /** the shared settings to save */
  settings: Uint8Array;
  /** each provider's new library to save, by name (only those that changed) */
  libraries: { name: string; library: Uint8Array }[];
}

// ---------------------------------------------------------------------------------------
// Saving
// ---------------------------------------------------------------------------------------

/**
 * What to save after a change. "library" is the open provider's watch state, My list,
 * favourite channels and skip marks; "settings" is shared by every provider.
 */
export type SaveEvent =
  | { what: "library"; bytes: Uint8Array }
  | { what: "settings"; bytes: Uint8Array }
  | { what: "matches"; bytes: Uint8Array };

// ---------------------------------------------------------------------------------------
// Live TV › Matches (docs/matches.md)
// ---------------------------------------------------------------------------------------

/** What to download now (`matchesDue`); each asked with `userAgent` where the web engine lets it. */
export interface MatchesDue {
  channels: string | null;
  schedule: string | null;
  userAgent: string;
}

/** How reading a download went. */
export interface MatchesRead {
  ok: boolean;
  count?: number;
  message?: string;
}

/** A channel button on a match card: the provider's channel ("st4") and its name. */
export interface MatchChannel {
  id: Id;
  index: number;
  name: string;
}

/** One match card; times are Egypt time. */
export interface MatchCard {
  id: string;
  home: string;
  away: string;
  /** logo addresses, "" when none (the initials show) */
  home_logo: string;
  away_logo: string;
  home_initials: string;
  away_initials: string;
  competition: string;
  /** "20:58" */
  time: string;
  live: boolean;
  /** "since 20:58", "Not in your channels" or "" */
  note: string;
  channels: MatchChannel[];
  start: number;
  end: number;
}

export interface MatchGroup {
  /** "Live now", "Today", "Tomorrow · Sat 19 Dec" … */
  title: string;
  cards: MatchCard[];
}

/** What Live TV › Matches shows. */
export interface MatchesView {
  /** "ok", "loading", "failed" (nothing saved, the download failed) or "empty" */
  state: string;
  message: string;
  /** "Schedule from 16:10" when the saved list shows after a failed download */
  stale: string;
  /** matches live now on the provider's channels */
  live: number;
  /** "All", then each competition */
  filters: string[];
  filter: string;
  groups: MatchGroup[];
}

/** One logo lookup: ESPN's scoreboard of a league and day, or one team on TheSportsDB. */
export interface LogoStep {
  service: "espn" | "tsdb";
  key: string;
  url: string;
}

// ---------------------------------------------------------------------------------------
// The brain
// ---------------------------------------------------------------------------------------

export interface Brain {
  // ----- Provider -----

  /** Keep the login in the worker for the calls below. Call again on Switch provider. */
  setLogin(login: Login): Promise<void>;
  /** Forget the login (Sign out, Switch provider). */
  clearLogin(): Promise<void>;
  /** The account check and the six list addresses. Needs `setLogin`. */
  requests(): Promise<ProviderRequests>;
  /** Read the account answer. Rejects with "parse" when it is not an Xtream answer. */
  readAccount(text: string, tz: TzOffset): Promise<AccountCheck>;
  /** The Providers screen's line for a provider. */
  providerLine(state: ProviderState, tz: TzOffset): Promise<ProviderLine>;
  /** A default name for a new provider: the host of its address ("line.example.com"). */
  hostOf(server: string): Promise<string>;
  /** Hide the login (plain and URL-encoded) in any text, e.g. a network error. */
  mask(text: string): Promise<string>;

  // ----- Labels -----

  /** The top bar's clock: "Sat 12 Dec · 21:04". */
  clockLabel(now: Seconds, tz: TzOffset): Promise<string>;
  /** Settings › Last synced and the Providers screen: "Today 20:58", "Yesterday 20:58",
   *  "12 December 20:58", "12 December 2025 20:58". */
  syncedLabel(then: Seconds, now: Seconds, tz: TzOffset): Promise<string>;

  // ----- Catalogue -----

  /**
   * Read one list answer as it arrives and keep it for `buildCatalogue`. Resolves with how
   * many entries it holds (for the sync screen's counts). Rejects with "parse".
   */
  readList(action: ListAction, text: string): Promise<number>;
  /** Build the catalogue from the six lists read. The lists read are then let go. */
  buildCatalogue(now: Seconds): Promise<CatalogueSummary>;
  /** The catalogue as bytes to save (no login inside). */
  saveCatalogue(): Promise<Uint8Array>;
  /** Load a saved catalogue. Resolves null when the bytes are from an older or unknown format
   *  (then sync again). The bytes are handed to the brain without a copy: do not use them
   *  afterwards. */
  loadCatalogue(bytes: Uint8Array): Promise<CatalogueSummary | null>;
  /** The catalogue's counts and sync time (null before one is built or loaded). */
  summary(): Promise<CatalogueSummary | null>;

  /** Where these ids of the catalogue before the last `buildCatalogue` are now: the same title's
   *  or channel's id (position keys keep their episode), null when it is gone. */
  movedIds(ids: Id[]): Promise<(Id | null)[]>;

  // ----- Browsing -----

  /** Home on `day`: today, in days since 1970-01-01, local (the actor of the day, the Ramadan
   * season and Top rated use it). */
  home(day: number): Promise<Home>;
  /** The Live TV categories, counted with the Live TV filters chosen. */
  liveCategories(filters: Filters): Promise<LiveCategory[]>;
  /** A page of the channels in a category ("Favourites", "All" or a shelf). */
  channels(category: string, filters: Filters, from: number, count: number): Promise<Page<ChannelRow>>;
  /** One channel (the preview, the player). */
  channel(id: Id): Promise<ChannelRow>;
  /** The filters worth offering on a list, with what is chosen. */
  filters(list: ListName, chosen: Filters): Promise<FilterInfo[]>;
  /** One filter's values: counts among what the other chosen filters leave; "Other" last.
   *  Years newest first, qualities best first, the rest by count. */
  filterValues(list: ListName, facet: Facet, chosen: Filters): Promise<FacetValue[]>;
  /** A page of the Movies or Series grid (the full list, no cap). */
  titles(list: "movies" | "series", chosen: Filters, from: number, count: number): Promise<Page<Tile>>;
  /** A title's detail page; for a series, `season` picks the season shown (default: the one
   *  holding the episode to resume). */
  detail(id: Id, season?: number): Promise<Detail>;
  /** The address of a series' episode list (get_series_info). Contains the login. */
  episodesRequest(id: Id): Promise<string>;
  /** Read a series' episode list; `detail` then has its seasons and episodes. */
  readEpisodes(id: Id, text: string): Promise<void>;
  /** My list: movies and series together, newest first. */
  myList(): Promise<Tile[]>;

  // ----- Search -----

  /**
   * Results for a query. A newer `search` makes an older one still running resolve null,
   * so only the newest answer reaches the screen.
   */
  search(query: string): Promise<SearchResults | null>;
  /** The "Try a search" suggestions, with this year in them. */
  suggestions(year: number): Promise<string[]>;

  // ----- Watch state -----

  /** Save where the player is; `len` is the length the player reports. Saves nothing while
   *  the length is unknown (0). */
  savePosition(key: PosKey, pos: number, len: number, now: Seconds): Promise<void>;
  /** Where to start playing: 5 s before the saved place, or 0 when new or finished. */
  startPosition(key: PosKey): Promise<number>;
  /** The saved position, or null. */
  progress(key: PosKey): Promise<Progress | null>;
  /** The episode after this one, or null after the last. */
  nextEpisode(key: PosKey): Promise<PosKey | null>;
  /** Remove one title from Continue watching (forgets that position). */
  removeFromContinue(key: PosKey): Promise<void>;
  /** A live channel started playing in `version` (also after CH+/− or another quality): it
   *  heads Home's "Continue watching live TV", which keeps the newest 10. */
  watchedChannel(id: Id, version: number, now: Seconds): Promise<void>;
  /** Removes a channel from Home's "Continue watching live TV". */
  removeRecentChannel(id: Id): Promise<void>;
  /** Every title watched, most recent first, each once. */
  history(): Promise<HistoryEntry[]>;
  /** Settings › Clear watch history. */
  clearHistory(): Promise<void>;

  // ----- My list and favourite channels -----

  /** Add a movie or series to My list (on) or remove it. Resolves with the new state. */
  setInMyList(id: Id, on: boolean, now: Seconds): Promise<boolean>;
  isInMyList(id: Id): Promise<boolean>;
  /** Star a channel (on) or unstar it. Resolves with the new state. */
  setFavourite(id: Id, on: boolean, now: Seconds): Promise<boolean>;
  isFavourite(id: Id): Promise<boolean>;
  /** The favourite channels, in channel number order. */
  favouriteChannels(): Promise<ChannelRow[]>;

  // ----- Skip marks (per movie or series) -----

  marks(id: Id): Promise<SkipMarks>;
  /** The intro runs from `start` to `end` (seconds from the beginning). */
  setIntro(id: Id, start: number, end: number): Promise<void>;
  /** The outro starts `fromEnd` seconds before the end. */
  setOutro(id: Id, fromEnd: number): Promise<void>;
  clearMarks(id: Id): Promise<void>;
  /** Settings › Clear skip marks (every title). */
  clearAllMarks(): Promise<void>;
  /** Which skip button to show while playing `key` at `pos` of `len` seconds. */
  skipOffer(key: PosKey, pos: number, len: number): Promise<SkipOffer | null>;

  // ----- Posters -----

  /** How to look for a poster for a title the provider sends none for (null: don't). */
  posterLookup(id: Id): Promise<PosterLookup | null>;
  /** Read one service's answer: the picture address to fetch, or null to try the next step. */
  posterFromAnswer(id: Id, service: PosterStep["service"], text: string): Promise<string | null>;

  // ----- Missing years, countries, languages and genres, and IMDb ratings -----

  /** Give the brain what was looked up on this device (null: nothing yet), for all providers:
   *  once, before the first catalogue. Loading or building a catalogue fills it in. */
  loadDetails(text: string | null): Promise<void>;
  /** What was looked up so far, to save (for `loadDetails`). */
  detailsText(): Promise<string>;
  /** Whether something is to be looked up now: new titles, a new version's files, or the weekly
   *  ratings. `list`: the packed files.json. `slow`: a TV, which reads the packed files at most
   *  once a day for a few new titles and does not keep IMDb's file. */
  detailsDue(list: string, now: Seconds, slow: boolean): Promise<boolean>;
  /** What to read. Each file is given with `detailsOpen`, `readPiece` until its end, and
   *  `detailsClose`. Rejects with "parse". */
  detailsBegin(list: string, now: Seconds, slow: boolean): Promise<DetailsPlan>;
  /** After the files: the next question to send, null when there is none (any more). */
  detailsQuestion(): Promise<DetailsQuestion | null>;
  /** The answer to it; null: the service could not be reached (asked again an hour later). */
  detailsAnswer(answer: string | null): Promise<void>;
  detailsOpen(name: string): Promise<void>;
  /** The open file's next piece (small ones keep the brain free for other calls). */
  readPiece(piece: Uint8Array): Promise<void>;
  /** Rejects with "parse" when the file was damaged or cut short: nothing of it is used. */
  detailsClose(): Promise<void>;
  /** Every details file was read ("ratings" may be missing). True when something new is known:
   *  tiles have their IMDb badge from now on, the lists stay as they are until `detailsFill`. */
  detailsEnd(now: Seconds): Promise<boolean>;
  /** Forget what was being read. */
  detailsStop(): Promise<void>;
  /** Put what is new into the open catalogue: filters, details pages, Home's rows. Every id
   *  stays the same title. */
  detailsFill(): Promise<void>;
  /** Settings › About: the words after "Movie and series details" and after "IMDb ratings". */
  detailsLines(doing: "" | "reading" | "failed"): Promise<[string, string]>;
  /** The IMDb badge of each title, ["8.8", "2.1M"] (["", ""] when it has none). */
  badges(ids: Id[]): Promise<[string, string][]>;

  // ----- Live TV › Matches -----

  /** Give the brain the saved schedule (null: nothing yet). */
  loadMatches(text: string | null): Promise<void>;
  /** What to download now: beIN's channel list (weekly), the schedule (3-hourly, now when `force`). */
  matchesDue(now: number, days: number, force: boolean): Promise<MatchesDue>;
  /** A download's answer (`kind` "channels" or "schedule"); null: it failed. */
  matchesFromAnswer(kind: "channels" | "schedule", text: string | null, now: number): Promise<MatchesRead>;
  /** The cards for a competition filter ("All"), `days` ahead. */
  matchesView(filter: string, now: number, days: number): Promise<MatchesView>;
  /** The logo lookups still to make for a view's cards, at most `max`. */
  logoSteps(filter: string, now: number, days: number, max: number): Promise<LogoStep[]>;
  /** A lookup's answer (null: it failed). Returns the logos found. */
  logoFromAnswer(step: LogoStep, text: string | null, now: number): Promise<number>;

  // ----- Settings -----

  settings(): Promise<Setting[]>;
  /** Move a setting to its next choice; resolves with the new value. */
  cycleSetting(key: SettingKey): Promise<string>;
  /**
   * The settings file (IPTViewer-settings.json): the shared settings and, per provider by
   * name, My list, favourite channels, skip marks and watch positions. Never a login, an
   * address or a stream link. `others` are the providers not open now.
   */
  exportSettings(openName: string, others: ProviderLibrary[]): Promise<string>;
  /** What importing a file would add, without changing anything. Rejects with "file". */
  previewImport(text: string, openName: string, others: ProviderLibrary[]): Promise<ImportPreview>;
  /**
   * Merge a file: My list and favourites are added; a position only if newer; marks only
   * where none. The open provider's library and the settings change in the brain (and
   * `onSave` fires); the others come back to be saved.
   */
  mergeImport(text: string, openName: string, others: ProviderLibrary[]): Promise<ImportResult>;

  // ----- Streams (addresses contain the login: never log them) -----

  /** A channel version: `version` indexes `ChannelRow.versions` (0 = best). */
  liveUrl(id: Id, version: number): Promise<string>;
  /** A movie copy: `copy` indexes `Detail.copies` (0 = first). */
  movieUrl(id: Id, copy: number): Promise<string>;
  /** An episode; needs `readEpisodes` for its series first. */
  episodeUrl(key: PosKey): Promise<string>;

  // ----- Saving -----

  /** Give the brain what was saved for the open provider (null: nothing yet). */
  loadLibrary(bytes: Uint8Array | null): Promise<void>;
  /** Give the brain the saved shared settings (null: nothing yet). */
  loadSettings(bytes: Uint8Array | null): Promise<void>;
  /** Called after every change to watch state, My list, favourites, marks or settings, with
   *  the bytes to save. The app wires this to storage once; the screens can ignore it. */
  onSave(listener: (e: SaveEvent) => void): void;

  // ----- The IPTViewer account (2026-12-19, not in the mockup; docs/account-sync.md) -----
  // The brain builds each request and reads each answer; the app sends them (`Network.send`)
  // and keeps the saved account in its login storage. The password is never kept.

  /** Tests only: a made-up account service at `base` (null: the real one). */
  accountEndpoints(base: string | null): Promise<void>;
  /** Checked before sending: the words to show, or null. */
  accountCheck(email: string, password: string): Promise<string | null>;
  accountRequest(kind: AccountKind, email: string, password: string): Promise<HttpRequest>;
  /** `status` 0: no answer came. */
  accountAnswer(kind: AccountKind, status: number, body: string): Promise<AccountAnswer>;
  /** The saved account at start, or null (signed out of sync). */
  accountSet(account: SyncAccount | null): Promise<void>;
  /** Something to sync changed since the last sync started. */
  syncPending(): Promise<boolean>;
  /** Starts a sync of the providers (with their passwords, 2026-12-20), the settings and the
   *  open provider's lists (`open`: its name, or null). */
  syncStart(providers: SyncProvider[], open: string | null): Promise<SyncStep>;
  /** The answer to the last sync request (`open`: the provider open now). */
  syncAnswer(status: number, body: string, open: string | null): Promise<SyncStep>;
}

export type AccountKind = "signIn" | "create" | "reset";

export interface HttpRequest {
  method: string;
  url: string;
  headers: Record<string, string>;
  body: string;
}

/** The saved account: the long-lived pass, never the password. */
export interface SyncAccount {
  uid: string;
  email: string;
  refresh: string;
}

/** A provider as the account keeps it. `at`: Unix milliseconds of its last change.
 *  `password` (2026-12-20): absent or "" when the device has none. Never logged. */
export interface SyncProvider {
  name: string;
  server: string;
  username: string;
  password?: string;
  at: number;
  removed?: boolean;
}

/** Signed in (`account` to save), the reset email sent (`note`), or the words to show. */
export interface AccountAnswer {
  account?: SyncAccount;
  note?: string;
  error?: string;
}

/** The next request to send, or how the sync ended. */
export interface SyncStep {
  send?: HttpRequest;
  done?: SyncDone;
}

export interface SyncDone {
  ok: boolean;
  /** the saved pass no longer works: sign in again */
  signedOut?: boolean;
  message?: string;
  /** the merged providers */
  providers?: SyncProvider[] | null;
  /** the lists or settings here changed */
  changed?: boolean;
  /** a renewed account to save */
  account?: SyncAccount | null;
}
