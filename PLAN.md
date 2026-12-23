# IPTViewer — plan

**Order of work (decided 2026-12-13): PC first, then Samsung TV, then Android /
Google TV.** Everything agreed for the TVs and phone is in `docs/samsung-tv.md` and
`docs/android-google-tv.md`. What each app has is tracked in `docs/features.md`.

## Context

A new personal/family IPTV player with a modern streaming-service look, running on
PC, Android phones, Google TV and Samsung TVs (2020 and newer). It logs in to an Xtream Codes
provider and covers Live TV, Movies and Series. Two things matter most: easy
navigation (remote, keyboard, mouse, touch) and a very smart global search.
Installed directly on each device, no app stores. The app is a player only; it
ships with no content.

Project folder: `Claude Code\IPTViewer`. Name: **IPTViewer** (the V belongs to both
"IPTV" and "Viewer"); logo and icon are in `brand/`. The mockup is approved and is the
reference for every version; where the finished PC app differs from it (Home, no guide,
tile buttons, the player's buttons and panels), the PC app is the reference.

## Approach: three native apps, one product

Decided by you:
- **PC is fully Rust**, no web inside it.
- **Android phone and Google TV are native Android** (Kotlin + Compose), and
  **look like the PC app**: same principles, same branding, same features,
  same everything (decided 2026-12-12; this replaces the earlier stock
  Material 3 phone look for this project).
- Samsung TVs only let non-partners build web apps (native C/C++ is partner-only,
  NaCl ended with 2021 TVs, Tizen .NET rests on the retired Xamarin.Forms), so the
  Samsung version is a web app installed on the TV like any other app, made as fast
  as the TV allows: plain TypeScript screens (no framework), the shared Rust brain
  compiled to WebAssembly, and video in the TV's own player (decided 2026-12-13).
- **One brain, three sets of screens (decided 2026-12-13).** The non-screen part
  (provider client, name and tag rules, filters, search, resume, skip marks,
  favourites, settings file) is the Rust code in `core/`, used by all three:
  directly on PC, as WebAssembly on Samsung, built into the Android app on Android.
  Only the screens and the player are written per device.

| Device | Built with | Video player |
|---|---|---|
| PC (Windows) | Rust + Slint (native UI toolkit) | libmpv, drawn inside the window (plays every format providers send) |
| Android phone | Kotlin + Jetpack Compose, themed to the Cinema design; shared Rust core built in | Media3 / ExoPlayer |
| Google TV | Same Android project, TV screens in Compose for TV, themed to the Cinema design | Media3 / ExoPlayer |
| Samsung TV 2020+ (Tizen 5.5+) | Plain TypeScript web app (no framework) + shared Rust core as WebAssembly, packaged as .wgt, developer-mode install | Samsung AVPlay |
| LG TV 2020+ (webOS 5+), added 2026-12-23 | The Samsung TV app's screens, joined app and brain, with LG's own TV parts (`lg/`), packaged as .ipk, developer-mode install with the same installer as Samsung (it asks which TV first). `docs/lg-tv.md` | The page's video element, played by the TV's hardware |

Phone and Google TV are one Android project and one APK: shared data, search and
player code, with a phone UI and a TV UI on top (the TV launcher opens the TV UI).

Why Slint for the PC screens: it is made for polished, animated, custom-designed
interfaces (the other Rust option, egui, looks like a developer tool). Why native
players everywhere: IPTV streams are raw MPEG-TS, MKV, HEVC, AC3 audio, which
browsers refuse.

The cost of this choice, stated plainly: the screens exist three times (Slint,
TypeScript, Compose). The brain exists once (Rust), so a change to search, filters,
provider rules or watch state reaches every app. To keep the screens in step:
- the approved mockup is the reference for layout and behaviour on all three, and the
  PC app where it differs from the mockup (`docs/features.md`, "Not in the mockup"); a new
  feature or screen change goes into the mockup first, then into each app;
- `docs/features.md` lists every feature with its state on PC, Samsung and Android;
- one request covers every app: each change list names what changes on each;
- one shared file of search test cases (query → expected top results) and one shared
  set of recorded Xtream responses that every app is tested against.

```
IPTViewer/
  mockup/              phase 0 — approved HTML mockup (pieces in mockup/src, tests in mockup/tests)
  brand/               logo, app icon, colours, font
  docs/                platform notes and provider findings
  sample/              the user's real provider lists (private, never pushed)
  shared/              search test cases, recorded Xtream responses, brand tokens (accent, logo)
  core/                the shared Rust core: Xtream client, catalogue, search index, name and
                       tag rules, watch state (built as part of the pc workspace)
  pc/                  Rust workspace
    crates/player/     libmpv wrapper, renders video into the Slint window
    crates/ui/         Slint screens + keyboard/mouse/gamepad navigation
    crates/app/        sign in, providers, sync, settings, posters; the installer
  android/             Android Studio project (Kotlin, Compose)
    core/              the shared Rust core built for Android, plus a thin Kotlin layer
    player/            Media3 / ExoPlayer wrapper
    app/               phone UI + TV UI (Compose for TV), both in the Cinema design, one APK
  samsung/             TypeScript web app (ui/, platform/), Rust core as WebAssembly
                       (core-wasm/), AVPlay adapter, config.xml
  lg/                  the LG TV app: LG's TV parts (platform/), its start, appinfo.json and
                       its build; everything else is samsung/'s
  installer/           the TV installer for Windows, Samsung and LG: core/ (the work), pc/ (the
                       program: it asks which TV first)
```

## Android look (same as the PC app)

- One design on every device: the Cinema look from the approved mockup. Same
  dark ground (#0B0B0F), text (#F4F2EE), coral accent (#FF5A3C), Manrope font,
  tiles, tabs, buttons, focus style and wording.
- No wallpaper (dynamic) colours and no stock Material 3 look. Compose is
  still the toolkit; the app carries its own fixed theme and its own
  components built to match the PC ones (tile, tab row, filter row, list row,
  player overlay, bottom sheet).
- Phone: the same screens laid out for a narrow touch screen. The PC top bar
  becomes a bottom bar (Home, Live TV, Movies, Series) with search in the
  header; rows scroll sideways; filter values open as a second row under the
  filter names, as on the big screen.
- Google TV: the big-screen layout exactly as on PC, driven by the remote.
- Reference: `mockup/index.html` (big screen) and `phone.html` (phone).

## Screens (same on every device)

- **Home** — big featured banner (turns through the 5 newest movies), Continue Watching, Recently added
  Arabic movies, English movies, Arabic series and English series, My list, then
  suggestions: Because you watched X, an actor's row (a different actor each day), Ramadan
  {year} (in its season only), Top rated. No
  channels row (the provider sends no guide). Changed 2026-12-14 in the PC app only; the
  mockup's Home was left as it is by the user's choice and is out of date
  (`docs/features.md`).
- **Live TV** — category list, channel list, live preview. **No guide**: the
  provider sends none, so the TV Guide screen, now/next lines and Start over were
  removed on 2026-12-15 (PC app; the mockup still shows them).
- **Movies / Series** — poster grids with the eight filters; detail page with
  poster, the tags read from the provider's text, seasons/episodes with
  left-off pictures, and the resume point. No plot, cast or rating: the
  provider sends none (see "Open items").
- **Player** — clean overlay: timeline, audio/subtitle tracks, channel
  up/down, quick channel list without leaving the stream, next-episode.
- **Search** — reachable from everywhere (one key / one remote button).
- **Settings** — provider login (several providers allowed), profiles for
  family members, hide/reorder categories, parental PIN.

Navigation rule: every screen works fully with only arrows + OK + Back, and
the same layout responds to mouse and touch. Top bar on TV/PC (Search, Home,
Live TV, Movies, Series), bottom bar on phone.

## Filters, resume, thumbnails and player keys (decided 2026-12-12)

- **Filter row.** In Movies and Series, pressing a filter slides a second row
  open under the filter names with that filter's values (with counts). Left
  and Right move along either row; both rows scroll sideways. Pressing the
  open filter again, or Back, closes the row. Same on the phone. Live TV on
  the big screen keeps its side panel.
- **Player Back.** A visible Back button at the top left of the player, as
  well as Esc / Backspace / the remote's Back.
- **Resume.** One saved position per movie and per episode, saved on pause,
  on leaving and every few seconds. Coming back starts 5 seconds earlier and
  says "Resuming from 12:34". A title watched past 95% counts as finished:
  it leaves Continue watching and the series offers the next episode.
- **Thumbnails.** Posters come from the provider's lists. The "where I left
  off" picture is a frame the app saves from the video when playback stops
  (mpv screenshot on PC; a frame grab on Android). Episodes not started use
  the provider's per-episode image when its series-info request sends one
  (not yet checked on the real provider), otherwise the series poster.
  Samsung: frame saving from AVPlay is unproven, so plan on the provider
  image or the poster there. Each episode row and each Continue watching
  tile shows the picture with a progress bar along its bottom.
- **PC keyboard shortcuts in the player.** Space or K play/pause; Left/Right
  back/forward 10 seconds (live: previous/next channel); Up/Down volume;
  M mute; F full screen; S or A subtitles and audio; C channel list (live);
  N next episode; 0-9 jump to 0%-90%; Esc leaves full screen, or goes back
  when the window is not full screen; Backspace back (the window stays full screen);
  I skip intro; O skip outro / next episode; ? shows the list. The controls hide after 4 seconds of playing and the
  arrows then act as shortcuts; Enter (OK) or a mouse move shows the
  controls, and the arrows then move between them.

## Skip intro / skip outro (decided 2026-12-13: manual marks only)

No automatic detection and no chapter marks: the viewer marks a series once
and every episode uses it. Same on PC, Android / Google TV and Samsung.

- **Marking.** The series player has "Mark intro": press where the intro
  starts, press again where it ends. "Mark outro" is one press where the
  credits start. Marking again replaces the old mark; "Clear marks" removes
  them. Movies have "Mark outro" only.
- **Storage.** One set of marks per series: intro start and end counted from
  the beginning; outro counted back from the end, because episodes differ a
  little in length. Marks travel in the settings transfer file.
- **Skipping.** "Skip intro" shows while the intro plays, also when the
  controls are hidden; OK on the remote or I skips it. From the outro mark,
  "Next episode" shows (O or OK), or "Skip credits" on the last episode and
  on movies.
- **Limit.** An episode whose intro starts at another moment will be off by
  that much; the viewer re-marks or skips by hand.
- Reference: the player in `mockup/index.html` and `phone.html`.

## PC version: decisions and gaps closed (2026-12-13 audit)

- **Structure and working rules:** `docs/pc-architecture.md`.
- **Password:** kept in Windows' credential store, never in a file or log.
- **Posters:** cached on disk. **Catalogue:** re-synced once a day and on demand.
- **Window:** the 1920×1080 design scales to any window size, keeping its
  proportions.
- **Favourites:** a "Favourite" action on the channel row and in the live player.
- **Movies arrive as `m3u8` streams** (all 20,448 in the saved lists).
- **Screens added to the mockup and approved 2026-12-13** (big screen; phone
  versions come with the Android work):
  - **Sign in:** logo, provider address, username, password with Show/Hide,
    one error line; no top bar.
  - **First sync:** Channels, Movies, Series, "Reading names and tags", each
    with a count and a bar, then Home. Back does nothing here.
  - **Profile menu** from the circle at the top right: My list, Settings,
    Switch provider, Sign out.
  - **Refresh button** (2026-12-18, not in the mockup): a round button
    between the clock and the profile circle. It refreshes the catalogue in
    the background; its arrows turn meanwhile, then a tick or a warning sign
    shows for a moment. See `docs/features.md`.
  - **Settings:** Provider (account, last synced, refresh, sign out),
    Playback (skip intro automatically, preferred audio, subtitles by
    default), Library (clear watch history, clear skip marks, each asking for
    a second press; export and import settings), About; the keyboard
    shortcut list on the right. The mockup's "Mockup only" group is not part
    of the app.
  - **My list:** "Add to my list" toggles to "In my list"; a row on Home and
    its own screen.
  - **Favourite channels:** a star beside each channel in Live TV (Right from
    the channel) and a button in the live player.
  - **Errors:** "This stream isn't playing" with Try again, Try another
    version (channels with several) and Back; a "No internet" bar along the
    bottom while the saved catalogue stays browsable; a full "Your account
    has expired" screen.
- **Still unchecked with the real login (the user runs these):** how many
  streams the account allows at once, what the per-series request sends.
- **Build order:** three parts in parallel (player, core, screens), then they
  are joined into one app with the player controls, login, settings and the
  installer.

## Smart global search

The whole catalogue (often 50,000+ items) is synced to the device and indexed
locally, so results appear instantly while typing — no waiting on the provider.

- One box searches channels, movies, series and episodes (there is no guide, so
  no programmes).
- Cleans provider junk before matching (quality words, bitrate ladders,
  bracket codes), so "bein 1" finds `BEIN SPORT 1 H265 FHD 4M` and every
  other version of that channel as one result.
- Typo-tolerant and prefix matching; Arabic and Latin both normalised
  (alef/yaa/taa-marbuta forms, diacritics), and Arabic ↔ Latin name matching
  for channels where the provider gives both.
- Same channel in several qualities collapses to one result with a quality picker.
- Ranking: favourites and recently watched first, exact matches above fuzzy ones.
  Results grouped: Channels / Movies / Series.
- **Filters extracted from the provider's own text.** Category names
  ("RAMADAN 2026 EGYPT HD", "ARABIC SERIES 2026", "TURKY SERIES 2026"), raw
  titles ("... SD", "[SD] ...") and channel categories ("EGYPT CHANNELS") are
  read into Language, Country, Year, Genre, Quality, Collection, Actor and
  Audio. A filter is only offered where the text gives two or more values.
  Bracket codes like "(AC)" are dropped and the category is read instead.
  The same title in SD and HD is one entry. The exact rules are the ones in
  `mockup/src/shared.js` and `docs/provider-findings.md`.
- Search understands those words in English and Arabic: "arabic series 2026",
  "action movies 4k", "مسلسلات تركي" become filters, and the rest of the query
  is matched as a name. If the filter reading finds nothing, it falls back to
  a plain name search.
- The word lists are tuned against the real provider's category list (saved to
  `sample/` by the user; the login is never given to Claude).
- Recent searches kept.
- TV: fast on-screen keyboard beside live results; voice search on Google TV
  and Samsung remote microphone where available.

One search for every app: the Rust index in the shared core. PC: on a background
thread. Samsung: compiled to WebAssembly, in a Web Worker. Android: built into the
app, on a background thread. Checked by the shared test cases.

## What the real provider sends (measured 2026-12-12 on the lists in `sample/`)

- 1,642 channels, 20,448 movies, 8,237 series; 66 / 89 / 98 categories.
- No genre, plot, year or rating on any movie or series; no guide link on any
  channel; no catch-up; logos on 23 channels only. Posters on nearly every
  movie and series.
- So every tag comes from category names and titles, and there is no guide:
  the Guide was removed from the PC app on 2026-12-15 at the user's request.
- Naming rules the name cleaner must handle:
  - channel country is the category ("EGYPT CHANNELS"), not a prefix;
  - one channel in up to 10 versions ("BEIN SPORT 1 MINI 512K" ...
    "H265 POWER 8M"), and "MBC 1" = "MBC1 HD": one channel, version picker;
  - quality at the start, the end or in brackets ("HD ...", "... HD", "[SD] ...");
  - bracket codes ("[D]", "(AC)") are shorthand for the category a copy came
    from and mean different things in different categories: drop them and
    read the category;
  - genre, year, country, collection (Ramadan + year, Netflix, Top IMDb,
    Marvel & DC, classic, recently added), actor shelves ("TOM CRUISE MOVIES")
    and dubbed/subtitled are in category names; HENDY = Hindi, TURKY = Turkish;
  - a bare year at the end of a title is a tag only when it repeats the
    category year or follows an Arabic title ("Wonder Woman 1984" keeps it);
  - unclosed brackets ("Zootopia ( 2016"), dotted titles ("The.Whisper");
  - copies of one title in other qualities and categories merge into one
    entry carrying all their tags (key must work in any script).
- Filters: Language, Country, Year, Genre, Quality, Collection, Actor, Audio.
- Do not push `sample/` or the mockup's real data slice to a public repo.

## Design direction

PC, Google TV and Samsung TV: dark, cinematic, content-first — large artwork,
calm typography, generous spacing, quiet focus highlight that is obvious from
the sofa. Borrowing the *structure* of modern streaming services, with its own
identity — not a clone of any one of them. Android phone: the same design,
laid out for a narrow touch screen (see "Android look").
Mockup in plain CSS, realistic channel/movie data, no neon, no pill-chips
everywhere, no stylised fonts. Brand: IPTViewer, coral #FF5A3C, Manrope (see `brand/`).

## Phases (each one approved separately before it is built)

0. **Mockup (approved 2026-12-13)** — the apps must look exactly like it,
   at the same quality. Clickable HTML mockup of Home, Live TV, Guide, Movies, Series
   detail, Search and Player overlay: the big-screen look (1920×1080,
   arrow-key driven, for PC and both TVs) and the Android phone in the same
   look, both with the smart filters. Checked in the app's file preview. You approve or change the look.
1. **PC app in Rust** — first a small test: mpv video playing inside a Slint
   window with your real provider's streams (the one technical risk on PC).
   Then core (Xtream login, sync, search), then all screens, then a Windows installer.
2. **Samsung TV (2020 and newer)** — first a speed test on the user's TV (a real
   stream in AVPlay, search over the full lists in WebAssembly, a poster grid moved
   with the remote, with times measured), then the web app with the big-screen
   mockup's look and behaviour plus the changes made during the PC build, remote
   keys, Tizen packaging; installed through TV developer mode. (Needs TV and PC on
   the same network, and may need re-installing if Samsung's developer certificate
   expires.) Details: `docs/samsung-tv.md`.
3. **Android phone + Google TV** — Android Studio Compose project with the Cinema
   theme; the shared Rust core built in, ExoPlayer, phone UI, then the TV UI with
   launcher banner, remote handling and voice search. One APK.
4. **Polish** — profiles, parental PIN, catch-up where the provider offers it,
   settings transfer between your devices (export/import file, no account).

## Verification

- Phase 0: open the mockup in the file preview, click and arrow-key through
  every screen at TV and phone sizes, screenshot each.
- Phase 1: `cargo test` for the Xtream client (recorded responses), name
  cleaner and search ranking (shared test cases, Arabic and Latin). Run the PC
  app against your real provider (you type the login into the app yourself):
  sync, search, play a live channel, a movie, an episode; resume works. Test
  windows stay in the background, never in front.
- Phase 2: the shared tests pass in the web version; install on the Samsung TV
  through developer mode; full pass with only the remote.
- Phase 3: the same shared tests pass as Android unit tests (`gradlew test`);
  the APK builds; you install it on the real phone and Google TV and do a full
  pass (TV with only the remote). No emulator is started unless you ask for it.

## Open items you'll decide later

- Whether movie/series artwork and plots come only from the provider, or get
  enriched from a free movie database (one shared key set once in the build —
  no per-user setup).
