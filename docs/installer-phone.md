# IPTViewer Installer for Android phones: plan

**Status: planned, not built.** Agreed 2026-12-17. Built after the Windows installer has
installed on the real TV.

A small, fast phone app that puts IPTViewer on a Samsung TV with **no PC at all**: the phone
does everything the Windows installer does, over the home Wi-Fi.

## What the user sees

Same five steps as the Windows installer, phone-sized, in the IPTViewer look (dark ground,
Manrope, coral main action), with bigger type and one thing per screen:

1. **Developer mode.** The phone's address fills the screen in huge numbers, with "Copy" and
   the four steps for the TV underneath. A note says the TV must be restarted afterwards.
2. **Find the TV.** TVs on the Wi-Fi as large cards: name, model, and a coloured status
   ("Ready", "Developer mode is off", "Set to another device"). Pull down to search again; a
   field to type an address.
3. **Samsung sign-in** (first time, or a new TV). Samsung's own page opens inside the app.
4. **Installing.** One big progress ring with the stage in words ("Signing", "Sending 74%",
   "Installing 90%").
5. **Done.** "IPTViewer is on Living room TV", buttons **Open it on the TV** and **Another TV**.

Problems show as a full screen with a plain title, what to do, the TV's message in small type,
and **Try again**, plus **Remove the old IPTViewer** where it applies. Same wording as Windows
(`installer/pc/src/main.rs`, `explain`).

"Expressive" here means motion and scale, not extra features: a ring that fills, a check that
draws itself on Done, cards that settle in as TVs are found. It should open in under a second
and have nothing else in it.

## How it is built

- **The same Rust core:** `installer/core` (TV connection, Samsung certificate, signing). Built
  for Android (arm64-v8a and armeabi-v7a) with `cargo-ndk` and called through a thin JNI layer.
  No Kotlin copy of any of it.
- **UI: Kotlin + Jetpack Compose,** like the planned Android app (`docs/android-google-tv.md`),
  with its own fixed theme. No Material look, no wallpaper colours.
- **One small APK,** installed directly (no store). The TV app file
  (`IPTViewer-unsigned.wgt`) is carried inside it, as in the Windows installer.
- **The certificate** is kept in the app's private storage (no other app can read it).
  "Export certificate" (a share sheet) lets the user move it to another phone or to the PC
  installer, so updates keep working.

## Things that differ on a phone

- **Developer mode's Host PC IP must be the phone's address.** If the TV was set up for the PC,
  it has to be changed to the phone and the TV restarted. The app checks the TV's information
  page first and says so when the address does not match.
- **Sign-in happens in a WebView inside the app.** A normal phone browser does not let Samsung's
  page hand the token to the app's listener on the phone, so the app hosts Samsung's page
  itself and listens on `localhost:4794` as on Windows. Samsung's "Sign in with Google" button
  does not work inside a WebView (Google blocks it), so the screen says to use the Samsung
  email and password (and how to set a password on a Google-made Samsung account).
- **Local network access.** The app needs `INTERNET`, `ACCESS_NETWORK_STATE` and
  `ACCESS_WIFI_STATE`, plain-HTTP access to the TV's information page (a network security
  config limited to local addresses), and on newer Android versions the local-network
  permission prompt. **Check** which Android version the family phones run before building.
- **Phone address:** read from the Wi-Fi connection, not mobile data. If the phone is on mobile
  data only, step 1 says "Connect this phone to the same Wi-Fi as the TV".
- **Keep the screen on** during the install, so the phone does not sleep mid-transfer.

## Order of work

1. Build `installer/core` for Android and expose five calls through JNI: find TVs, read a TV
   (ID and developer-mode state), start sign-in (the URL) / finish sign-in (the token), make the
   certificate, sign and install (with progress).
2. The Compose screens, with made-up data first (pictures for the user to approve, as for the
   other apps).
3. Joined up; the user installs the APK on their phone and puts IPTViewer on the real TV
   (2021 UA60AU8000). No emulator unless the user asks.
4. Certificate export / import between phone and PC.

## Open questions for the user

- Which Android version the family phones run (affects the local-network permission).
- Whether the phone app should also install updates on its own when a new IPTViewer is
  published (needs a place to publish releases, e.g. GitHub, once the project is public).
