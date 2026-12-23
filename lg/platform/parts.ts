// The LG TV's remote keys, app life, login storage and (absent) USB file.
// Untested on a TV so far: checked only in a PC browser.

import type { AppLife, AppLifeEvent, Login, LoginStore, Remote, RemoteKey, UsbFile } from "../../samsung/contract/platform";
import { fail } from "../../samsung/platform/common/errors";
import { KeyReader } from "../../samsung/platform/common/keys";
import { Listeners } from "../../samsung/platform/common/listeners";
import type { PalmSystem } from "./webos";

// ---- Remote ---------------------------------------------------------------------------------

/**
 * LG's key codes (webostv.developer.lge.com, "Remote control"). Every key reaches the app
 * without registering it. Back is 461, and reaches the app because appinfo.json sets
 * `disableBackHistoryAPI`.
 */
const CODES: { [code: number]: RemoteKey } = {
  37: "left", 38: "up", 39: "right", 40: "down", 13: "ok", 461: "back",
  415: "play", 19: "pause", 413: "stop", 412: "rewind", 417: "fastForward",
  33: "channelUp", 34: "channelDown",
  48: "0", 49: "1", 50: "2", 51: "3", 52: "4", 53: "5", 54: "6", 55: "7", 56: "8", 57: "9",
};

/** Keys some remotes and headphones send by name only. */
const NAMES: { [key: string]: RemoteKey } = {
  MediaPlayPause: "playPause", MediaTrackNext: "next", MediaTrackPrevious: "previous",
};

export function lgKey(e: KeyboardEvent): RemoteKey | null {
  if (CODES.hasOwnProperty(e.keyCode)) return CODES[e.keyCode];
  return e.key && NAMES.hasOwnProperty(e.key) ? NAMES[e.key] : null;
}

export function createLgRemote(): Remote {
  const reader = new KeyReader(lgKey);
  return {
    async register() {
      // Nothing to register on an LG TV.
    },
    on: (l) => reader.on(l),
  };
}

// ---- App life -------------------------------------------------------------------------------

export function createLgAppLife(palm: PalmSystem | undefined): AppLife {
  const listeners = new Listeners<AppLifeEvent>();
  let foreground = !document.hidden;
  document.addEventListener("visibilitychange", () => {
    const now = !document.hidden;
    if (now === foreground) return;
    foreground = now;
    listeners.emit({ type: now ? "foreground" : "background" });
  });
  return {
    on: (l) => listeners.on(l),
    exit() {
      try {
        window.close();
      } catch {
        // The TV keeps the app open; LG's own way back to the TV's home is tried next.
        try {
          if (palm && palm.platformBack) palm.platformBack();
        } catch {
          // Nothing more can be done.
        }
      }
    },
    keepScreenOn() {
      // LG TVs keep the screen saver off by themselves while a video plays.
    },
    isForeground: () => foreground,
  };
}

// ---- Login storage --------------------------------------------------------------------------

const PRIVATE_PREFIX = "iptviewer.login.";

function parseLogin(text: string | null | undefined): Login | undefined {
  if (!text) return undefined;
  try {
    const v = JSON.parse(text) as Login;
    return { server: String(v.server), username: String(v.username), password: String(v.password) };
  } catch {
    return undefined;
  }
}

/**
 * The app's private storage (localStorage, which only this app can open and which is removed
 * with the app). LG gives apps no secure key store as Samsung's Key Manager is.
 */
export function createLgLoginStore(): LoginStore {
  return {
    kind: "private",
    async save(provider, login) {
      try {
        localStorage.setItem(PRIVATE_PREFIX + provider, JSON.stringify({ server: login.server, username: login.username, password: login.password }));
      } catch {
        throw fail("storage", "The login could not be saved on this TV.");
      }
    },
    async load(provider) {
      return parseLogin(localStorage.getItem(PRIVATE_PREFIX + provider));
    },
    async remove(provider) {
      localStorage.removeItem(PRIVATE_PREFIX + provider);
    },
  };
}

// ---- USB file -------------------------------------------------------------------------------

/** LG does not let apps read or write a USB stick: Export and Import settings are left out. */
export function createLgUsbFile(): UsbFile {
  const no = () => fail("unavailable", "LG TVs do not let apps use a USB stick.");
  return {
    async available() {
      return false;
    },
    async readSettings() {
      throw no();
    },
    async writeSettings() {
      throw no();
    },
  };
}
