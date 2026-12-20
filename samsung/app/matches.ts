// Live TV › Matches (docs/matches.md), as the PC and Android fetch it: beIN's football schedule
// and the team logos, downloaded in the background. The brain says what is due and reads each
// answer (what is kept, Egypt time, linking to the provider's channels, logo names); this only
// fetches.
//
// - The schedule: once a catalogue is open (again after each sync or provider switch), every
//   3 hours (10 minutes after a failure), and at once from Settings › Matches or Try again.
//   Nothing while a stream plays, offline, or with Settings › Matches off. The TV keeps 3 days.
// - Logos: one lookup at a time (TheSportsDB at most every 2 seconds, a 10-minute pause when a
//   service refuses or cannot be reached). The TV keeps the logo addresses only: the pictures
//   come from the web engine's own cache, so no picture is stored by the app.
// - The saved schedule is an app-wide value ("matches"), the same for every provider.
//
// beIN answers a normal browser; the web engine sends the TV's own User-Agent (a script may
// not set it), which is one.

import type { Brain } from "../contract/brain";
import type { Platform as TvPlatform } from "../contract/platform";
import { app } from "../ui/app.ts";
import type { Account } from "./account";
import { nowSecs } from "./account";
import { MATCHES_KEY } from "./saving";

/** Days ahead the TV shows (the PC and Android: 7). */
export const MATCH_DAYS = 3;
const TICK_MS = 60000;
const LIST_MS = 60000;
const ASK_MS = 15000;
const TSDB_GAP_MS = 2000;
const PAUSE_S = 600;
const LOGO_MAX = 40;

const wait = (ms: number) => new Promise<void>((r) => window.setTimeout(r, ms));

export class Matches {
  private running = false;
  private catalogue: unknown = null;
  private listeners: (() => void)[] = [];
  private lookupNo = 0;
  private pauseUntil = 0;

  constructor(private readonly core: Brain, private readonly tv: TvPlatform, private readonly account: Account) {}

  /** Give the brain the saved schedule; then check every minute for what is due. */
  async start(): Promise<void> {
    const saved = await this.tv.storage.loadApp(MATCHES_KEY).catch(() => undefined);
    await this.core.loadMatches(saved === undefined ? null : saved).catch(() => undefined);
    window.setInterval(() => void this.tick(), TICK_MS);
    // a newly opened catalogue is noticed within seconds, not at the next minute
    window.setInterval(() => {
      if (this.account.summary && this.account.summary !== this.catalogue) void this.tick();
    }, 5000);
  }

  /** Called when the schedule or the logos changed (Live TV draws again). */
  onChange(fn: () => void): void {
    this.listeners.push(fn);
  }

  private changed(): void {
    this.listeners.forEach((f) => f());
  }

  /** Settings › Matches is on. */
  async on(): Promise<boolean> {
    const all = await this.core.settings().catch(() => []);
    const s = all.filter((x) => x.key === "matches")[0];
    return !s || s.value !== "Off";
  }

  private busy(): boolean {
    return (!!app.cur && app.cur.name === "player") || !this.tv.network.online();
  }

  private tick(): Promise<boolean> {
    // a new catalogue (start, sync, another provider): the schedule links to its channels at once
    const fresh = !!this.account.summary && this.account.summary !== this.catalogue;
    return this.run(fresh);
  }

  /** Downloads what is due; `force`: the schedule now. True when something was read. */
  async run(force: boolean): Promise<boolean> {
    if (this.running || !this.account.summary || this.busy() || !(await this.on())) return false;
    this.running = true;
    this.catalogue = this.account.summary;
    try {
      const now = nowSecs();
      let due = await this.core.matchesDue(now, MATCH_DAYS, force);
      let read = false;
      if (due.channels) {
        await this.core.matchesFromAnswer("channels", await this.get(due.channels, due.userAgent), now);
        read = true;
        due = await this.core.matchesDue(now, MATCH_DAYS, true);
      }
      if (due.schedule) {
        await this.core.matchesFromAnswer("schedule", await this.get(due.schedule, due.userAgent), nowSecs());
        read = true;
      }
      if (read) this.changed();
      return read;
    } catch (e) {
      return false;
    } finally {
      this.running = false;
    }
  }

  private get(url: string, agent: string): Promise<string | null> {
    const headers: Record<string, string> = agent ? { "User-Agent": agent } : {};
    return this.tv.network.getText(url, { timeoutMs: LIST_MS, headers }).catch(() => null);
  }

  /** Matches is drawn with this filter: look up the logos its cards still lack, one at a time. */
  shown(filter: string): void {
    const mine = ++this.lookupNo;
    void (async () => {
      const steps = await this.core.logoSteps(filter, nowSecs(), MATCH_DAYS, LOGO_MAX).catch(() => []);
      for (const s of steps) {
        while (mine === this.lookupNo && (this.busy() || nowSecs() < this.pauseUntil)) await wait(5000);
        if (mine !== this.lookupNo || !(await this.on())) return;
        if (s.service === "tsdb") await wait(TSDB_GAP_MS);
        const text = await this.tv.network.getText(s.url, { timeoutMs: ASK_MS }).catch(() => null);
        if (text === null) {
          // refused or unreachable: wait 10 minutes, then go on from here
          this.pauseUntil = nowSecs() + PAUSE_S;
          continue;
        }
        const found = await this.core.logoFromAnswer(s, text, nowSecs()).catch(() => 0);
        if (found > 0 && mine === this.lookupNo) this.changed();
      }
    })();
  }
}
