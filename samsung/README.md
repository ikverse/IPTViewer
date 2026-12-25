# IPTViewer for Samsung TV

IPTViewer on the big screen: the whole app driven by the remote, for **Samsung TVs from
2020 and newer** (Tizen 5.5 and up). Same look and same catalogue as the PC app, with
video played by the TV's own player for smooth 4K.

![Home on a Samsung TV](../docs/screenshots/samsung/home.png)

## Install

The easy way needs only a Windows PC on the same Wi-Fi as the TV:

1. Download `IPTViewerInstaller.exe` from the newest
   [`tv-v…` release](https://github.com/ikverse/IPTViewer/releases?q=tv-v).
2. Run it, choose **Samsung TV** and follow its five steps: turn on Developer mode on the TV, pick the TV, sign in
   to your own Samsung account (Samsung needs a certificate made for your TV), install.

Step by step with pictures: [Install on a Samsung TV](../docs/install-on-samsung-tv.md).
No Tizen Studio is needed. If you already use Tizen Studio, the package itself is
`IPTViewer-SamsungTV-unsigned.wgt` in the same release.

## Made for the remote

- Every screen is reached with the arrows, OK and Back; a clear coral frame shows where
  you are.
- **Holding OK** on a poster opens a small menu: Add to My list, Remove from Continue
  watching.
- In the player: play and pause, CH+ and CH−, and the remote's media buttons.
- An on-screen English and Arabic keyboard in Search; Sign in uses the TV's own keyboard.
- Fills wide screens too (21:9 and 32:9), not only 16:9.

## Features

- **Live TV** with categories, favourites, a live preview and a quality picker (4K, FHD,
  HD, SD) when a channel comes in several versions.
- **Matches**: the football schedule as cards with team logos, in Egypt time, for the next
  3 days; OK on a card opens the channel. It can be switched off in Settings.
- **Movies and Series** with eight filters read from the provider's names, detail pages
  with seasons and episodes, and copies of the same title merged into one.
- **Smart search** in English and Arabic, typo-tolerant, with posters in the results.
- **Player** with audio and subtitles, quality versions, resume, next episode, Episodes and
  Channels panels, skip intro and outro, and Try again or Try another version on an error.
- **Background refresh** with a refresh button in the top bar; the saved catalogue works
  without internet.
- **IPTViewer account** to keep My list, favourites, history and settings the same as on
  your PC and phone. The IPTV password stays on the TV.
- **Settings**: text size, playback defaults, Matches on or off, clear history, export and
  import settings on a USB stick.

## Screenshots

| | |
|---|---|
| ![Live TV](../docs/screenshots/samsung/live-tv.png) | ![Matches](../docs/screenshots/samsung/matches.png) |
| ![Movies with a filter](../docs/screenshots/samsung/movies-filtered.png) | ![A series with its episodes](../docs/screenshots/samsung/series-detail.png) |
| ![Search in Arabic](../docs/screenshots/samsung/search-arabic.png) | ![The player](../docs/screenshots/samsung/player.png) |
| ![Settings](../docs/screenshots/samsung/settings.png) | |

On a 21:9 screen:

![Home on a 21:9 screen](../docs/screenshots/samsung/wide-home-21x9.png)

## How it is built

- `app/`: the joined TV app, `ui/`: the screens and the remote's focus engine (TypeScript).
- `core-wasm/`: the shared Rust core ([`../core`](../core)) compiled to WebAssembly and run
  in a Web Worker, so the screens never wait on it.
- `platform/`: the TV's parts (AVPlay video, the remote, storage, the key manager), with
  stand-ins so the whole app also runs in a desktop browser for testing.
- Built for the TV's 2020 web engine (Chromium 69); a check refuses anything it lacks.

Build (Node.js, Rust and wasm-bindgen installed):

```
cd samsung
npm install
npm run package     # builds dist/ and dist/IPTViewer-unsigned.wgt
```

`npm run build -- --no-wasm` rebuilds only the screens.

### How to release

The Samsung and LG TV apps share one version and one release; the PC and Android have their own.

1. Raise `version` in `config.xml` and `package.json` here, and the same in `lg/appinfo.json`
   and `lg/package.json`.
2. The build packs the title database already in `title-database/`, however old, and stops
   only when there is none. Rebuild it only when wanted, from `core/`:
   `cargo run --release --example details-files` (about six minutes).
3. Build the installer with `pc\build-release.ps1 -Installer`: it makes both TV packages and
   carries them.
4. Make a GitHub release tagged `tv-vX.Y.Z` with `IPTViewer-SamsungTV-unsigned.wgt`
   (`dist/IPTViewer-unsigned.wgt`), `lg/dist/IPTViewer-LG.ipk` and `IPTViewerInstaller.exe`
   attached. The TV app does not update itself: run the installer
   again. More detail:
[samsung-tv.md](../docs/samsung-tv.md), [samsung-architecture.md](../docs/samsung-architecture.md).
