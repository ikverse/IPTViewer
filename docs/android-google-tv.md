# Android phone and Google TV

Built after the PC and Samsung TV versions (order decided 2026-12-13). The phone, foldable
and tablet app was built on 2026-12-18 (three rounds, below); Google TV comes later in the
same APK. Everything here was decided with the user; `PLAN.md` has the
shared parts (search, filters, resume, skip marks, provider findings).

## Decisions
- **Native Android:** Kotlin + Jetpack Compose. Phone and Google TV are one Android Studio
  project and one APK: shared data, search and player code, with a phone UI and a TV UI
  (Compose for TV) on top. The TV launcher opens the TV UI.
- **It looks like the PC app:** same principles, branding, features, everything. No stock
  Material 3 look and no wallpaper (dynamic) colours. Compose is only the toolkit; the app
  carries its own fixed theme and its own components built to match the mockup: tile, tab
  row, filter row with sliding value row, list row, player overlay.
- **Reference:** `mockup/phone.html` for the phone, `mockup/index.html` for Google TV,
  at the same quality. Where the PC app differs from the mockup (Home, no guide, tile
  buttons, the player's Settings, Episodes, icons and panels), the PC app is the
  reference; `docs/features.md` marks those rows "Not in the mockup".
- **Player:** Media3 / ExoPlayer.
- **Data: the shared Rust brain (decided 2026-12-13).** The Xtream client, name and tag
  rules, filters, search, watch positions, skip marks, favourites and the settings file are
  the Rust code in `core/`, built into the Android app (a thin Kotlin layer calls
  it), as on PC and Samsung. Not a Kotlin copy: a fix or feature there reaches every app.
  Search runs on a background thread. Checked by the shared test cases.
- **Installed directly** (APK), no store. Other people may use it later, so nothing may
  need an account, a key, or per-user setup beyond the provider login.

## Phone layout
- Bottom bar: Home, Live TV, Movies, Series. Search is in the header.
- **No guide** (removed 2026-12-15: the provider sends none), so no Guide button or screen.
- The PC's tile buttons are on the tiles (2026-12-18): a heart on every poster (filled when
  in My list) and, on Continue watching, the heart on the left and a cross that asks
  "Remove from Continue watching?". With touch they always show; with a mouse or keyboard
  only on the highlighted tile, as on the PC. Holding a tile (long press) still opens the
  menu with the same actions, as an extra.
