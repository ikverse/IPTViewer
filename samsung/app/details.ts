// Missing years, countries, languages and genres, and IMDb's ratings, in the background, as
// the PC does it (pc/crates/app/src/details.rs). Two files with the details of every movie and
// series known to free sources are packed inside the app (titles/) and looked through by the
// brain. Only about titles the provider added after they were made are Wikidata and TVmaze
// asked, by name. IMDb's ratings file is downloaded from IMDb and not kept. What was found is
// kept once for all providers (in the app's storage).
//
// The files are read in small pieces, so the brain stays free for the screens. Nothing is
// read, asked or downloaded while a stream plays or the TV has no connection; after a failure
// it waits 10 minutes, then longer. The IMDb badges appear on the tiles as they are; the rest
// goes into the lists when another screen is opened (`app.newDetails`), so no list moves.

import type { Brain, DetailsQuestion } from "../contract/brain";
import type { Platform as TvPlatform } from "../contract/platform";
import { app } from "../ui/app.ts";
import { lateBadges } from "../ui/components/tiles.ts";
import { nowSecs, type Account } from "./account";

/** After the app opened or a catalogue arrived: Home first. */
const FIRST_MS = 5000;
const RETRY_MS = 600000;
const RETRY_MOST_MS = 6 * 3600000;
const LOOK_AGAIN_MS = 3600000;
const ASK_MS = 90000;
/** a slow line may need long for IMDb's file */
const FILE_MS = 1800000;
/** A piece of a file: a few milliseconds of the brain's time. */
const PIECE = 16384;

/** The packed files, beside the page. */
const PACKED = "titles/";

/** What the device knows, for all its providers (account.ts gives it to the brain). */
export const DETAILS_KEY = "details";

export class Details {
  private doing: "" | "reading" | "failed" = "";
  /** the packed files.json; "" when this build has none: nothing is looked up */
  private list = "";
  private running = false;
  private listeners: (() => void)[] = [];

  /** `test`: the address of a made-up `files.json` instead of the packed one, with the files,
   *  IMDb's and the services beside it, and no waiting. */
  constructor(private readonly core: Brain, private readonly tv: TvPlatform, private readonly account: Account, private readonly test: string | null) {}

  /** Settings › About: the words for the details and for the ratings (null: not looked up here). */
  lines(): Promise<[string, string] | null> {
    if (!this.running || !this.account.summary) return Promise.resolve(null);
    return this.core.detailsLines(this.doing);
  }

  /** Told when `lines` changed. */
  onLines(fn: () => void): void {
    this.listeners.push(fn);
  }

  private set(doing: "" | "reading" | "failed"): void {
    this.doing = doing;
    this.listeners.forEach((f) => f());
  }

  /** Runs for as long as the app does. */
  async start(): Promise<void> {
    const first = this.test ? 200 : RETRY_MS;
    while (!this.list) {
      try {
        this.list = new TextDecoder().decode(await own(this.beside("files.json")));
        this.running = true;
      } catch {
        if (!this.test) return;
        this.running = true;
        this.set("failed");
        await sleep(first);
      }
    }
    let retry = first, next = 0;
    let seen: unknown = null;
    for (;;) {
      await sleep(this.test ? 50 : 1000);
      const catalogue = this.account.summary;
      if (!catalogue || !this.account.current) continue;
      if (catalogue !== seen) {
        seen = catalogue;
        next = this.test ? 0 : Date.now() + FIRST_MS;
      }
      if (Date.now() < next || this.busy()) continue;
      try {
        // more may be due at once: the questions come after the first look through the files
        while (await this.core.detailsDue(this.list, nowSecs(), true)) {
          if (this.account.summary !== catalogue || this.busy()) break;
          await this.read();
        }
        retry = first;
        next = this.busy() ? 0 : Date.now() + LOOK_AGAIN_MS;
      } catch (e) {
        console.warn("Details: " + (e && (e as Error).message));
        await this.core.detailsStop().catch(() => undefined);
        this.set("failed");
        next = Date.now() + retry;
        retry = Math.min(retry * 2, RETRY_MOST_MS);
      }
    }
  }

