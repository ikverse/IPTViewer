// The TV's remote keys, app life, login storage and USB file.
// Untested on a TV so far: checked only against fake Samsung objects in a PC browser.

import type { AppLife, AppLifeEvent, Login, LoginStore, LoginStoreKind, ProviderId, Remote, RemoteKey, UsbFile } from "../../contract/platform";
import { fail } from "../common/errors";
import { KeyReader } from "../common/keys";
import { Listeners } from "../common/listeners";
import type { AppCommon, FileSystemManager, FileSystemStorage, KeyManager, Tizen } from "./samsung";

// ---- Remote ---------------------------------------------------------------------------------

/** Keys that reach the app only after registering them. Arrows, OK and Back always do. */
const REGISTERED: Array<[string, RemoteKey]> = [
  ["MediaPlayPause", "playPause"], ["MediaPlay", "play"], ["MediaPause", "pause"], ["MediaStop", "stop"],
  ["MediaRewind", "rewind"], ["MediaFastForward", "fastForward"],
  ["ChannelUp", "channelUp"], ["ChannelDown", "channelDown"],
  // headphones' and the remote's track buttons (not in the mockup)
  ["MediaTrackNext", "next"], ["MediaTrackPrevious", "previous"],
  ["0", "0"], ["1", "1"], ["2", "2"], ["3", "3"], ["4", "4"], ["5", "5"], ["6", "6"], ["7", "7"], ["8", "8"], ["9", "9"],
];

/** Samsung's usual key codes, used until the TV reports its own through getKey(). */
const DEFAULT_CODES: { [code: number]: RemoteKey } = {
  37: "left", 38: "up", 39: "right", 40: "down", 13: "ok", 10009: "back",
  10252: "playPause", 415: "play", 19: "pause", 413: "stop", 412: "rewind", 417: "fastForward",
  427: "channelUp", 428: "channelDown", 10233: "next", 10232: "previous",
  48: "0", 49: "1", 50: "2", 51: "3", 52: "4", 53: "5", 54: "6", 55: "7", 56: "8", 57: "9",
};

export function createTvRemote(tizen: Tizen | undefined): Remote {
  const codes: { [code: number]: RemoteKey } = { ...DEFAULT_CODES };
  const reader = new KeyReader((e) => {
    const k = codes[e.keyCode];
    return k === undefined ? null : k;
  });
  return {
    register() {
      return new Promise<void>((resolve) => {
        if (!tizen || !tizen.tvinputdevice) return resolve();
        const input = tizen.tvinputdevice;
        for (const [name, key] of REGISTERED) {
          try {
            const k = input.getKey(name);
            if (k) codes[k.code] = key;
          } catch {
            // This TV has no such key; the default code stays.
          }
        }
        // A key the TV does not know fails the whole batch on some models, so fall back to one by one.
        const names = REGISTERED.map(([n]) => n);
        const oneByOne = () => {
          for (const n of names) {
            try {
              input.registerKeyBatch([n]);
            } catch {
              // skipped: not on this TV
            }
          }
          resolve();
        };
        try {
          input.registerKeyBatch(names, () => resolve(), oneByOne);
        } catch {
          oneByOne();
        }
      });
    },
    on: (l) => reader.on(l),
  };
}

// ---- App life -------------------------------------------------------------------------------

export function createTvAppLife(tizen: Tizen | undefined, appcommon: AppCommon | undefined): AppLife {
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
        if (tizen) tizen.application.getCurrentApplication().exit();
      } catch {
        // Nothing more can be done; the TV keeps the app open.
      }
    },
    keepScreenOn(on) {
      if (!appcommon) return;
      const s = appcommon.AppCommonScreenSaverState;
      try {
        appcommon.setScreenSaver(on ? s.SCREEN_SAVER_OFF : s.SCREEN_SAVER_ON, () => undefined, () => undefined);
      } catch {
        // The screen saver stays as the TV has it.
      }
    },
    isForeground: () => foreground,
  };
}

// ---- Login storage --------------------------------------------------------------------------

const PRIVATE_PREFIX = "iptviewer.login.";
const SECURE_BROKEN = "iptviewer.keymanager-unusable";

