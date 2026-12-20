# Samsung TV app: how the parts fit (the contract between the build sessions)

Written 2026-12-15. `docs/samsung-tv.md` says what the app is and how the sessions run;
this file says who owns which folder and what each part gives the others. A change to this
file goes through the planning session, not a build session.

## 1. Folders and owners

```
IPTViewer/
  core/                  the shared Rust brain (PC, Samsung, Android)      Session A
  shared/                words.json, search-cases.json                     Session A
  samsung/
    contract/            the TypeScript types both sides agree on
      brain.d.ts         what the brain offers                             Session A
      platform.d.ts      what the TV platform offers                       Session B
    core-wasm/           Rust crate that wraps core/ for WebAssembly       Session A
    platform/            player, storage, network, remote, login storage   Session B
    ui/                  focus engine, components, screens, styles         Session C
    app/                 joins the three (round 3)                         Session E
    speedtest/           the small test app for the user's TV (round 2)    Session D
    config.xml, package.json, tsconfig.json, build/                        Session B
    dist/                build output (not in git)
  pc/                    the PC app. Session A changes it only where a rule moves out
                         of it into core/; nobody else touches it.
```

A session writes only in its own folders. It may read everything. If it needs a change in
another session's folder, it says so in its report and the planning session passes it on.

## 2. How the pieces talk

```
remote key -> ui (main thread) -> brain (Web Worker, WebAssembly)   questions and answers
                    |                  ^
                    v                  | lists read from / saved to
              platform: player (AVPlay), storage (IndexedDB), network (fetch),
                        remote keys, login storage, USB file
```

- The screens never touch `tizen`, `webapis`, `fetch`, IndexedDB or the WebAssembly module
  directly. They call the two interfaces in `samsung/contract/`. This is what lets the
  screens run in a PC browser with stand-ins, and lets each session work alone.
- The brain never touches the network or storage. The platform fetches the provider's
  text and hands it to the brain; the brain hands back what to save.
- Every brain call is asynchronous (a message to the worker and an answer back), so a slow
  search never freezes the screen. A newer search cancels the answer to an older one.
- Lists cross to the screens in pages (for example 60 titles at a time), never the whole
  catalogue, so the screen side stays small.

## 3. What the brain offers (`samsung/contract/brain.d.ts`, Session A)

Session A's first deliverable is this types file, so Session C can build against it.
The calls, in plain words (the exact names and shapes are A's, kept as close as possible
to what the PC app already uses):

| Group | Calls |
|---|---|
| Provider | build the request addresses for a login; read the account answer into a status line (Active until…, Expired, …); read each list answer; hide the password in any error text |
| Catalogue | build the catalogue from the provider's lists; give it back as bytes to save and load it again from saved bytes; when it was last synced |
| Browsing | Home (banner movies and every row, already decided and ordered); Live TV categories and channels with versions; Movies and Series pages for a set of filters; the eight filters with their values, including "Other"; a title's detail page; a series' seasons and episodes |
| Search | results for a query (channels, movies, series, episodes), newest request wins |
| Watch state | save a position; where to resume (5 s earlier); finished at 95%; Continue watching in order; remove from Continue watching; next episode; history |
| My list and favourites | add, remove, is it on, the lists |
| Skip marks | set intro and outro, clear, which Skip button to offer at a moment |
| Posters | for a title with no poster: which TVmaze and Wikipedia addresses to ask, and how to pick the right answer. The platform does the asking |
| Settings | read and set a setting; clear history; clear marks; export the settings file; preview and merge an imported file |
| Streams | the address to play for a channel version, a movie copy, an episode |

Rules for the brain:
- One Rust core for every app. Anything the TV needs that the PC has only in
  `pc/crates/app` or `pc/crates/ui` moves into `core/`, and the PC then calls the core, so
  the PC looks and behaves as before and every PC test stays green.
- Built with `--no-default-features` (no SQLite, no `ureq`). Watch state and settings
  live in memory in the brain and are handed to the platform to save after each change.
- The WebAssembly must run on 2020 TVs (their web engine is Chromium 69). Session A checks
  which WebAssembly features the Rust build switches on by default and turns off any that
  Chromium 69 lacks; this is confirmed on the real TV in round 2.
