// The PC stand-ins for login storage, app life and the USB file.

import type { AppLife, AppLifeEvent, Login, LoginStore, ProviderId, UsbFile } from "../../contract/platform";
import { fail } from "../common/errors";
import { Listeners } from "../common/listeners";

const SETTINGS_FILE = "IPTViewer-settings.json";

/** Logins in the browser's localStorage. For made-up test logins only, never a real one. */
export function createPcLoginStore(): LoginStore {
  const keyOf = (p: ProviderId) => "iptviewer.login." + p;
  return {
    kind: "browser",
    async save(provider, login) {
      localStorage.setItem(keyOf(provider), JSON.stringify({ server: login.server, username: login.username, password: login.password }));
    },
    async load(provider) {
      const text = localStorage.getItem(keyOf(provider));
      if (!text) return undefined;
      try {
        const v = JSON.parse(text) as Login;
        return { server: String(v.server), username: String(v.username), password: String(v.password) };
      } catch {
        return undefined;
      }
    },
    async remove(provider) {
      localStorage.removeItem(keyOf(provider));
    },
  };
}

/**
 * App life from the page's visibility. `exit()` cannot close a browser tab, so it sends the
 * page event "iptviewer-exit" instead. `keepScreenOn` has nothing to do on a PC; it shows its
 * state as `data-keep-screen-on` on the page's root element, for checks.
 */
export function createPcAppLife(): AppLife {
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
      window.dispatchEvent(new Event("iptviewer-exit"));
    },
    keepScreenOn(on) {
      document.documentElement.setAttribute("data-keep-screen-on", on ? "1" : "0");
    },
    isForeground: () => foreground,
  };
}

/** The settings file through the browser: a file picker to import, a download to export. */
export function createPcUsbFile(): UsbFile {
  return {
    async available() {
      return true;
    },
    readSettings() {
      return new Promise<string>((resolve, reject) => {
        const input = document.createElement("input");
        input.type = "file";
        input.accept = ".json,application/json";
        input.style.display = "none";
        const done = () => input.remove();
        input.addEventListener("change", () => {
          const file = input.files && input.files[0];
          done();
          if (!file) {
            reject(fail("unavailable", `No ${SETTINGS_FILE} was chosen.`));
            return;
          }
          const reader = new FileReader();
          reader.onload = () => resolve(String(reader.result));
          reader.onerror = () => reject(fail("unavailable", `Could not read ${SETTINGS_FILE}.`));
          reader.readAsText(file);
        });
        // Newer browsers say when the picker is closed without a choice.
        input.addEventListener("cancel", () => {
          done();
          reject(fail("unavailable", `No ${SETTINGS_FILE} was chosen.`));
        });
        document.body.appendChild(input);
        input.click();
      });
    },
    async writeSettings(text) {
      const url = URL.createObjectURL(new Blob([text], { type: "application/json" }));
      const a = document.createElement("a");
      a.href = url;
      a.download = SETTINGS_FILE;
      a.style.display = "none";
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 10000);
    },
  };
}
