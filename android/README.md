# IPTViewer for Android

One native app for **Android phones, tablets, foldables and Google TV** (Android 7 and
newer). Upright phones get a phone layout with a bottom bar; anything wider, from a phone
held sideways to a tablet, gets the full PC layout, scaled to fit.

<p>
  <img src="../docs/screenshots/android/phone-home.png" alt="Home on a phone" width="260">
  &nbsp;
  <img src="../docs/screenshots/android/phone-live-tv.png" alt="Live TV on a phone" width="260">
  &nbsp;
  <img src="../docs/screenshots/android/phone-detail.png" alt="A film's page on a phone" width="260">
</p>

## Install

1. Download `IPTViewer-Android.apk` from the newest
   [`android-v…` release](https://github.com/ikverse/IPTViewer/releases?q=android-v).
2. Open it on the device and allow installing from this source when Android asks.

Step by step, including Google TV: [Install on Android](../docs/install-on-android.md).

**Updates.** The app looks for a newer `android-v…` release once a day (never while a video
plays) and downloads it. Home then shows "Update 1.2.0 ready · Install", and Settings › About
has **Install update**: Android's own installer opens and asks before it installs. The first
time, Android asks to allow IPTViewer to install apps. Settings › About › **Check for updates**
looks now. Lists, settings and the login stay.

## Made for every shape

- **Phone**: a bottom bar for Home, Live TV, Movies and Series; tap, long press and swipe.
- **Tablet, foldable, phone held sideways**: the PC's top bar and screens.
- **Half-folded foldable**: the video in the top half, the player buttons in the bottom half.
- **Mouse and keyboard**: hover highlighting, wheel scrolling, right-click Paste and the
  PC's full set of player shortcuts.
- **Desktop windows** (Android 14+): resizable, with full screen on F.

## Features

- **Live TV** with categories, favourites, a quality picker and a quick Channels list in
  the player.
- **Matches**: the football schedule as cards with team logos, in Egypt time; a tap plays
  the channel.
- **Movies and Series** with eight filters read from the provider's names, detail pages
  with seasons and episodes, and copies of the same title merged into one.
- **Smart search** in English and Arabic, typo-tolerant, with the device's own keyboard.
- **Player** (Media3) with audio and subtitles, quality versions, resume, next episode,
  skip intro and outro, a draggable time bar, volume and mute, and headphone buttons.
- **Posters** from the provider, TVmaze or Wikipedia, or a frame from the film itself when
  none exists.
- **IPTViewer account** to keep My list, favourites, history and settings in step with the
  PC and the TV. The IPTV password stays in the Android Keystore.
- **Settings**: text size, playback defaults, Matches on or off, clear history, export and
  import settings through the system file picker.

## Screenshots

On a phone:

<p>
  <img src="../docs/screenshots/android/phone-search.png" alt="Search on a phone" width="260">
  &nbsp;
  <img src="../docs/screenshots/android/phone-player.png" alt="The player on a phone" width="260">
</p>

On a tablet:

| | |
|---|---|
| ![Home on a tablet](../docs/screenshots/android/tablet-home.png) | ![Matches on a tablet](../docs/screenshots/android/tablet-matches.png) |
| ![Movies with filters on a tablet](../docs/screenshots/android/tablet-movies-filters.png) | ![The player's Episodes panel on a tablet](../docs/screenshots/android/tablet-player-episodes.png) |

## How it is built

- `app/`: the screens in Kotlin and Jetpack Compose, the player on Media3 (ExoPlayer),
  posters through Coil.
- `core/`: the shared Rust core ([`../core`](../core)) built for Android with `cargo-ndk`
  and called over JNI, the same brain the Samsung app runs as WebAssembly.

Build (Android SDK, NDK 29, Rust and `cargo-ndk` installed; `local.properties` holds
`sdk.dir`):

```
cd android
gradlew :app:assembleRelease
```

The APK is in `app/build/outputs/apk/release/`.

### How to release

1. Raise `versionName` in `app/build.gradle.kts` (`versionCode` follows from it). Only the
   Android version: the PC and the TV have their own.
2. The build packs the title database already in `title-database/`, however old, and stops
   only when there is none. Rebuild it only when wanted, from `core/`:
   `cargo run --release --example details-files` (about six minutes).
3. Build the release APK as above (debug builds never look for updates).
4. Make a GitHub release tagged `android-vX.Y.Z` with the APK attached as
   `IPTViewer-Android.apk`. The installed apps find it within a day. More detail:
[android-google-tv.md](../docs/android-google-tv.md).