- No on-screen keyboard (the user's choice, 2026-12-18): the device's own keyboard types
  everywhere.
- Rows scroll sideways. Filter values open as a second row under the filter names.
- Detail pages: poster on top, Resume button with the time, episode rows with a left-off
  picture and progress bar.
- Player: Back button, −10s / Pause / +10s, Audio and subtitles, Next episode,
  Mark intro / Mark outro / Clear marks, and a full-width Skip button when a mark applies.

## Google TV layout
- The big-screen layout exactly as on PC, driven by the remote: arrows, OK, Back.
- No Guide in the top menu. Holding OK on a tile opens the tile menu, as on Samsung.
- Launcher banner uses the brand banner (`brand/`), plus remote handling and voice search.

## Features that must match the PC
- Smart filters (Language, Country, Year, Genre, Quality, Collection, Actor, Audio) and
  search that reads those words in English and Arabic.
- One channel with a version picker; copies of a title merged into one entry.
- Resume: one position per movie and episode; coming back starts 5 seconds earlier.
- "Where I left off" picture: a frame grabbed from the video when playback stops.
- Skip intro / outro from the user's own marks, per series.
- Settings transfer file (export / import), which also carries the skip marks.

## Working rules
- The Android emulator is never started unless the user asks in so many words. The user
  installs the APK on the real phone and Google TV and does the full pass.
- The shared search tests run as Android unit tests (`gradlew test`).
- Keep `docs/features.md` up to date: tick each feature as it lands on Android.

## How the Android parts fit

Written 2026-12-18 by build round 1 (the foundation). Rounds 2 and 3 build on it; a change
to the contracts below goes through the planning session.

### Folders and owners

```
core-brain/              the brain the Samsung and Android apps share (core/ turned into the
                         answers of samsung/contract/brain.d.ts). No network, no storage.
android/                 the Android Studio project (one APK: phone, foldable, tablet; Google TV later)
  settings.gradle.kts, build.gradle.kts, gradle.properties, gradle/libs.versions.toml, gradlew
  core/                  :core   Android library
    rust/                the brain over JNI: a small cdylib crate on core-brain/, its own
                         workspace and target folder (rust/target/, not in git)
    src/main/java/app/iptviewer/core/
      Brain.kt           the Brain contract (one suspend fun per call of brain.d.ts)
      Shapes.kt          the data classes of every shape in brain.d.ts
      RustBrain.kt       the real Brain, over JNI (NativeBrain.kt)
      FakeBrain.kt       a stand-in with made-up Arabic and English data
      platform/Platform.kt   Network, Storage, LoginStore, SettingsFile contracts
      platform/Fakes.kt      their in-memory stand-ins
    src/test/            JVM unit tests: RustBrainTest (the real brain), FakeBrainTest
  player/                :player Android library: Player.kt (the contract), FakePlayer.kt
                         (a stand-in with a clock). Media3 / ExoPlayer is declared here.
  app/                   :app    the activity, the Cinema theme, the screens, and (round 3) the
                         real Services that join everything
```

| Module | Owns | Round 2 |
|---|---|---|
| `:core` | the brain (Rust and JNI), the Brain and Platform contracts, their stand-ins | the player-and-platform session writes the real Network, Storage, LoginStore (Android Keystore) and SettingsFile (system file picker) here, next to the fakes |
| `:player` | the Player contract and FakePlayer | the same session writes the real player over Media3 / ExoPlayer, with a Compose surface that shows the video, and the frame grab |
| `:app` | the activity, the Cinema theme (`ui/Cinema.kt`), the screens | the screens session builds the theme, components and screens here, against `Brain`, `Player` and the platform contracts, with `FakeBrain` and `FakePlayer` |

Round 3 joins them: `RustBrain` and the real platform and player in place of the fakes.

### The contracts

- **`app.iptviewer.core.Brain`** mirrors `samsung/contract/brain.d.ts`: same call names,
  every call a `suspend fun`, every shape a data class in `Shapes.kt` (sealed types for
  `HomeRow`, `ProviderState` and `SkipOffer`). Failures throw `BrainException(kind, message)`.
  As in the Samsung worker, `RustBrain` adds `now` to `readAccount` and `providerLine`;
  calls that take a time-zone offset default to the phone's (`localTzOffset()`). The
  settings include Text size (`SettingKeys.TEXT_SIZE`: Small / Medium / Large).
  Percentages (`pct`) are `Double`: the brain sends some as decimals.
- **`RustBrain`** (as `client.ts` and `worker.ts`): every call on one background thread of its
  own, one at a time; the Rust side also holds the brain behind a lock, since its state uses
  `RefCell`. A newer `search` makes an older one return null. The `saves` of each answer go
  to the `onSave` listeners, called on the brain's thread. Once a catalogue is ready the
  search index is warmed after 1.5 s of quiet. Make one with `RustBrain.create()`; `close()`
  frees it. Texts cross JNI as UTF-8 bytes, so Arabic and emoji cross unchanged.
- **`FakeBrain`**: made-up titles (Arabic and English), Home with banner and rows, channels
  with versions (one with more than three), filters, series with several seasons, search,
  settings, watch state, My list, marks. Rules are simplified; it is for building and
  picturing screens. `FakeBrain(latencyMs)` slows every call to show loading states.
- **Platform** (`app.iptviewer.core.platform`), the parts of `samsung/contract/platform.d.ts`
  Android needs: `Network` (getText / getBytes with a timeout, `PlatformException` with a
  kind and the HTTP status, login words hidden in errors, online state), `Storage` (catalogue
  bytes, library and settings text per provider, app-wide values), `LoginStore` (Keystore
  on the phone), `SettingsFile` (export and import through the system file picker). Fakes:
  `FakeNetwork` (answers from a map, for example the recorded answers in
  `core/tests/fixtures`), `FakeStorage`, `FakeLoginStore`, `FakeSettingsFile`.
- **`app.iptviewer.player.Player`**: open with a start position (and live), play, pause,
  seek, stop, position and length, audio and subtitle tracks, events (loaded, position,
  duration, paused, buffering, tracks, ended with a reason, subtitle line, error), and
  `grabFrame` (JPEG bytes) for the "where I left off" picture. `FakePlayer` moves only when
  told (`advance(seconds)`), and can buffer and fail on demand.

### Building

All commands in `android/`. Rust, `cargo-ndk` and the NDK (`29.0.14206865`, set in
`core/build.gradle.kts`) must be installed; `local.properties` (not in git) holds `sdk.dir`.

- `gradlew :app:assembleDebug` builds everything: `:core`'s `rustAndroid` task runs
  `cargo ndk -t arm64-v8a -t armeabi-v7a -P 24 build --release` in `core/rust/` into
  `core/build/rustJniLibs/`, which the APK packs as `lib/<abi>/libiptviewer_brain.so`.
  Cargo rebuilds only what changed (a second or two when nothing did). The APK is
  `app/build/outputs/apk/debug/app-debug.apk`.
- `gradlew :app:assembleRelease` gives the release APK, signed with this PC's Android debug
  key (installed directly, never through a store).
- `gradlew :core:rustAndroid` or `:core:rustHost` builds only the brain (phone or this PC).

- `gradlew :app:assembleRelease` shrinks the app with R8 (`isMinifyEnabled`,
  `isShrinkResources`); `app/proguard-rules.pro` keeps `NativeBrain`'s native methods (the
  JNI names) and the kotlinx.serialization serializers of `:core`. Media3 and Coil bring
  their own rules. The release APK is about 8 MB; copy it to `android/IPTViewer.apk` (not in
  git) for installing (`docs/install-on-android.md`).

