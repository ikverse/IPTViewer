# IPTViewer for PC

The reference IPTViewer: a fast native Windows app with its own window, built in Rust with
Slint, playing video through libmpv. Every other version follows its look and behaviour.

![Home on the PC](../docs/screenshots/pc/home.png)

## Install

1. Download `IPTViewer-PC.exe` from the newest
   [`pc-v…` release](https://github.com/ikverse/IPTViewer/releases?q=pc-v).
2. Put it anywhere and run it. It is the whole app in one file.
3. Windows may show "Windows protected your PC" because the app is not signed: choose
   **More info › Run anyway**.

Windows 10 and 11, 64-bit. The video player (libmpv) is packed inside the exe; the first
start unpacks it once to `%LOCALAPPDATA%\IPTViewer\mpv\`, which takes a second or two.
Nothing is installed system-wide. To remove the app, delete the exe and
`%LOCALAPPDATA%\IPTViewer` (which also holds your saved catalogue and settings).
About libmpv's licence: [THIRD-PARTY.md](../THIRD-PARTY.md).

**Updates.** The app looks for a newer `pc-v…` release once a day (never while a video plays)
and downloads it beside the exe. Home then shows "Update 1.1.0 ready · Restart", and Settings
› About has **Restart to update**: the app swaps the exe and starts again. Settings › About ›
**Check for updates** looks now. If the exe's folder cannot be written to (for example
Program Files), the app offers the download page instead.

## Made for the desktop

- **Its own window**: custom title buttons, drag anywhere on the top bar, resize to any
  shape from a narrow half-screen to a 32:9 ultrawide.
- **Mouse**: hover arrows on rows, wheel scrolling, a heart and a remove cross on posters,
  click the video to show the controls, the mouse's Back button goes back.
- **Keyboard**: arrow keys and Enter everywhere, plus player shortcuts: Space or K to play
  and pause, ← → to jump 10 s, ↑ ↓ for volume, M to mute, F for full screen, S or A for
  subtitles and audio, C for channels, N for the next episode, I and O for intro and outro
  marks, 0–9 to jump through the film, Esc and Backspace to go back. Settings lists them.
- **Headphone and media keys** through Windows' media controls.
- Copy and paste in every field, with right-click Paste.

## Features

- **Live TV** with categories, favourites, a live preview and a quality picker (4K, FHD,
  HD, SD) when a channel comes in several versions.
- **Matches**: the football schedule as cards with team logos, in Egypt time; a card plays
  the channel that shows the match.
- **Movies and Series** with eight filters read from the provider's names, detail pages
  with seasons and episodes, and copies of the same title merged into one entry.
- **Smart search** in English and Arabic with an on-screen keyboard for both, typo-tolerant.
- **Player** with audio and subtitles, quality versions, resume, Continue watching, next
  episode, Episodes and Channels panels, skip intro and outro, and Try again or Try another
  version on an error.
- **Posters** from the provider, TVmaze or Wikipedia, or a frame from the film itself.
- **Several providers**, each with its own catalogue; the login is kept in the Windows
  credential store.
- **IPTViewer account** to keep My list, favourites, history and settings in step with
  the phone and the TV.
- **Settings**: text size, playback defaults, Matches on or off, clear history, export and
  import settings.

## Screenshots

| | |
|---|---|
| ![Live TV](../docs/screenshots/pc/live-tv.png) | ![Matches](../docs/screenshots/pc/matches.png) |
| ![Movies with filters](../docs/screenshots/pc/movies-filtered.png) | ![A film's page](../docs/screenshots/pc/detail.png) |
| ![A series with its episodes](../docs/screenshots/pc/series-episodes.png) | ![Search in Arabic](../docs/screenshots/pc/search-arabic.png) |
| ![The player](../docs/screenshots/pc/player.png) | ![The player's Channels panel](../docs/screenshots/pc/player-channels.png) |
| ![Settings](../docs/screenshots/pc/settings.png) | |

## How it is built

| Part | What it does |
|---|---|
| [`../core`](../core) | The shared Rust core: provider lists, catalogue, filters, search, history, matches, sync (also used by the Samsung and Android apps) |
| [`crates/player`](crates/player) | libmpv drawn inside the Slint window |
| [`crates/ui`](crates/ui) | Every screen in Slint, and a tool that draws them all to pictures with no window |
| [`crates/app`](crates/app) | Joins them: the window, storage, the credential store, downloads, posters |

Build (Rust 1.95 or newer):

1. Get libmpv: download a `mpv-dev-x86_64-*.7z` build from
   [shinchiro/mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake/releases)
   (linked from [mpv.io](https://mpv.io/installation/)) and unpack it into
   `crates/player/third_party/mpv/`. That folder is not in git.
2. Build the release, in PowerShell:

   ```
   cd pc
   .\build-release.ps1
   ```

   It checks libmpv is there and IPTViewer is closed, builds, checks the DLL got packed in,
   and puts the result in `dist\IPTViewer-PC.exe`. `-Installer` also builds the Samsung TV
   installer into `dist\`; `-MpvDll <path>` packs a libmpv-2.dll from somewhere else.

For development, plain `cargo build --release -p iptviewer` gives
`target/release/iptviewer.exe`, with `libmpv-2.dll` packed inside it by
`crates/app/build.rs`. Without the DLL that build still works, and the exe looks for
`libmpv-2.dll` next to itself. Only `build-release.ps1` builds look for updates.

### How to release

1. Raise `version` in `crates/app/Cargo.toml`. Only the PC version: Android and the TV have
   their own.
2. The build packs the title database already in `title-database/`, however old, and stops
   only when there is none. Rebuild it only when wanted, from `core/`:
   `cargo run --release --example details-files` (about six minutes).
3. Run `.\build-release.ps1`.
4. Make a GitHub release tagged `pc-vX.Y.Z` with `dist\IPTViewer-PC.exe` attached under that
   name. The installed apps find it within a day.

`cargo run --release -p iptviewer-ui --example shoot` draws every screen to
`crates/ui/compare/app/` with no window on screen.

More detail: [pc-architecture.md](../docs/pc-architecture.md).
