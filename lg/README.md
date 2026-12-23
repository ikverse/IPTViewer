# IPTViewer for LG TV

IPTViewer on LG TVs (webOS) **from 2020 and newer**: the same app as on a Samsung TV, driven
by the remote, with video played by the TV's own hardware player.

It looks and works like the Samsung TV app: see [samsung/README.md](../samsung/README.md) for
the features and screen pictures. What is different on LG is in
[docs/lg-tv.md](../docs/lg-tv.md).

> Built on 2026-12-23 and checked on a PC only. It has not been tried on an LG TV yet.

## Install

A Windows PC on the same Wi-Fi as the TV:

1. On the TV, install LG's **Developer Mode** app from the LG Content Store and sign in to it
   with a free LG developer account.
2. Run `IPTViewerInstaller.exe` from the newest
   [`tv-v…` release](https://github.com/ikverse/IPTViewer/releases?q=tv-v), choose **LG TV** and
   follow its steps. The same installer serves Samsung TVs.

Step by step: [Install on an LG TV](../docs/install-on-lg-tv.md). LG's developer mode runs
out and has to be extended now and then; the installer does that too.

## On LG

- Arrows, OK and Back on the remote; holding OK on a poster opens its small menu. The Magic
  Remote's pointer is not used.
- No Export or Import of settings on a USB stick (LG does not allow it); an IPTViewer account
  keeps your lists and settings in step with your other devices.

## How it is built

- `platform/`: LG's TV parts (the video element as the player, the remote, the app's private
  storage for logins, the app's life).
- `app/main.ts`: the app's start; everything after it is the Samsung app
  ([`../samsung/app/start.ts`](../samsung/app/start.ts), `../samsung/ui`, `../samsung/core-wasm`).
- `build/`: the LG check (Chromium 68, the 2020 LG TVs' web engine), the build and the `.ipk`
  packaging.

```
cd samsung && npm install      # once
cd ../lg
npm run package                # builds dist/ and dist/IPTViewer-LG.ipk
```

Releasing: [docs/lg-tv.md](../docs/lg-tv.md#how-to-release).
