# Samsung TV (2020 and newer, Tizen 5.5+) — agreed 2026-12-13, audited 2026-12-15

Built second, after the PC version and before Android. `PLAN.md` has the shared parts;
`docs/features.md` tracks which features each app has. Audited on 2026-12-15 against the
final PC version (commit `2472699` plus the channel-number column and the panel title
under Back).

## Why a web app, and how it is made fast
- Samsung lets non-partners build only web apps for its TVs: native C/C++ libraries need a
  Samsung partner group, NaCl (C/C++) ended with 2021 TVs, and Tizen .NET rests on
  Xamarin.Forms, which Microsoft no longer supports. So this is a web app, packaged as a
  `.wgt`, installed on the TV through developer mode, with its own icon, full screen, no
  browser bars, no website and nothing hosted online. No store.
- **Video:** the TV's own hardware player, Samsung AVPlay (MPEG-TS, HLS, HEVC, AC3).
- **Brain:** the shared Rust core (`core/`) compiled
  to WebAssembly and run in a Web Worker: provider answers, name and tag rules (any Xtream
  provider; the words come from `shared/words.json` and each provider's codes are learned at
  sync), filters, search (names in every script, and actors' names), rating, cast, plot and
  the provider's added date per title, watch positions, skip marks, favourites, settings
  file. Same code as the PC, so the same results; a new word in `shared/words.json`
  reaches the TV with no code change. On the TV the
  network goes through the browser (`fetch`) and the catalogue is kept in IndexedDB;
  the core's SQLite and network parts are behind a Cargo feature that only PC turns on.
- **Screens:** plain TypeScript, no framework; a small focus engine of its own; a key press
  only changes what it must; only the tiles near the view exist; posters shrunk for the TV;
  animations move, grow or fade only (the PC's: tile focus 120 ms, row slide 300 ms
  ease-out, filter value row 220 ms ease-out, player controls 250 ms, panels 150 ms).
- **Every TV from 2020 on:** the code uses only what the 2020 TVs' web engine has, enforced
  by a build check. 2018–2019 TVs cannot run WebAssembly and are not supported.

## Look and behaviour
- Same look, style and behaviour as the PC app. Not a pixel-for-pixel copy; sizes may be
  adjusted where that works better from the sofa.
- **The reference, in this order:** (1) the PC app: its screen pictures in
  `pc/crates/ui/compare/app` and the "Not in the mockup" notes in `docs/features.md`;
  (2) the big-screen mockup, `mockup/index.html`, for everything the PC app did not change.
  The TV app is a web app, so the mockup's CSS (colours, font, spacing, focus style) is
  reused directly.
- **Home follows the PC app, not the mockup** (the user left the mockup's Home as it is,
  so it is out of date):
  - the banner turns through the 5 newest movies that have a poster, every 8 seconds; it
    pauses while one of its buttons is highlighted, on other screens and in the player;
    Left on Play and Right on Add to my list turn it by hand, focus staying on the button;
    dots show which movie is on; the movie's name is 64px so long names fit;
  - then Continue watching; Recently added Arabic movies, English movies, Arabic series
    and English series (newest first by the provider's date; series move up when an
    episode is added); My list; Because you watched X; an actor's row (a different
    actor each day); Ramadan {year} (two weeks before Ramadan to 30 days after it);
    Top rated (this year and last). No channels row;
  - Wrestling and Sports shows stay out of the banner and the movie rows.
  The banner's choice and the row rules move into the shared core so the TV and Android
  use the PC's own (see Session A); the current list is in `docs/features.md`.
- **No guide** (removed from the PC app on 2026-12-15; the mockup still shows one): no
  Guide screen, no Guide in the top menu, no programme lines or now/next, no Start over
  in the live player, no guide request to the provider and no guide storage.