### Testing the brain on this PC (no emulator)

- `gradlew :core:testDebugUnitTest` builds the brain for this PC first (`:core:rustHost`:
  `cargo build --release` in `core/rust/`, giving `iptviewer_brain.dll`), then runs the JVM
  unit tests with it on the library path. `RustBrainTest` walks the real brain over JNI
  through the recorded made-up answers in `core/tests/fixtures` (the same walk as
  `samsung/core-wasm/tests/brain.mjs`): readList ×6, buildCatalogue, save and load the
  catalogue, Home, Live TV, filters, titles, detail, episodes, watch state, My list,
  favourites, marks, settings and the settings file, search (a newer one overtaking an
  older one), and Arabic and emoji crossing JNI.
- One test: `gradlew :core:testDebugUnitTest --tests "*RustBrainTest.browsing"`.
- The shared search cases (`shared/search-cases.json`) need the private provider lists in
  `sample/`, so they are not run as Android tests; the same Rust brain runs them on the PC
  (`core/tests/search_cases.rs`) and on the WebAssembly build (`samsung/core-wasm/tests`).

## As built (round 3, 2026-12-18): the joined app

### Layouts
- **Upright phone:** bottom bar (Home, Live TV, Movies, Series), search in the header, as
  `mockup/phone.html` with the PC's changes.
