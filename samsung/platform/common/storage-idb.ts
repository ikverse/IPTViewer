// The app's saved data in IndexedDB, per provider. The same code on the TV and in a PC browser.
// Database "iptviewer": store "provider" (key: provider id + key name), store "app" (app-wide values).

import type { ProviderId, Storage, StoreKey } from "../../contract/platform";
import { fail } from "./errors";

const DB_NAME = "iptviewer";
const SEP = "\n"; // never in a provider id or key name

function request<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(storageError(req.error));
  });
}

function storageError(e: DOMException | null): Error {
  if (e && e.name === "QuotaExceededError") return fail("storage", "The TV's storage for this app is full.");
  return fail("storage", "Could not read or save the app's data on this device.");
}

export function createIdbStorage(dbName: string = DB_NAME): Storage {
  let dbPromise: Promise<IDBDatabase> | undefined;

  function db(): Promise<IDBDatabase> {
    if (!dbPromise) {
      dbPromise = new Promise((resolve, reject) => {
        let open: IDBOpenDBRequest;
        try {
          open = indexedDB.open(dbName, 1);
        } catch {
          reject(fail("storage", "Saving data is not allowed on this device."));
          return;
        }
        open.onupgradeneeded = () => {
          const d = open.result;
          if (!d.objectStoreNames.contains("provider")) d.createObjectStore("provider");
          if (!d.objectStoreNames.contains("app")) d.createObjectStore("app");
        };
        open.onsuccess = () => resolve(open.result);
        open.onerror = () => {
          dbPromise = undefined;
          reject(storageError(open.error));
        };
      });
    }
    return dbPromise;
  }

  async function run<T>(store: "provider" | "app", mode: IDBTransactionMode, fn: (s: IDBObjectStore) => IDBRequest<T>): Promise<T> {
    const d = await db();
    const tx = d.transaction(store, mode);
    const result = await request(fn(tx.objectStore(store)));
    if (mode === "readwrite") {
      await new Promise<void>((resolve, reject) => {
        tx.oncomplete = () => resolve();
        tx.onerror = () => reject(storageError(tx.error));
        tx.onabort = () => reject(storageError(tx.error));
      });
    }
    return result;
  }

  const keyOf = (provider: ProviderId, key: StoreKey) => provider + SEP + key;

  const storage = {
    async save(provider: ProviderId, key: StoreKey, value: Uint8Array | string): Promise<void> {
      await run("provider", "readwrite", (s) => s.put(value, keyOf(provider, key)));
    },
    async load(provider: ProviderId, key: StoreKey): Promise<Uint8Array | string | undefined> {
      const v = await run<unknown>("provider", "readonly", (s) => s.get(keyOf(provider, key)));
      if (v === undefined || v === null) return undefined;
      if (key === "catalogue") return v instanceof Uint8Array ? v : new Uint8Array(v as ArrayBuffer);
      return String(v);
    },
    async remove(provider: ProviderId, key: StoreKey): Promise<void> {
      await run("provider", "readwrite", (s) => s.delete(keyOf(provider, key)));
    },
    async providers(): Promise<ProviderId[]> {
      const keys = await run("provider", "readonly", (s) => s.getAllKeys());
      const ids = new Set<string>();
      for (const k of keys) ids.add(String(k).split(SEP)[0]);
      return Array.from(ids);
    },
    async removeProvider(provider: ProviderId): Promise<void> {
      const range = IDBKeyRange.bound(provider + SEP, provider + SEP + "￿");
      await run("provider", "readwrite", (s) => s.delete(range));
    },
    async saveApp(key: string, value: string): Promise<void> {
      await run("app", "readwrite", (s) => s.put(value, key));
    },
    async loadApp(key: string): Promise<string | undefined> {
      const v = await run<unknown>("app", "readonly", (s) => s.get(key));
      return v === undefined || v === null ? undefined : String(v);
    },
    async removeApp(key: string): Promise<void> {
      await run("app", "readwrite", (s) => s.delete(key));
    },
  };
  return storage as Storage;
}