- Plus what was added or changed during the PC build:
  - several providers: Choose a provider, the Name field on Sign in, Switch provider;
  - posters from TVmaze and Wikipedia when the provider has none, with no keys;
  - "Other" in every filter; the full Movies and Series lists, no cap;
  - Home rows that scroll sideways, empty rows left out;
  - the app icon: the TV's apps list shows the IPTViewer icon, made from the brand files
    in `brand/` (the PC's `icon.ico` is the Windows form of it);
  - Edit a provider: the same form as Sign in; an empty password keeps the saved one;
  - Live TV: the category list is 360 wide and the channel list 680; each channel row
    shows its number and name, the numbers in a fixed column so every name starts at the
    same place;
  - tiles: the highlighted poster shows a heart (My list); a highlighted Continue watching
    tile shows the heart on the left and a remove cross in the corner, which asks "Remove
    from Continue watching?" first. On the PC these are mouse-only; the TV reaches them by
    holding OK (see Remote);
  - search results show posters and channel logos;
  - player: Back at the top; icons on the buttons (rewind and forward on −10s / +10s, a
    list on Channels and Episodes, layers on Quality, a gear on Settings); a Quality button
    of its own; a Settings button at the right end (Audio and subtitles, skip marks); an
    Episodes panel for series; no time bar on live channels; no Guide or Shortcuts buttons;
  - player side panels: a Back button alone on the top row with the panel's title on its
    own line under it. In Audio and subtitles Back returns to Settings; in any other panel
    it closes the panel. The remote's Back key does the same;
  - Latin-alphabet titles with no language take their category's language, else English
    (in the brain, so the TV has it with no extra work);
  - long text wraps, category names stay on one line, Arabic titles in the asked weight;
  - Export and Import settings (see below).

## Remote
- Arrows, OK, Back everywhere. Play/Pause, Stop, Rewind, Fast-forward in the player;
  CH+ / CH− change channel in the live player; number keys jump to 0–90% as on PC.
- **Holding to seek** (Left/Right, Rewind/Fast-forward, or OK on −10s / +10s) goes faster the
  longer it is held; the video jumps once, after the button is let go. A short press is 10 seconds.
- **Holding OK on a tile** opens a small menu: "Add to my list" / "Remove from my list",
  and on a Continue watching tile also "Remove from Continue watching" (which asks first,
  as on the PC). A short OK opens the title as before.
- Back on Home asks "Press Back again to exit". When Home sends the app to the background,
  the position is saved and playback pauses.
- Settings shows the remote's buttons in place of the PC's keyboard list.
- The TV's own volume keys handle sound (no volume or mute in the app).
- The screen saver is off while something plays.
- Sign-in fields use the TV's own keyboard; the user types the login on the TV. Search
  keeps the app's on-screen English/Arabic keyboard.
- Voice search through the remote's microphone where the TV offers it (later step).

## Left out (PC only)
- Window buttons, dragging and resizing the window, any-window-shape and ultrawide layouts,
  full screen on F (the TV is always 1920×1080, full screen).
- Mouse-only: hover arrows on rows, wheel and drag scrolling, clicking the video, the
  right-click Paste menu. Ctrl+V paste.
- Frame grabs from the video: no "where I left off" picture and no frame for a missing
  poster; the provider's episode picture or the poster is used.
- libmpv, the Windows installer, the log file in `%LOCALAPPDATA%`.

## Different on the TV
- **Login storage:** Samsung's secure key storage if the TV allows it to apps; otherwise the
  app's private storage on the TV. Checked before it is built.
- **Export / Import settings:** `IPTViewer-settings.json` on a USB stick, if the TV lets
  apps read and write it; otherwise this waits.

## How it is built: sessions (agreed 2026-12-13)

This session supervises and plans: it keeps the plan and docs, writes each session's brief,
checks each report and result, merges the work, handles git (commits only when the user
asks) and ticks `docs/features.md`. Each build session works only in its own folders, posts
its change list and waits for the user's **approve** before writing code, asks before any
download, does not commit, and tests only what a change touches (`CLAUDE.md`). The contract
between the parts (folders, what each offers the others) is `docs/samsung-architecture.md`.

Done on 2026-12-15, in this session: the core moved from `pc/crates/core` to
`IPTViewer/core/`. It is still built as part of the PC workspace (`pc/Cargo.toml` lists
`../core`, and `core/Cargo.toml` names `../pc` as its workspace), so there is one target
folder and one lock file; the core's and the PC app's tests passed after the move. Each version has its own
folder: `pc/`, `samsung/`, `android/`.

**Round 1, three sessions in parallel:**

| Session | Owns | Job | Downloads it asks for |
|---|---|---|---|
| A: Brain for the TV | `core/`, `samsung/core-wasm/`, and the PC files the moved rules come out of | Clear the warnings of the switched-off build. **Move the rules that today sit in PC-only code into the shared core**, so the TV and Android do not rewrite them (the core is about 4,000 lines; about as much logic again sits in the PC's app and screens code): the Home rows, the banner's choice of movies and the suggestions; the "Other" filter value; the poster matching rules for TVmaze and Wikipedia (the requests themselves stay per device); the provider list and the account status lines; the settings file format and how an imported file merges; the watch-state rules now tied to the PC's database (resume, finished at 95%, Continue watching order, watched history, My list, favourites), with a store that works in memory for the TV. The PC app then calls the core for these, and looks and behaves as before. The connector (wasm-bindgen) for the screens. Build to WebAssembly; pass the shared search tests there; measure search on the full saved lists. Every PC test stays green. | Rust WebAssembly add-on, wasm-bindgen |
| B: TV platform | `samsung/platform/`, `samsung/config.xml`, the build setup | Project setup, Samsung packaging and install, the app icon from `brand/`. Remote buttons including holding OK, AVPlay (with a stand-in player for the PC), catalogue storage (IndexedDB), provider requests (`fetch`). Check login storage and USB access. Samsung's signing certificate and its password stay outside the project folder; the user types the password. | TypeScript, esbuild, Samsung's Tizen tools |
| C: TV screens | `samsung/ui/` | Focus engine, tiles, rows, filter rows, then the screens, following the reference order in "Look and behaviour": the PC app's pictures first, the mockup's CSS for the rest. Home, the player's buttons, icons and panels, the tile menu and Live TV as in the PC app. No Guide screen. Sample data and a stand-in player; checked in a hidden browser against the PC's pictures and the mockup. | none beyond B's TypeScript |

**Round 2, speed test on the user's TV (session D):** starts as soon as A and B report; it
does not wait for C, which keeps building screens. A small app with a simple poster grid
of its own, not the full screens: a real stream playing in AVPlay, search over the full
saved lists in WebAssembly, the poster grid moved with the remote. Measured on the TV:
start-up time, time per key press, search time. If it is not fast enough, A, B or C get a
fix brief before going further.

**Round 3, the full app (session E):** joins everything, like the PC's app part: sign in,
providers, sync, daily refresh, settings and export/import, posters from TVmaze and
Wikipedia, the player's controls; then the full pass with only the remote.

## Known limits
- The TV and the PC must be on the same network to install.
- The app may need re-installing when Samsung's developer certificate expires.
- Only the user's TV can be tested: a 2021 UA60AU8000 (Tizen 6.0), close to the oldest
  supported TVs. 2020 models are covered by the build check only; newer ones are faster.
- The player hands subtitle text to the app, so the screens draw subtitles themselves.
- An episode's skip marks made on another device arrive through the settings file.

## Checks
- The shared search tests pass in the WebAssembly build.
- Screens compared with the PC's pictures and the mockup for look and behaviour.
- No certificate, key or login file in the project folder (`.gitignore` covers them).
- Install on the TV through developer mode; full pass with only the remote.