- **Wide windows, the PC layout** (2026-12-18; an open foldable, a tablet, a phone held
  sideways, any window 600 dp wide or more): the PC's screens drawn on its 1920-wide stage,
  zoomed to fit the window (zoom = max(0.66, min(w/1920, h/1080)); `ui/layout/Stage.kt`,
  `wide/`). Tap targets stay at least 44 dp. The PC's top bar: logo; Search, Home, Live TV,
  Movies, Series with the coral line under the open one; clock (the time only under
  900 dp); round refresh button; profile circle and its menu. No side bar or bottom bar.
  - Home: the banner with the poster on the right, then the rows.
  - Live TV: categories with their counts and the Filter list under them, the channels, and
    from 1000 dp wide the preview (a tap chooses, a second tap or a tap on the preview
    plays); under 1000 dp a tap plays. "Tap to watch", or "OK to watch · Back to return"
    with keys.
  - Movies, Series, My list: the heading with its count, the PC's filter tabs and values
    row, the poster grid. Back from a title returns to the same poster and filters.
  - Movie and series page: a Back button above the poster (the player's style), poster and
    words on the left, Play or Resume in coral, the episodes on the right; a window taller
    than wide stacks them.
  - Search: the field at the top under the top bar, the results across the full width.
  - Settings: the PC's list; the keyboard shortcuts beside it only while a keyboard is
    attached.
  - Sign in, Choose a provider, First sync and Account expired keep their centred box, which
    already matches the PC's.
- **Book posture and dual screens** (a fold down the screen): nothing is drawn under the
  fold.
- **Half-folded, tabletop** (stood on the table half-open): the video in the top half, the
  player's buttons and panels in the bottom half. The video surface is moved, not rebuilt
  (`movableContentOf`), so playback carries on when the phone is folded or opened.
- **Text size** (Settings: Small / Medium / Large) scales every text; Arabic text keeps the
  same line height as English, so rows line up.

### The real parts (`app/.../services/`)
`MainActivity` builds one `RealServices` for the process (`AppGraph`) from `RustBrain`,
`Media3Player`, `AndroidNetwork`, `FileStorage`, `KeystoreLoginStore` and
`PickerSettingsFile`. `FakeServices` stays for the screen pictures. As in `samsung/app`:
- **Start-up:** settings, providers and the last provider's login are read; its saved
  catalogue and library are loaded and Home shows at once; the account is checked in the
  background (an expired account goes to the Account expired screen). A catalogue older than
  a day is refreshed quietly; Settings › Refresh catalogue now runs the sync screen.
- **Providers** (`SavedProviders.kt`): several, chosen, switched, edited (an empty password
  keeps the saved one; a changed login is checked first), removed with their files and
  saved login. Sign in checks the account and shows the provider's refusal or expiry in
  words; the first sync shows its steps and counts.
- **Saving:** every save the brain asks for goes to `FileStorage` in order, through one
  queue, so nothing is lost when Android closes the app; the library is per provider, the
  settings are shared. The login is only ever in the Keystore-encrypted store.
- **Posters** (`Posters.kt`): the provider's, else the brain's lookup steps (TVmaze, then
  Wikipedia) one title at a time, at least 0.5 s apart per service, only from the hosts the
  brain names, paused while playing or offline; answers are kept per provider. No picture
  keeps the colour tile.
- **"Where I left off"** (`Frames.kt`): a frame grabbed when a movie or episode is paused or
  left, per watch position, shown on Continue watching tiles and episode rows, removed with
  its position (Remove from Continue watching, Clear watch history).
- **Player:** positions saved on pause, on leaving and every 5 s; resume 5 s earlier with
  "Resuming from …"; next episode; Try again / Try another version; the screen stays on
  while playing; playback pauses when the app goes to the background. Audio and subtitle
  choices from Settings are passed to the player.
- **Offline:** the No internet bar, browsing from the saved catalogue, playing needs the
  connection back.

### Keyboard, mouse and full screen (2026-12-18)
- With a keyboard attached, the PC's player keys: Space or K, ← → (10 s, or the channel when
  live), ↑ ↓ volume, M, S or A, C, N, I, O, 0 – 9, Backspace and Esc; / opens Search;
  Backspace is Back outside a field. F and Esc work full screen only in a resizable
  (desktop or freeform) window, Android 14 and later.
- Mouse: hover arrows on rows, the wheel, hover highlighting with the tile buttons, a click
  on the video shows and hides the controls, right-click Paste in fields.
- A title with no poster gets a frame of the stream about 10% in, as on the PC
  (`FramePoster`, kept under `providers/<id>/posters/`).

### Matching the PC (2026-12-18)
- Home banner: waits while one of its buttons is highlighted (or a menu is open); Left on Play
  and Right on Add to my list turn it, the focus staying on the button (`ui/components/Banner.kt`).
- Phone Live TV tabs show their counts; search results for titles show their qualities
  (`state/Qualities.kt`).
- Player: mute button and volume bar (the device's media volume, `DeviceVolume`), the
  play/pause sign, a draggable time bar, the PC's messages (`playback/PlayerWords.kt`), the PC's
  top line ("4 · Sports · FHD", "Episode 3"). Previous / Next channel go through all
  channels. The end of a video stops there (`EndRule`).
- Sign in: the PC's checks and words; a failed first download returns to Sign in with
  "The lists could not be downloaded…". Remove provider: "Press again to remove"
  (`state/AuthRules.kt`). Settings: Provider, Display, Playback, Library, About.
- Tests: `gradlew :app:testDebugUnitTest --tests "*PcMatchTest"`.

### Tests (all on this PC, no emulator)
- `gradlew :app:testDebugUnitTest --tests "*ServicesTest"`: the real Services on the real
  brain, with `FakeNetwork` answering from `core/tests/fixtures` (made-up logins): sign in
  and first sync, save and reload after a restart, switch / edit / remove providers, poster
  lookup order and spacing, export and import, offline.
- `gradlew :app:testDebugUnitTest --tests "*WideLogicTest"`: the stage's zoom and sizes, the
  tile buttons, Back's return place, the player's keys, the frame-poster rule.
- `gradlew :app:testDebugUnitTest --tests "*PicturesTest"`: pictures of every screen at
  phone upright and sideways, foldable, tablet and tabletop sizes, in `app/build/pictures/`.
- All three modules: `gradlew :core:testDebugUnitTest :player:testDebugUnitTest :app:testDebugUnitTest`.

### Not yet
- Google TV: the TV layout, remote buttons, holding OK, voice search, the launcher banner.
