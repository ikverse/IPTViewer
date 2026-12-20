// The platform for a PC browser: stand-ins for every TV part, so the screens run without a TV.
//
//   const platform = createPcPlatform();                                  // real network
//   const platform = createPcPlatform({ recordedAnswers: "/fixtures/" }); // recorded answers
//
// With `recordedAnswers`, every Xtream request (player_api.php) is answered from the made-up
// recorded files in core/tests/fixtures, served at that address: no action gives account.json,
// action=get_series_info gives series_info.json, any other action gives <action>.json.
// The login in the request is ignored. Other addresses (posters) go to the network as usual.
//
// Keyboard as the remote: arrows; Enter = OK (held for 550 ms = holding OK); Escape or
// Backspace = Back; Space = Play/Pause; S = Stop; comma / full stop = Rewind / Fast-forward;
// Page Up / Page Down = CH+ / CH−; 0–9 = number keys; the keyboard's media keys where present.

import type { Platform, RemoteKey } from "../../contract/platform";
import { KeyReader } from "../common/keys";
import { createFetchNetwork } from "../common/network-fetch";
import { createIdbStorage } from "../common/storage-idb";
import { createPcPlayer } from "./player";
import { createPcAppLife, createPcLoginStore, createPcUsbFile } from "./parts";

export interface PcPlatformOptions {
  /** Address of the folder with core/tests/fixtures' files, to answer Xtream requests from. */
  readonly recordedAnswers?: string;
  /** IndexedDB database name (tests use their own). Default "iptviewer". */
  readonly dbName?: string;
}

const PC_KEYS: { [key: string]: RemoteKey } = {
  ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right",
  Enter: "ok", Escape: "back", Backspace: "back",
  " ": "playPause", s: "stop", S: "stop", ",": "rewind", ".": "fastForward",
  PageUp: "channelUp", PageDown: "channelDown",
  MediaPlayPause: "playPause", MediaPlay: "play", MediaPause: "pause", MediaStop: "stop",
  MediaRewind: "rewind", MediaFastForward: "fastForward", MediaTrackNext: "next", MediaTrackPrevious: "previous",
  "0": "0", "1": "1", "2": "2", "3": "3", "4": "4", "5": "5", "6": "6", "7": "7", "8": "8", "9": "9",
};

export function pcKey(e: KeyboardEvent): RemoteKey | null {
  if (e.ctrlKey || e.altKey || e.metaKey) return null;
  return PC_KEYS.hasOwnProperty(e.key) ? PC_KEYS[e.key] : null;
}

export function recordedAnswer(base: string, url: string): string {
  if (!/player_api\.php/.test(url)) return url;
  const m = /[?&]action=([a-z_]+)/.exec(url);
  const action = m ? m[1] : "";
  const file = !action ? "account" : action === "get_series_info" ? "series_info" : action;
  return base.replace(/\/?$/, "/") + file + ".json";
}

export function createPcPlatform(options: PcPlatformOptions = {}): Platform {
  const recorded = options.recordedAnswers;
  const keys = new KeyReader(pcKey);
  return {
    kind: "pc",
    player: createPcPlayer(),
    storage: createIdbStorage(options.dbName),
    network: createFetchNetwork(recorded ? (u) => recordedAnswer(recorded, u) : undefined),
    remote: {
      async register() {
        // Nothing to register on a PC: the keyboard always reaches the page.
      },
      on: (l) => keys.on(l),
    },
    login: createPcLoginStore(),
    life: createPcAppLife(),
    usb: createPcUsbFile(),
  };
}