- The login never appears in a log, an error text or a saved catalogue.

## 4. What the platform offers (`samsung/contract/platform.d.ts`, Session B)

Session B's first deliverable is this types file plus a stand-in for each part that runs
in a PC browser.

| Part | On the TV | Stand-in on the PC |
|---|---|---|
| Player | Samsung AVPlay: open, play, pause, seek, stop, position and length, audio and subtitle tracks, events (buffering, ended, error, and **subtitle**: AVPlay hands each subtitle line to the app, which draws it over the video). The video is drawn behind the page, so the player screen stays see-through | an HTML video element or a fake clock |
| Storage | IndexedDB: the catalogue bytes, watch state, settings, per provider | the browser's IndexedDB |
| Network | `fetch` for the provider's lists and the poster lookups, with a timeout and a clear error | the same, or recorded answers from `core/tests/fixtures` |
| Remote | key names for arrows, OK, Back, media keys, CH+/CH−, numbers; **holding OK** reported as its own event; registering the keys with the TV | the keyboard |
| Login storage | Samsung's Key Manager (allowed with a normal developer certificate); if the TV refuses it, the app's private storage. The platform says which one is in use | the browser's storage, test logins only |
| App life | going to the background and coming back, exit, screen saver off while playing | page visibility |
| File | reading and writing `IPTViewer-settings.json` on a USB stick, if the TV allows it | a file picker |

Rules for the platform:
- No real login in any file, test or log. The user types the login on the TV's sign-in
  screen. Stand-ins use made-up logins and the recorded answers.
- Samsung's signing certificate and its password stay outside the project folder; the
  user types the password.
- Nothing from `sample/` or the mockup's private data goes into `samsung/dist/` or the
  packaged app.

## 5. The screens (`samsung/ui/`, Session C)

- Plain TypeScript and CSS, no framework. Order of work: focus engine, then tile, row,
  filter row, list row, button, side panel, then the screens.
- Reference order: the PC app (`pc/crates/ui/compare/app` and the "Not in the mockup"
  rows of `docs/features.md`), then the mockup's CSS and behaviour.
- A key press changes only what it must. Only tiles near the view exist in the page.
  Animations move, grow or fade only (the PC's timings are in `docs/samsung-tv.md`).
- Until `brain.d.ts` and `platform.d.ts` exist, C builds the focus engine and components
  on sample data shaped like the mockup's; it then switches to the two contract files.
- Checked in a hidden browser at 1920×1080 with the keyboard standing in for the remote.

## 6. Building

- One command in `samsung/` builds everything into `samsung/dist/`: the WebAssembly from
  `core-wasm/`, the TypeScript bundled with esbuild, the CSS, fonts and icon. A second
  command packages `dist/` as the `.wgt`; installing on the TV is a command the user runs.
- Commands in `samsung/` (all Session B's): `npm run build`, `npm run typecheck`,
  `npm run check2020`, `npm run pc-check` (the PC stand-ins, hidden browser),
  `node build/tv-check.mjs` (the TV parts against a fake TV, hidden browser) and
  `npm run package -- <certificate profile>`. The steps for the TV itself, which the user
  runs, are in `samsung/build/INSTALL-ON-TV.md`.
- **2020-TV check:** the bundle is built for Chromium 69, and the build fails if the code
  uses a web feature that engine does not have. Session B sets this up.
- Downloads each session asks the user for before installing (name, source, size):
  A: Rust's WebAssembly target and `wasm-bindgen`; B: TypeScript, esbuild and Samsung's
  Tizen tools; C: nothing beyond B's.

## 7. Rules for every build session

1. Read `CLAUDE.md`, `PLAN.md`, `docs/samsung-tv.md` and this file first.
2. Post a plain-language list of what will change and wait for the user's **approve**
   before writing or editing any source file.
3. Ask before any download.
4. Never take, type or handle the IPTV password.
5. Work only in your own folders. Do not commit, do not switch branches, do not push.
6. Test only what a change touches; tests and test windows run hidden.
7. End with a report: what was built, which checks ran and what they did not cover, what
   you need from another session, and any change you want in this file.
