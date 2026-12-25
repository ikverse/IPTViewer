// What the hidden diagnostics screen shows (Settings › Diagnostics): start-up times, each kind
// of brain call with the brain's own time next to the total, memory if the TV reports it, the
// last key pressed, which login storage is in use, the catalogue's counts, why the last stream
// failed, how large the posters come and how long the title details took. It replaces the
// removed speed test. Never a login or a provider address.

import type { LoginStoreKind } from "../contract/platform";
import type { CallTiming } from "../core-wasm/client";
import type { DiagSection } from "../ui/services.ts";
import type { Account } from "./account";

interface CallStats { count: number; brain: number; total: number; slowest: number; slowestBrain: number; }

const STORES: { [k in LoginStoreKind]: string } = {
  secure: "Samsung Key Manager",
  private: "The app's own storage on this TV",
  browser: "The browser (PC test only)",
};

/** Calls further apart than this belong to separate runs of the details' work. */
const JOB_GAP_MS = 60000;

const secs = (ms: number) => (ms >= 1000 ? (ms / 1000).toFixed(2) + " s" : Math.round(ms) + " ms");
const mb = (bytes: number) => (bytes / 1048576).toFixed(1) + " MB";

export class Diagnostics {
  private calls: { [method: string]: CallStats } = {};
  /** the title details' background work: the brain's time, the time it was spread over, its last call */
  private job = { brain: 0, span: 0, last: 0, calls: 0 };

  constructor(
    private readonly startTimes: { [step: string]: number },
    private readonly account: Account,
    private readonly loginStore: LoginStoreKind,
    private readonly lastKey: () => string,
    private readonly lastFailure: () => string,
  ) {}

  /** Wired to the brain's `onTiming`. */
  timing(t: CallTiming): void {
    const s = this.calls[t.method] || (this.calls[t.method] = { count: 0, brain: 0, total: 0, slowest: 0, slowestBrain: 0 });
    s.count++;
    s.brain = t.brainMs;
    s.total = t.totalMs;
    if (t.totalMs >= s.slowest) {
      s.slowest = t.totalMs;
      s.slowestBrain = t.brainMs;
    }
    if (t.method === "readPiece" || (/^details/.test(t.method) && t.method !== "detailsLines")) {
      const now = Date.now(), gap = now - this.job.last;
      this.job.brain += t.brainMs;
      this.job.span += this.job.last && gap < JOB_GAP_MS ? gap : t.totalMs;
      this.job.last = now;
      this.job.calls++;
    }
  }

  private jobLine(): string {
    const j = this.job;
    if (!j.calls) return "Not run since launch";
    const ago = Date.now() - j.last;
    return `brain ${secs(j.brain)}, spread over ${secs(j.span)} · ${ago < 3000 ? "running now" : "last ran " + secs(ago) + " ago"}`;
  }

  /** The pictures now in the page: their usual and largest size, and the memory they take unpacked. */
  private pictureLine(): string {
    const all: { w: number; h: number }[] = [];
    const imgs = document.querySelectorAll(".art img");
    for (let i = 0; i < imgs.length; i++) {
      const p = imgs[i] as HTMLImageElement;
      if (p.naturalWidth) all.push({ w: p.naturalWidth, h: p.naturalHeight });
    }
    if (!all.length) return "None loaded";
    all.sort((a, b) => a.w * a.h - b.w * b.h);
    const size = (p: { w: number; h: number }) => `${p.w}×${p.h}`;
    const bytes = all.reduce((n, p) => n + p.w * p.h * 4, 0);
    return `${all.length} loaded · usually ${size(all[all.length >> 1])}, largest ${size(all[all.length - 1])} · ${mb(bytes)} unpacked`;
  }

  sections(): DiagSection[] {
    const start: [string, string][] = [];
    const names: { [k: string]: string } = { script: "App script running", firstScreen: "First screen shown", catalogueReady: "Saved catalogue ready" };
    Object.keys(names).forEach((k) => {
      if (this.startTimes[k] !== undefined) start.push([names[k], secs(this.startTimes[k]) + " from launch"]);
    });

    const calls: [string, string][] = Object.keys(this.calls)
      .sort()
      .map((m) => {
        const s = this.calls[m];
        return [m, `last: brain ${secs(s.brain)} of ${secs(s.total)} · slowest: brain ${secs(s.slowestBrain)} of ${secs(s.slowest)} · ${s.count}×`] as [string, string];
      });
    if (!calls.length) calls.push(["No brain calls yet", ""]);

    const memory: [string, string][] = [];
    const m = (window.performance as Performance & { memory?: { usedJSHeapSize: number; jsHeapSizeLimit: number } }).memory;
    if (m) memory.push(["Screens' memory in use", `${mb(m.usedJSHeapSize)} of ${mb(m.jsHeapSizeLimit)}`]);
    else memory.push(["Memory", "Not reported by this TV"]);

    const sum = this.account.summary;
    const device: [string, string][] = [
      ["Last key pressed", this.lastKey() || "None yet"],
      ["Login storage", STORES[this.loginStore]],
      ["Catalogue", sum ? `${sum.channels} channels · ${sum.movies} movies · ${sum.series} series` : "None loaded"],
      ["Last playback error", this.lastFailure() || "None since launch"],
      ["Posters", this.pictureLine()],
      ["Title details", this.jobLine()],
    ];

    return [
      { title: "Start-up", rows: start },
      { title: "Brain calls (the brain's own time, of the total)", rows: calls },
      { title: "Memory", rows: memory },
      { title: "This TV", rows: device },
    ];
  }
}
