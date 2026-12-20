// The screens' Platform (ui/services.ts) over the TV platform (contract/platform.d.ts): the
// remote's keys, the internet signal, the app going to the background, the screen saver and
// closing the app.

import type { Platform as TvPlatform } from "../contract/platform";
import type { Platform } from "../ui/services.ts";
import type { Key } from "../ui/focus/keys.ts";

export interface ScreenPlatform extends Platform {
  /**
   * The provider could not be reached on the last refresh (true) or answered again (false).
   * The no-internet bar shows while the TV has no connection or this is true.
   */
  providerUnreachable(on: boolean): void;
  /** The name of the last key pressed (the diagnostics screen). */
  lastKey(): string;
}

export function screenPlatform(tv: TvPlatform): ScreenPlatform {
  const listeners: ((online: boolean) => void)[] = [];
  let unreachable = false;
  let last = "";
  const online = () => tv.network.online() && !unreachable;
  let shown = online();
  const tell = () => {
    const now = online();
    if (now === shown) return;
    shown = now;
    listeners.forEach((f) => f(now));
  };
  tv.network.onOnlineChange((on) => {
    // the connection is back: the next refresh will tell whether the provider answers
    if (on) unreachable = false;
    tell();
  });

  return {
    keys: {
      start(emit: (k: Key) => void) {
        tv.remote.on((e) => {
          last = e.key + (e.hold ? " (held)" : e.repeat ? " (repeat)" : "");
          emit(e.key === "ok" && e.hold ? "hold" : (e.key as Key));
        });
      },
    },
    onOnlineChange(fn) {
      listeners.push(fn);
      return () => {
        const i = listeners.indexOf(fn);
        if (i >= 0) listeners.splice(i, 1);
      };
    },
    online,
    onBackground(fn) {
      tv.life.on((e) => fn(e.type === "background"));
    },
    screenSaver(on) {
      tv.life.keepScreenOn(!on);
    },
    exit() {
      tv.life.exit();
    },
    providerUnreachable(on) {
      unreachable = on;
      tell();
    },
    lastKey: () => last,
  };
}
