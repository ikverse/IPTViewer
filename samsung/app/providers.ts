// The saved providers, as on the PC (pc/crates/app/src/providers.rs): each one's id, name,
// server address and last sync time, kept in the app's storage. Logins are never here: each
// provider's login is in the platform's login storage (Samsung's Key Manager on the TV),
// under the provider's id.

import type { SyncProvider } from "../contract/brain";
import type { LoginStore, Storage } from "../contract/platform";

export interface SavedProvider {
  /** "p1", "p2" …: made here, never from the login */
  id: string;
  name: string;
  server: string;
  /** Unix seconds of the last finished sync, null before the first */
  lastSynced: number | null;
  /** the username a provider from the IPTViewer account came with, before its password is
   *  typed here (a signed-in provider's username is in the login storage) */
  username?: string;
  /** Unix milliseconds of the last change the account syncs (0: none since it came) */
  at?: number;
}

const LIST_KEY = "providers";
const LAST_KEY = "lastProvider";

/** Ids are made here: "p" and digits. Anything else in storage is ignored. */
const validId = (id: unknown): id is string => typeof id === "string" && /^p\d+$/.test(id);

export class Providers {
  list: SavedProvider[] = [];
  /** providers removed or renamed (their old name), and when: the IPTViewer account removes
   *  them on the other devices too */
  removed: SyncProvider[] = [];

  constructor(private readonly storage: Storage) {}

  async load(): Promise<void> {
    const text = await this.storage.loadApp(LIST_KEY);
    let v: unknown = null;
    try {
      v = text ? JSON.parse(text) : null;
    } catch {
      v = null;
    }
    const raw = v && Array.isArray((v as { providers?: unknown }).providers) ? (v as { providers: unknown[] }).providers : [];
    this.list = [];
    for (const p of raw) {
      const o = p as Partial<SavedProvider>;
      if (!o || !validId(o.id) || this.get(o.id)) continue;
      this.list.push({
        id: o.id, name: String(o.name || ""), server: String(o.server || ""), lastSynced: typeof o.lastSynced === "number" ? o.lastSynced : null,
        username: String(o.username || ""), at: typeof o.at === "number" ? o.at : 0,
      });
    }
    const gone = v && Array.isArray((v as { removed?: unknown }).removed) ? (v as { removed: SyncProvider[] }).removed : [];
    this.removed = gone.filter((r) => r && typeof r.name === "string" && typeof r.at === "number").map((r) => ({ name: r.name, server: "", username: "", at: r.at, removed: true }));
  }

  save(): Promise<void> {
    return this.storage.saveApp(LIST_KEY, JSON.stringify({ providers: this.list, removed: this.removed }));
  }

  /** A name no longer used here (removed, or renamed away from), for the account. */
  noteRemoved(name: string, at: number): void {
    name = name.trim();
    this.removed = this.removed.filter((r) => r.name !== name);
    this.removed.push({ name, server: "", username: "", at, removed: true });
  }

  /** The list as the IPTViewer account keeps it: name, address, username (the saved login's,
   *  else the one it came with) and password (the saved login's, 2026-12-20), and the
   *  removals. */
  async syncList(logins: LoginStore): Promise<SyncProvider[]> {
    const out = this.removed.filter((r) => !this.list.some((p) => p.name.trim() === r.name));
    for (const p of this.list) {
      const l = await logins.load(p.id).catch(() => undefined);
      out.push({ name: p.name.trim(), server: p.server, username: l ? l.username : p.username || "", password: l ? l.password : "", at: p.at || 0 });
    }
    return out;
  }

  get(id: string): SavedProvider | undefined {
    return this.list.filter((p) => p.id === id)[0];
  }

  /** An id no saved provider uses and nothing is stored under ("p1", "p2", …). */
  async newId(): Promise<string> {
    const stored = await this.storage.providers();
    for (let n = 1; ; n++) {
      const id = "p" + n;
      if (!this.get(id) && stored.indexOf(id) < 0) return id;
    }
  }

  async remove(id: string): Promise<void> {
    this.list = this.list.filter((p) => p.id !== id);
    await this.save();
    if ((await this.lastOpen()) === id) await this.storage.removeApp(LAST_KEY);
  }

  /** The provider open when the app was last used. */
  async lastOpen(): Promise<string | null> {
    const id = await this.storage.loadApp(LAST_KEY);
    return id && this.get(id) ? id : null;
  }

  setLastOpen(id: string): Promise<void> {
    return this.storage.saveApp(LAST_KEY, id);
  }
}
