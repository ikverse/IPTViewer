# LG TV (webOS, 2020 and newer) — asked for and built 2026-12-22/23

The fourth version, after PC, Samsung TV and Android. The user asked for it to be "exactly
like the Samsung TV version", with its own installer. `docs/samsung-tv.md` describes the look,
the remote and the screens; this file says only what is different on LG.

**Nothing here has been seen on an LG TV yet.** Everything was checked on a PC only (see
"Checks"). The first run on a real TV is the test of the player and of the install.

## The same app as Samsung's

- LG TVs (webOS) run web apps, as Samsung TVs do. The LG app is the Samsung app: the same
  screens (`samsung/ui`), the same joined app (`samsung/app`, started through
  `samsung/app/start.ts`), the same brain as WebAssembly in a Web Worker
  (`samsung/core-wasm`). A change to a Samsung screen reaches LG with the next LG build.
- `lg/` holds only what differs: the TV's parts (`lg/platform`), the app's start
  (`lg/app/main.ts`), `appinfo.json`, the icons, and the build, check and packaging scripts.
- The reference for look and behaviour is the Samsung TV app, and through it the PC app and
  the mockup (`CLAUDE.md`).

## Different on LG

| | Samsung | LG |
|---|---|---|
| Video | Samsung AVPlay | The page's own video element, which webOS plays in hardware (`lg/platform/player.ts`) |
| Package | `.wgt`, signed with a Samsung certificate made for the TV | `.ipk`, no certificate, written by `lg/build/package.mjs` (no LG tool needed) |
| Install | Developer mode on the TV, Samsung account in the browser | The **Developer Mode** app on the TV with an LG developer account, then `IPTViewerInstaller-LG.exe` |
| Oldest TV | 2020 (Tizen 5.5, Chromium 69) | 2020 (webOS 5, Chromium 68) |
| Login storage | Samsung's Key Manager, else private storage | The app's private storage (LG has no secure key store for apps) |
| Export / Import settings | A USB stick | Left out: LG gives apps no USB stick. The IPTViewer account carries the settings |
| Screen saver | Switched off by the app while playing | The TV keeps it off by itself while a video plays |
| Remote's Back | Key 10009 | Key 461 (`disableBackHistoryAPI` in `appinfo.json` sends it to the app) |
| Keys to register | Media, channel and number keys | None: every key reaches the app |

- **Subtitles** are drawn by the screens, as on Samsung: the chosen subtitle track is read
  from the video element and each line handed to the screens.
- **Going to the background** lets go of the stream (webOS takes the decoder from a hidden
  app); coming back opens it again at the same place.
- **The brain's file** is loaded with `fetch`, and with an old-style request if the TV
  refuses that for a file inside the app (`samsung/core-wasm/worker.ts`).
- **The Magic Remote's pointer does nothing** in this version: the screens have no pointer
  handling. Arrows, OK and Back drive everything. While the pointer is showing, OK clicks at
  the pointer instead of pressing the highlighted item; an arrow press hides the pointer.

## Developer mode on LG runs out

Samsung's developer mode stays on. LG's is a session with a clock: the Developer Mode app on
the TV shows the time left, and it has to be extended before it reaches zero (the button in
that app, or **Extend developer mode** in the installer). When a session runs out, LG may
remove apps installed this way; then the app is installed again with the installer. Its saved
sign-in and watch positions go with it, which is what the IPTViewer account is for.

## Unproven until a TV is tried

1. That the package installs (its layout follows LG's packager, but was written here).
2. Live channels (MPEG-TS), movies (HLS) and episodes in the video element.
3. Choosing between audio tracks, and subtitles carried inside a stream.
4. Speed with the remote on a 2020 or 2021 TV.
5. The installer's steps against a real TV (`docs/install-on-lg-tv.md`).

## Building

```
cd samsung
npm install          # once: esbuild and TypeScript, used by both TV apps
cd ../lg
npm run package      # the LG check, the brain, the build, then dist/IPTViewer-LG.ipk
```

- `npm run check`: the LG check. Samsung's 2020-TV check over both apps' folders, then the
  few features Chromium 69 has and Chromium 68 lacks.
- `npm run typecheck`: the type check with LG's narrower library list (no `Array.flat`).
- `node build/build.mjs --no-wasm`: the screens only, with the brain already built.
- The private-data guard is the Samsung build's own (`samsung/build/private-data.mjs`).
- The hidden walkthrough of the joined app runs on the LG build too:
  `WALK_DIST=../lg/dist node app/tests/walk.mjs live film settings` in `samsung/`. In a PC
  browser the LG app uses the PC stand-ins, so this checks the LG bundle and its screens, not
  LG's TV parts.

### How to release

1. Raise `version` in `lg/appinfo.json`, and the same in `lg/package.json`. Only the LG
   version: the other apps have their own.
2. `npm run package` in `lg/`, then `pc\build-release.ps1 -InstallerLG`.
3. A GitHub release tagged `lg-vX.Y.Z` with `IPTViewer-LG.ipk` and
   `IPTViewerInstaller-LG.exe` attached. The TV app does not update itself: run the
   installer again.

## Checks (2026-12-23)

- The LG check and the type check pass.
- The package was read back: `debian-binary`, `control.tar.gz`, `data.tar.gz`, the app under
  `usr/palm/applications/com.iptviewer.tv/`.
- The hidden walkthrough on the LG build, and on the Samsung build after the shared start
  was split out.
- Not covered: anything on an LG TV.
