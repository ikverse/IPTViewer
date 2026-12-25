# Third-party software

## In the PC app: mpv and FFmpeg

`IPTViewer-PC.exe` carries a copy of **libmpv** (`libmpv-2.dll`), which plays the video. It
is packed inside the exe and unpacked, unchanged, to `%LOCALAPPDATA%\IPTViewer\mpv\` the
first time the app starts. IPTViewer loads it at run time and does not change it.

| | |
|---|---|
| What | libmpv 2 with FFmpeg and the libraries it is built with (libass, libplacebo, and others) |
| Build used | `mpv-dev-x86_64-20261210-git-afd386480c.7z` from [shinchiro/mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261210), linked from [mpv.io/installation](https://mpv.io/installation/) |
| Licence | This build is made with mpv's GPL features on, so it is under the **GNU General Public License, version 2 or later** ([text](https://www.gnu.org/licenses/old-licenses/gpl-2.0.html)). FFmpeg and the other libraries keep their own licences (GPL or LGPL). |
| Source code | mpv: <https://github.com/mpv-player/mpv> (commit `afd386480c`) · FFmpeg: <https://ffmpeg.org/download.html> · the build scripts that list every library and version: <https://github.com/shinchiro/mpv-winbuild-cmake> |

To use a different libmpv, set `MPV_DLL_PATH` to its file or folder before starting the app,
or build the PC app with `IPTVIEWER_MPV_DLL` pointing at it.

## In every app: the title database

Every app carries a database of film and series names with their years, countries, languages
and genres, in two separate files:

| File | From | Licence |
|---|---|---|
| `wikidata.gz` | [Wikidata](https://www.wikidata.org) | Public domain ([CC0](https://creativecommons.org/publicdomain/zero/1.0/)) |
| `tvmaze.gz` | [TVmaze.com](https://www.tvmaze.com) | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Changed: only names, numbers, years, countries, languages and genres are kept, with the country, language and genre words brought to IPTViewer's own list. This file may be passed on under the same licence. |

`tools/details-files.rs` makes both. IMDb's ratings are not in any app: each device downloads
them from IMDb.

## Other parts

The Rust, Kotlin and TypeScript libraries each app is built with are listed in their own
files: `pc/Cargo.lock` and `core-brain/Cargo.lock`, `android/gradle/libs.versions.toml`, and
`samsung/package.json`. Each keeps its own licence.

Fonts: Manrope and Noto Sans Arabic, both under the SIL Open Font License 1.1.