/** Key Manager names allow letters, digits and a few signs; provider ids are made safe here. */
function aliasOf(provider: ProviderId): string {
  return "iptviewer_login_" + provider.replace(/[^A-Za-z0-9_]/g, (c) => "_" + c.charCodeAt(0).toString(16));
}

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
 * Samsung's Key Manager when this TV allows it; otherwise the app's private storage
 * (localStorage, which only this app can open and which is removed with the app).
 * If the Key Manager ever refuses a save, this TV switches to private storage for good.
 */
export function createTvLoginStore(keymanager: KeyManager | undefined): LoginStore {
  const secureUsable = () => !!keymanager && localStorage.getItem(SECURE_BROKEN) !== "1";
  const toJson = (l: Login) => JSON.stringify({ server: l.server, username: l.username, password: l.password });

  const removeSecure = (provider: ProviderId) => {
    try {
      if (keymanager) keymanager.removeData({ name: aliasOf(provider) });
    } catch {
      // Not saved there.
    }
  };

  return {
    get kind(): LoginStoreKind {
      return secureUsable() ? "secure" : "private";
    },
    save(provider, login) {
      const json = toJson(login);
      if (!secureUsable()) {
        localStorage.setItem(PRIVATE_PREFIX + provider, json);
        return Promise.resolve();
      }
      return new Promise<void>((resolve, reject) => {
        removeSecure(provider); // saving over an existing name fails
        const toPrivate = () => {
          try {
            localStorage.setItem(SECURE_BROKEN, "1");
            localStorage.setItem(PRIVATE_PREFIX + provider, json);
            resolve();
          } catch {
            reject(fail("storage", "The login could not be saved on this TV."));
          }
        };
        try {
          keymanager!.saveData(aliasOf(provider), json, null, () => {
            localStorage.removeItem(PRIVATE_PREFIX + provider);
            resolve();
          }, toPrivate);
        } catch {
          toPrivate();
        }
      });
    },
    async load(provider) {
      if (keymanager) {
        try {
          const found = parseLogin(keymanager.getData({ name: aliasOf(provider) }, null));
          if (found) return found;
        } catch {
          // Not saved there; try private storage.
        }
      }
      return parseLogin(localStorage.getItem(PRIVATE_PREFIX + provider));
    },
    async remove(provider) {
      removeSecure(provider);
      localStorage.removeItem(PRIVATE_PREFIX + provider);
    },
  };
}

// ---- USB file -------------------------------------------------------------------------------

const SETTINGS_FILE = "IPTViewer-settings.json";

/**
 * IPTViewer-settings.json at the top of a USB stick, through Tizen's Filesystem API (the
 * new file functions from Tizen 5.0 on, present on every 2020+ TV). The stick is looked up
 * each time (the TV names it, for example "removable_sda1"); with several sticks the first
 * one that has the file is read, and the first one is written.
 */
export function createTvUsbFile(fs: FileSystemManager | undefined): UsbFile {
  function sticks(): Promise<FileSystemStorage[]> {
    return new Promise((resolve) => {
      if (!fs) return resolve([]);
      try {
        fs.listStorages(
          (all) => resolve(all.filter((s) => s.type === "EXTERNAL" && s.state === "MOUNTED")),
          () => resolve([]),
        );
      } catch {
        resolve([]);
      }
    });
  }
  const pathOn = (s: FileSystemStorage) => s.label + "/" + SETTINGS_FILE;
  const noStick = () => fail("unavailable", "No USB stick was found. Plug one into the TV and try again.");

  return {
    async available() {
      return (await sticks()).length > 0;
    },
    async readSettings() {
      const list = await sticks();
      if (!list.length) throw noStick();
      for (const s of list) {
        let exists = false;
        try {
          exists = fs!.pathExists(pathOn(s));
        } catch {
          exists = false;
        }
        if (!exists) continue;
        try {
          const h = fs!.openFile(pathOn(s), "r");
          try {
            return h.readString();
          } finally {
            h.close();
          }
        } catch {
          throw fail("unavailable", `${SETTINGS_FILE} on the USB stick could not be read.`);
        }
      }
      throw fail("unavailable", `There is no ${SETTINGS_FILE} on the USB stick.`);
    },
    async writeSettings(text) {
      const list = await sticks();
      if (!list.length) throw noStick();
      try {
        const h = fs!.openFile(pathOn(list[0]), "w");
        try {
          h.writeString(text);
        } finally {
          h.close();
        }
      } catch {
        throw fail("unavailable", `${SETTINGS_FILE} could not be written to the USB stick.`);
      }
    },
  };
}
