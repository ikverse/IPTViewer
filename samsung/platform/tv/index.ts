// The platform on a Samsung TV: AVPlay, IndexedDB, fetch, the remote, Key Manager or private
// storage for logins, the TV's app life and screen saver, and a USB stick for the settings file.
// The page must load $WEBAPIS/webapis/webapis.js before this runs (build/build.mjs puts it in
// index.html).

import type { Platform } from "../../contract/platform";
import { createFetchNetwork } from "../common/network-fetch";
import { createIdbStorage } from "../common/storage-idb";
import { createTvAppLife, createTvLoginStore, createTvRemote, createTvUsbFile } from "./parts";
import { createTvPlayer } from "./player";
import { samsungApis } from "./samsung";

/** True when this page runs on a Samsung TV (Samsung's player is there). */
export function isSamsungTv(): boolean {
  const { webapis } = samsungApis();
  return !!(webapis && webapis.avplay);
}

export function createTvPlatform(): Platform {
  const { webapis, tizen } = samsungApis();
  if (!webapis || !webapis.avplay) throw new Error("Samsung's TV functions are missing: this is not a Samsung TV.");
  return {
    kind: "tv",
    player: createTvPlayer(webapis.avplay),
    storage: createIdbStorage(),
    network: createFetchNetwork(),
    remote: createTvRemote(tizen),
    login: createTvLoginStore(tizen && tizen.keymanager),
    life: createTvAppLife(tizen, webapis.appcommon),
    usb: createTvUsbFile(tizen && tizen.filesystem),
  };
}
