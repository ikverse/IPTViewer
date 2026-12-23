// The platform on an LG TV (webOS): the page's video element played by the TV's hardware,
// IndexedDB, fetch, the remote, the app's private storage for logins and the TV's app life.
// The shared parts (network, storage, key reading, track names) are the Samsung app's own.

import type { Platform } from "../../samsung/contract/platform";
import { createFetchNetwork } from "../../samsung/platform/common/network-fetch";
import { createIdbStorage } from "../../samsung/platform/common/storage-idb";
import { createLgAppLife, createLgLoginStore, createLgRemote, createLgUsbFile } from "./parts";
import { createLgPlayer } from "./player";
import { palmSystem } from "./webos";

/** True when this page runs on an LG TV: LG's object is there, or the browser says webOS. */
export function isLgTv(): boolean {
  return !!palmSystem() || /Web0S|webOS/i.test(navigator.userAgent);
}

export function createLgPlatform(): Platform {
  return {
    kind: "tv",
    player: createLgPlayer(),
    storage: createIdbStorage(),
    network: createFetchNetwork(),
    remote: createLgRemote(),
    login: createLgLoginStore(),
    life: createLgAppLife(palmSystem()),
    usb: createLgUsbFile(),
  };
}