  private playing(): boolean {
    return !!app.cur && app.cur.name === "player";
  }

  private busy(): boolean {
    return this.playing() || !this.tv.network.online();
  }

  private beside(name: string): string {
    return this.test ? this.test.replace(/[^/]*$/, name) : PACKED + name;
  }

  /** Reads what is due and takes it in. */
  private async read(): Promise<void> {
    this.set("reading");
    const plan = await this.core.detailsBegin(this.list, nowSecs(), true);
    for (const name of plan.files) await this.give(name, await own(this.beside(name + ".gz")));
    for (let q = await this.core.detailsQuestion(); q; q = await this.core.detailsQuestion()) {
      if (!this.test) await sleep(q.pause * 1000);
      while (this.busy()) await sleep(1000);
      await this.core.detailsAnswer(await this.ask(q));
    }
    if (plan.ratings) {
      try {
        await this.give("ratings", await this.download(this.test ? this.beside("ratings.tsv.gz") : plan.ratings));
      } catch (e) {
        // the details are taken in without the ratings, which are tried again
        console.warn("IMDb's ratings: " + (e && (e as Error).message));
      }
    }
    const changed = await this.core.detailsEnd(nowSecs());
    await this.tv.storage.saveApp(DETAILS_KEY, await this.core.detailsText()).catch(() => undefined);
    this.set("");
    if (!changed) return;
    lateBadges();
    app.newDetails(() => this.core.detailsFill());
  }

  private async give(name: string, bytes: Uint8Array): Promise<void> {
    await this.core.detailsOpen(name);
    for (let i = 0; i < bytes.length; i += PIECE) {
      while (this.playing()) await sleep(1000);
      await this.core.readPiece(bytes.slice(i, i + PIECE));
    }
    await this.core.detailsClose();
  }

  /** The answer's text; null when the service could not be reached. */
  private async ask(q: DetailsQuestion): Promise<string | null> {
    const url = this.test ? this.beside(q.url.split("/").slice(3).join("/")) : q.url;
    try {
      if (!q.query) return await this.tv.network.getText(url, { timeoutMs: ASK_MS });
      const a = await this.tv.network.send("POST", url, "query=" + encodeURIComponent(q.query), {
        timeoutMs: ASK_MS,
        headers: { "Content-Type": "application/x-www-form-urlencoded", Accept: "application/sparql-results+json" },
      });
      return a.status === 200 ? a.body : null;
    } catch {
      return null;
    }
  }

  /** A stream that starts meanwhile has the line to itself: the download begins again after it. */
  private async download(url: string): Promise<Uint8Array> {
    for (;;) {
      while (this.busy()) await sleep(1000);
      const stop = new AbortController();
      let stopped = false;
      const watch = setInterval(() => {
        if (!this.playing()) return;
        stopped = true;
        stop.abort();
      }, 500);
      try {
        return await this.tv.network.getBytes(url, { timeoutMs: FILE_MS, signal: stop.signal });
      } catch (e) {
        if (!stopped) throw e;
      } finally {
        clearInterval(watch);
      }
    }
  }
}

/** A file of the app itself. An old-style request: LG TVs refuse `fetch` for one. */
const own = (path: string): Promise<Uint8Array> =>
  new Promise((resolve, reject) => {
    const x = new XMLHttpRequest();
    x.open("GET", path);
    x.responseType = "arraybuffer";
    // a file inside the app answers with status 0
    x.onload = () => (x.response && (x.response as ArrayBuffer).byteLength && (x.status === 200 || x.status === 0) ? resolve(new Uint8Array(x.response as ArrayBuffer)) : reject(new Error(path + " is not there")));
    x.onerror = () => reject(new Error(path + " could not be read"));
    x.send();
  });

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
