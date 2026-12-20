// Saves what the brain says changed, through the platform's storage: the open provider's
// watch state (positions, My list, favourite channels, skip marks) under that provider, and
// the settings, shared by every provider, as an app-wide value. Writes of one kind happen in
// the order they were asked for, so an older save never lands after a newer one.

import type { Brain, SaveEvent } from "../contract/brain";
import type { Storage } from "../contract/platform";

/** The app-wide storage key of the shared settings. */
export const SETTINGS_KEY = "settings";
/** The app-wide storage key of Live TV › Matches' saved schedule (the same for every provider). */
export const MATCHES_KEY = "matches";

const decoder = new TextDecoder();

export function wireSaving(brain: Brain, storage: Storage, openProvider: () => string | null): void {
  let library: Promise<void> = Promise.resolve();
  let settings: Promise<void> = Promise.resolve();
  let matches: Promise<void> = Promise.resolve();
  const report = (what: string) => (e: unknown) => {
    // no login can be in these words: they are storage errors about watch state or settings
    console.warn("Saving " + what + " failed: " + (e && (e as Error).message ? (e as Error).message : String(e)));
  };

  brain.onSave((e: SaveEvent) => {
    // the brain writes both as JSON text
    const text = decoder.decode(e.bytes);
    if (e.what === "settings") {
      settings = settings.then(() => storage.saveApp(SETTINGS_KEY, text)).catch(report("the settings"));
      return;
    }
    if (e.what === "matches") {
      matches = matches.then(() => storage.saveApp(MATCHES_KEY, text)).catch(report("the match schedule"));
      return;
    }
    const id = openProvider();
    if (!id) return;
    library = library.then(() => storage.save(id, "watchState", text)).catch(report("the watch state"));
  });
}

/** Text saved by `wireSaving`, as the bytes the brain takes back. */
export function asBytes(text: string | undefined): Uint8Array | null {
  return text === undefined ? null : new TextEncoder().encode(text);
}
