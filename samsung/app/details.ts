// Missing years, countries, languages and genres, looked up by name on Wikidata, and IMDb's
// ratings, in the background, as the PC does it (pc/crates/app/src/details.rs). The brain says
// what to ask, reads the answers and fills the catalogue in when it is loaded or refreshed, so
// the screens never change while they are being used; this asks and saves.
//
// 100 titles a question, one question at a time, 5 seconds apart, saved after each one (per
// provider, in the app's storage). Nothing is asked while a stream plays or the TV has no
// connection; after a failure it waits 10 minutes. IMDb's ratings file is read in small pieces
// and never kept, once every title was asked about and then once a week.

import type { Brain } from "../contract/brain";
import type { Platform as TvPlatform } from "../contract/platform";
import { app } from "../ui/app.ts";
import { nowSecs, type Account } from "./account";

const PAUSE_MS = 5000;
const RETRY_MS = 600000;
const ASK_MS = 70000;
const RATINGS_MS = 180000;
/** A piece of the ratings file: a few milliseconds of the brain's time. */
const PIECE = 65536;

export class Details {
  /** the catalogue everything was asked about */
  private done: unknown = null;

  /** `test`: a made-up server instead of the real services, without their waiting times. */
  constructor(private readonly core: Brain, private readonly tv: TvPlatform, private readonly account: Account, private readonly test: string | null) {}

  /** Runs for as long as the app does. */
  async start(): Promise<void> {
    let wait = this.pause();
    for (;;) {
      await sleep(wait);
      wait = this.pause();
      if (this.busy() || !this.account.current || !this.account.summary || this.account.summary === this.done) continue;
      try {
        await this.step(this.account.current);
      } catch {
        wait = this.test ? 200 : RETRY_MS;
      }
    }
  }

  private pause(): number {
    return this.test ? 20 : PAUSE_MS;
  }

  private busy(): boolean {
    return (!!app.cur && app.cur.name === "player") || !this.tv.network.online();
  }

  /** One question, or the ratings when no question is left. */
  private async step(id: string): Promise<void> {
    const catalogue = this.account.summary;
    const q = await this.core.detailsNext(nowSecs());
    if (id !== this.account.current) return;
    if (!q) {
      if (await this.ratings(id)) this.done = catalogue;
      return;
    }
    const a = await this.tv.network.send("POST", this.test ? this.test + "/sparql" : q.url, "query=" + encodeURIComponent(q.query), {
      timeoutMs: ASK_MS,
      headers: { "Content-Type": "application/x-www-form-urlencoded", Accept: "application/sparql-results+json" },
    });
    if (id !== this.account.current) return;
    if (a.status !== 200 || !(await this.core.detailsFromAnswer(a.body, nowSecs()))) {
      if (id === this.account.current) throw new Error("no answer");
      return;
    }
    await this.save(id);
  }

  /** Reads IMDb's file when it is due. False when a stream started: again after it. */
  private async ratings(id: string): Promise<boolean> {
    const url = await this.core.ratingsWanted(nowSecs());
    if (!url) return true;
    const file = await this.tv.network.getBytes(this.test ? this.test + "/ratings.tsv.gz" : url, { timeoutMs: RATINGS_MS });
    for (let i = 0; i < file.length; i += PIECE) {
      if (this.busy() || id !== this.account.current) return false;
      await this.core.readRatings(file.slice(i, i + PIECE));
    }
    if (id !== this.account.current) return false;
    await this.core.endRatings(nowSecs());
    await this.save(id);
    return true;
  }

  private async save(id: string): Promise<void> {
    const text = await this.core.detailsText();
    if (id === this.account.current) await this.tv.storage.saveApp(detailsKey(id), text).catch(() => undefined);
  }

  /** A provider was removed: what was looked up for it goes too. */
  forget(id: string): Promise<void> {
    return this.tv.storage.removeApp(detailsKey(id)).catch(() => undefined);
  }
}

/** Where a provider's lookups are kept (account.ts gives them to the brain on opening). */
export const detailsKey = (id: string): string => "details." + id;

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
