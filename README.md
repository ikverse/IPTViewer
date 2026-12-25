<p align="center">
  <img src="brand/logo.png" alt="IPTViewer" width="320">
</p>

<p align="center">
  <b>A fast, good-looking IPTV player for the whole family: on the PC, the phone, Google TV, Samsung TVs and LG TVs.</b>
</p>

<p align="center">
  <a href="https://github.com/ikverse/IPTViewer/releases">Download</a> ·
  <a href="#features">Features</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="#the-apps">The apps</a> ·
  <a href="#how-it-is-built">How it is built</a>
</p>

![IPTViewer on the PC: Home](docs/screenshots/pc/home.png)

IPTViewer plays **Live TV, Movies and Series** from an IPTV provider that uses the
**Xtream Codes** login (a server address, a username and a password). It turns the
provider's long, messy lists into a clean catalogue: posters, filters, smart search in
English and Arabic, Continue watching, My list and a football schedule that opens the
right channel.

It is one app on four kinds of screen, with the same look, the same words and the same
behaviour everywhere. An optional IPTViewer account keeps your lists in step across all of
them.

> IPTViewer is a player only. It comes with **no channels, films or series**: you sign in
> with your own provider.

## Download

Every version is on the [Releases page](https://github.com/ikverse/IPTViewer/releases). Each app has its own version and its own
releases: `pc-v…` for the PC, `android-v…` for Android, `tv-v…` for the Samsung and LG TVs together (the
releases before them are tagged by date). The PC and Android apps update themselves.

| Device | File | How to install |
|---|---|---|
| Windows PC (10 and 11, 64-bit) | `IPTViewer-PC.exe` | One file: put it anywhere and run it. [More](pc/README.md#install) |
| Android phone, tablet, foldable, Google TV (Android 7+) | `IPTViewer-Android.apk` | [Install on Android](docs/install-on-android.md) |
| Samsung TV or LG TV (2020 and newer) | `IPTViewerInstaller.exe` | One installer for both: run it on a Windows PC on the same Wi-Fi and choose Samsung or LG. [Install on a Samsung TV](docs/install-on-samsung-tv.md) · [Install on an LG TV](docs/install-on-lg-tv.md) (not yet tried on an LG TV) |
| Samsung TV, by hand | `IPTViewer-SamsungTV-unsigned.wgt` | The TV app package itself, for Tizen Studio users |
| LG TV, by hand | `IPTViewer-LG.ipk` | The TV app package itself, for users of LG's own tools |

The apps are installed directly. They are not in any app store.

## Features

**Providers**
- Sign in with any Xtream Codes provider; keep several and switch between them.
- Account status at a glance (Active until…, Expired) and a clear screen when it runs out.
- The catalogue downloads once with live progress, then refreshes quietly in the background.
- Works offline from the saved catalogue, with a bar that says when it was last updated.

**Browsing**
- Home with a turning banner of the newest films and rows: Continue watching, Continue
  watching live TV, Recently added Arabic and English films and series, My list,
  Because you watched…, a different actor's films each day, Ramadan (in season) and Top
  rated.
- Live TV with categories, favourites, a live preview and a quality picker when a channel
  comes in several versions (4K, FHD, HD, SD).
- Movies and Series grids with **eight filters read from the provider's own names**:
  language, country, genre, year, quality, dubbed or subtitled and more.
- **IMDb ratings** on every movie and series tile.
- Missing years, countries, languages and genres are filled in from Wikidata and TVmaze, also
  when the provider spells a title a little differently. A database of 650,000 titles is packed
  inside the app; only about titles newer than it are the two services asked, never while
  something plays.
- Copies of the same title are merged into one entry; every version stays one click away.
- Detail pages with seasons and episodes, and posters from the provider, TVmaze or
  Wikipedia (no API keys needed).
- Full Arabic support, with Noto Sans Arabic.

**Search**
- One search box for channels, films, series and episodes.
- Understands English and Arabic words as filters ("arabic comedy 2025") and forgives typos.

**Player**
- Live TV, films and episodes, with audio and subtitle tracks and quality versions.
- Resumes where you stopped, Continue watching, next episode, Episodes and Channels panels.
- Skip intro and outro from marks you set once per series.
- Channel up and down, headphone and media buttons, and a full set of keyboard shortcuts.
- A clear error with Try again and Try another version.

**Matches**
- Live TV › Matches shows the football schedule as cards with team logos, in Egypt time:
  Live now, Today, Tomorrow and the days after, filtered by competition.
- A card plays the channel that shows the match. It can be switched off in Settings.

**Accounts and sync**
- An optional IPTViewer account (email and password) keeps My list, favourite channels,
  watch positions, Continue watching, skip marks and settings the same on every device.
- Your providers come with you too; you type only the provider's password on a new device.

**Settings**
- Text size (Small, Medium, Large), playback defaults, clear history, export and import
  settings.

## Privacy

- The IPTV password is stored only on the device, in its own safe store (the Windows credential
  store, the Android Keystore, the Samsung TV's key manager). LG gives apps no such store, so on
  an LG TV it stays in the app's own storage on the TV. It is **never synced** and never written
  into a log or an error message.
- There are no ads, no analytics and no tracking.
- Posters, missing details, ratings and the match schedule come from free public services that
  need no key. Details and ratings are looked up on the device. To find a missing poster, or the
  details of a title newer than the app's database, the app sends the title's name to TVmaze,
  Wikipedia or Wikidata, never your login or your provider's address.

## Screenshots

| PC | Samsung TV |
|---|---|
| ![Live TV on the PC](docs/screenshots/pc/live-tv.png) | ![Matches on the TV](docs/screenshots/samsung/matches.png) |
| ![A film's page on the PC](docs/screenshots/pc/detail.png) | ![The player on the TV](docs/screenshots/samsung/player.png) |

| Android phone | Android tablet |
|---|---|
| <img src="docs/screenshots/android/phone-home.png" alt="Home on an Android phone" width="260"> | ![Movies with filters on a tablet](docs/screenshots/android/tablet-movies-filters.png) |

More pictures are in each app's page below.

## The apps

| App | Built with | Read more |
|---|---|---|
| **PC** (Windows) | Rust, Slint, libmpv | [pc/README.md](pc/README.md) |
| **Samsung TV** (Tizen, 2020+) | TypeScript, the Rust core as WebAssembly, AVPlay | [samsung/README.md](samsung/README.md) |
| **LG TV** (webOS, 2020+) | The Samsung TV app with LG's own TV parts; the TV's video element as the player | [lg/README.md](lg/README.md) |
| **Android** (phone, tablet, foldable, Google TV) | Kotlin, Jetpack Compose, Media3, the Rust core over JNI | [android/README.md](android/README.md) |

## How it is built

All the apps share one **Rust core** ([`core/`](core)) that holds everything that is not
a screen: reading the provider's lists, building the catalogue, the tags and filters, the
search, the home rows, watch history, the match schedule and sync. Each app draws its own
screens natively and plays video with the device's best player:

```
              core/  (Rust: catalogue, filters, search, history, matches, sync)
             /                      |                          \
   pc/  (Slint + libmpv)   samsung/  (WebAssembly + AVPlay)   android/  (JNI + Compose + Media3)
```

The design, the feature list and the notes on each part are in [`docs/`](docs):
[features](docs/features.md), [provider findings](docs/provider-findings.md),
[matches](docs/matches.md), [account and sync](docs/account-sync.md).

---

Missing details come from [Wikidata](https://www.wikidata.org) (CC0) and
[TVmaze](https://www.tvmaze.com) (CC BY-SA 4.0; the file of its titles inside the app is under
the same licence, see [THIRD-PARTY.md](THIRD-PARTY.md)). Information courtesy of IMDb (https://www.imdb.com). Used with permission. Each device
downloads IMDb's ratings file from IMDb itself, for personal and non-commercial use; the app does
not contain or pass it on.

IPTViewer is a personal project, made for one family's screens and shared as it is. The PC
app carries libmpv and FFmpeg: see [THIRD-PARTY.md](THIRD-PARTY.md) for their licences and
source code.
