// Posters for titles the provider sends none for: the provider first, then TVmaze, then
// Wikipedia, with no keys. The brain says which addresses to ask and reads each answer; this
// asks them one at a time, at least half a second apart per service, and takes pictures only
// from the hosts the brain allows. No frame grabs on the TV (AVPlay cannot save frames).
//
// Found posters are kept per provider in the app's storage, under the title's kind and name
// (a title's id can change at the next sync; its name does not). Nothing is asked while a
// stream plays or the TV has no connection.

import type { Brain, PosterStep } from "../contract/brain";
import type { Platform as TvPlatform } from "../contract/platform";
import { app } from "../ui/app.ts";
import type { Account } from "./account";

const GAP_MS = 500;
const ASK_MS = 10000;
/** At most this many titles wait; older wishes go when new tiles come into view. */
const QUEUE_MAX = 120;
const SAVE_AFTER_MS = 3000;

interface Wish { id: string; key: string; }

export class Posters {
  /** found pictures of the open provider, by kind and name */
  private found: { [key: string]: string } = {};
  /** asked this session and nothing found, or already waiting */
  private seen: { [key: string]: boolean } = {};
  private queue: Wish[] = [];
  private running = false;
  private lastAsk: { [service: string]: number } = {};
  private provider: string | null = null;
  private loading: Promise<void> = Promise.resolve();
  private saveTimer = 0;
  private listeners: ((id: string, url: string) => void)[] = [];
  private catalogue: unknown = null;

  constructor(private readonly core: Brain, private readonly tv: TvPlatform, private readonly account: Account) {}

  onFound(fn: (id: string, url: string) => void): void {
    this.listeners.push(fn);
  }

  private static key(kind: string, title: string): string {
    return kind + "|" + title;
  }

  /** Follow the open provider: its saved posters are read, the queue of the last one goes. */
  private follow(): void {
    // after a sync the ids change: wishes still waiting are dropped (the tiles ask again)
    if (this.account.summary !== this.catalogue) {
      this.catalogue = this.account.summary;
      this.queue = [];
      this.seen = {};
    }
    const id = this.account.current;
    if (id === this.provider) return;
    this.provider = id;
    this.found = {};
    this.seen = {};
    this.queue = [];
    if (!id) return;
    this.loading = this.tv.storage.loadApp("posters." + id).then((text) => {
      if (this.provider !== id || !text) return;
      try {
        const v = JSON.parse(text);
        if (v && typeof v === "object") this.found = v;
      } catch {
        // a broken list is started again
      }
    }, () => undefined);
  }

  /** The poster to show for a title: the provider's, else one found before, else none (and
   *  the title joins the queue). */
  pick(id: string, kind: string, title: string, provider: string): string | undefined {
    if (provider) return provider;
    this.follow();
    const key = Posters.key(kind, title);
    const known = this.found[key];
    if (known) return known;
    if (!this.seen[key]) {
      this.seen[key] = true;
      this.queue.push({ id, key });
      if (this.queue.length > QUEUE_MAX) this.queue.shift();
      this.run();
    }
    return undefined;
  }

  private run(): void {
    if (this.running) return;
    this.running = true;
    const next = async (): Promise<void> => {
      await this.loading;
      while (this.queue.length) {
        // nothing is asked while a stream plays or the TV has no connection
        if ((app.cur && app.cur.name === "player") || !this.tv.network.online()) {
          await sleep(5000);
          continue;
        }
        const w = this.queue.pop()!; // the newest wish: the tiles in view now
        const provider = this.provider;
        const url = await this.lookup(w.id).catch(() => null);
        if (provider !== this.provider) continue;
        if (url) {
          this.found[w.key] = url;
          this.listeners.forEach((f) => f(w.id, url));
          this.saveSoon();
        }
      }
    };
    next().then(() => (this.running = false), () => (this.running = false));
  }

  private async lookup(id: string): Promise<string | null> {
    const how = await this.core.posterLookup(id);
    if (!how) return null;
    for (const step of how.steps) {
      await this.wait(step);
      let text: string;
      try {
        text = await this.tv.network.getText(step.url, { timeoutMs: ASK_MS });
      } catch {
        continue;
      }
      const url = await this.core.posterFromAnswer(id, step.service, text);
      if (url && how.pictureHosts.some((h) => url.indexOf(h) === 0)) return url;
    }
    return null;
  }

  /** At least half a second between two questions to one service. */
  private async wait(step: PosterStep): Promise<void> {
    const since = Date.now() - (this.lastAsk[step.service] || 0);
    if (since < GAP_MS) await sleep(GAP_MS - since);
    this.lastAsk[step.service] = Date.now();
  }

  private saveSoon(): void {
    clearTimeout(this.saveTimer);
    const id = this.provider;
    this.saveTimer = window.setTimeout(() => {
      if (id && id === this.provider) this.tv.storage.saveApp("posters." + id, JSON.stringify(this.found)).catch(() => undefined);
    }, SAVE_AFTER_MS);
  }

  /** A provider was removed: its posters go too. */
  forget(id: string): Promise<void> {
    return this.tv.storage.removeApp("posters." + id).catch(() => undefined);
  }
}

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
