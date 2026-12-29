// Providers, signing in and syncing, as the PC app does them (pc/crates/app/src/app.rs and
// account.rs): Choose a provider, Sign in, Edit, Switch, Sign out, Remove; the account check
// and the status line under each provider; the first sync with its progress; the daily and
// on-demand refresh (both in the background, shown on the top bar's refresh button); the Account expired screen; the no-internet bar after a failed refresh.
//
// The login: typed by the user on the Sign in screen, checked with the provider, then kept in
// the platform's login storage (Samsung's Key Manager on the TV) and in the brain's worker.
// Here it is held in memory only while the provider is open (to give it back to the worker
// after checking another provider). It is never written to a file, a log or an error text.

import type { AccountCheck, Brain, CatalogueSummary, ListAction, Login, ProviderLine, ProviderRequests } from "../contract/brain";
import type { Platform as TvPlatform } from "../contract/platform";
import type { Provider, ProviderForm, SyncEnd, SyncStep } from "../ui/services.ts";
import { app, toast } from "../ui/app.ts";
import type { Moved } from "../ui/app.ts";
import type { ScreenPlatform } from "./platform";
import { DETAILS_KEY } from "./details";
import { Providers } from "./providers";
import { asBytes } from "./saving";

// The PC's words (pc/crates/app/src/app.rs)
export const MSG_REFUSED_FALLBACK = "The provider did not accept this username and password.";
export const MSG_UNREACHABLE = "Could not reach the provider. Check the address and your internet connection.";
export const MSG_UNREADABLE = "The provider's answer could not be read. Check the address.";
export const MSG_NO_LISTS = "The lists could not be downloaded. Check your internet connection, then sign in again.";
export const MSG_REFRESH_FAILED = "Couldn't refresh. Your saved catalogue is still here.";
const MSG_NO_PASSWORD = "This provider has no saved password. Enter it.";
const MSG_LOGIN_NOT_SAVED = "The login could not be saved on this TV.";
const MSG_NOT_STORED = "The catalogue could not be saved on this TV.";
const MSG_EXPIRED_NO_DATE = "The provider says this account has ended. Renew it with your provider, then try again.";
/** A provider from the IPTViewer account, before its password is typed on this TV. */
export const MSG_ENTER_PASSWORD = "Enter password";

/** A day: the catalogue is refreshed once it is this old. */
export const DAILY = 24 * 3600;
/** After a background refresh fails, wait this long before trying again. */
const RETRY_AFTER = 10 * 60;
const CHECK_MS = 20000;
const LIST_MS = 180000;

export const nowSecs = () => Math.floor(Date.now() / 1000);
/** Seconds to add to UTC for the TV's local time. */
export const tzOffset = () => -new Date().getTimezoneOffset() * 60;

/** "Today 20:58" → "Last synced today at 20:58" (the core's `synced_line`). */
function syncedLine(label: string): string {
  const i = label.lastIndexOf(" ");
  if (i < 0) return "Last synced " + label;
  let day = label.slice(0, i);
  if (day === "Today" || day === "Yesterday") day = day.toLowerCase();
  return "Last synced " + day + " at " + label.slice(i + 1);
}

/** A platform failure (network) rather than the brain's (an answer it could not read). */
function isNetwork(e: unknown): boolean {
  const k = e && (e as { kind?: unknown }).kind;
  return k === "timeout" || k === "offline" || k === "http" || k === "aborted" || k === "other";
}

export type OpenResult = "home" | "sync" | "signin";

/** The screens no refresh starts on by itself. */
const AWAY = ["sync", "signin", "providers", "expired", "player"];

export class Account {
  /** the open provider's id */
  current: string | null = null;
  /** its catalogue's counts (null: none loaded) */
  summary: CatalogueSummary | null = null;
  /** series whose episode lists were read since the catalogue was loaded */
  readonly episodesRead = new Set<string>();
  /** resolves once the open provider's saved catalogue is loaded, or known to be missing */
  ready: Promise<void> = Promise.resolve();

  private login: Login | null = null;
  private check: AccountCheck | null = null;
  private statuses = new Map<string, ProviderLine>();
  /** the account check running for each provider, by number: only the latest one's answer is used */
  private checking = new Map<string, number>();
  private checkNo = 0;
  private openNo = 0;
  private editNo = 0;
  private jobNo = 0;
  private job: "sync" | "quiet" | null = null;
  private nextQuietTry = 0;
  /** a refresh stopped because the player was opened: it runs again once the player is left */
  private again: { id: string; say: boolean } | null = null;
  private againTimer = 0;
  /** goes up when the ids may name other titles: another provider's lists, or changed ones */
  listsNo = 0;
  private listeners: (() => void)[] = [];
  /** a provider was added, renamed, edited or removed: the IPTViewer account syncs it */
  onEdited: () => void = () => undefined;
  /** a provider was opened: its lists from the IPTViewer account */
  onOpened: () => void = () => undefined;
  private knowsDetails = false;

  constructor(
    private readonly brain: Brain,
    private readonly tv: TvPlatform,
    private readonly screen: ScreenPlatform,
    readonly providers: Providers,
  ) {
    app.onShow(() => this.resume());
  }

  hasLogin(): boolean {
    return !!this.login;
  }

  onChanged(fn: () => void): void {
    this.listeners.push(fn);
  }

  tell(): void {
    this.listeners.forEach((f) => f());
  }

  /** The open provider's name (its lists' document in the IPTViewer account). */
  currentName(): string | null {
    const p = this.current ? this.providers.get(this.current) : undefined;
    return p ? p.name : null;
  }

  // ------------------------------------------------------------ the open provider

  private async useLogin(l: Login | null): Promise<void> {
    this.login = l;
    if (l) {
      this.tv.network.hideInErrors([l.username, l.password]);
      await this.brain.setLogin(l);
    } else {
      await this.brain.clearLogin();
    }
  }

  /** Opens a provider: its login, watch state and saved catalogue. Says where to go next. */
  async open(id: string): Promise<OpenResult> {
    const mine = ++this.openNo;
    this.jobNo++; // reports of a job still running for the provider open before are dropped
    this.job = null;
    app.refreshState("idle");
    this.current = id;
    this.check = null;
    this.summary = null;
    this.episodesRead.clear();
    this.again = null;
    this.listsNo++;
    this.screen.providerUnreachable(false);
    let loaded!: () => void;
    this.ready = new Promise<void>((r) => (loaded = r));
    try {
      await this.providers.setLastOpen(id);
      const login = await this.tv.login.load(id).catch(() => undefined);
      if (mine !== this.openNo) return "home";
      await this.useLogin(login || null);
      const lib = await this.tv.storage.load(id, "watchState");
      if (mine !== this.openNo) return "home";
      await this.brain.loadLibrary(asBytes(lib));
      // before the first catalogue, which it fills in; the same for every provider
      if (!this.knowsDetails) {
        this.knowsDetails = true;
        await this.brain.loadDetails((await this.tv.storage.loadApp(DETAILS_KEY).catch(() => undefined)) || null);
      }
      if (mine !== this.openNo) return "home";
      const bytes = await this.tv.storage.load(id, "catalogue");
      if (mine !== this.openNo) return "home";
      const sum = bytes ? await this.brain.loadCatalogue(bytes) : null;
      if (mine === this.openNo) this.summary = sum;
    } catch (e) {
      console.warn("Opening the provider: " + (e && (e as Error).message));
    } finally {
      loaded();
    }
    if (mine === this.openNo) this.onOpened();
    if (!this.login) return "signin";
    return this.summary ? "home" : "sync";
  }

  /** Choose a provider: the open one goes straight on; another one is opened. */
  choose(id: string): Promise<OpenResult> {
    if (this.current === id && this.login) return Promise.resolve(this.summary ? "home" : "sync");
    return this.open(id);
  }

  // ------------------------------------------------------------ the Providers screen

  async rows(): Promise<Provider[]> {
    const t = nowSecs(), z = tzOffset();
    const out: Provider[] = [];
    for (const p of this.providers.list) {
      const login = await this.tv.login.load(p.id).catch(() => undefined);
      if (!this.statuses.has(p.id) && !this.checking.has(p.id)) this.checkStatus(p.id, login || null);
      const line = this.statuses.get(p.id) || (await this.brain.providerLine({ kind: "checking" }, z));
      const synced = p.lastSynced ? syncedLine(await this.brain.syncedLabel(p.lastSynced, t, z)) : "";
      // from the IPTViewer account, its password not typed here yet
      const fromAccount = !login && !!p.username;
      out.push({
        id: p.id, name: p.name, status: fromAccount ? MSG_ENTER_PASSWORD : line.status,
        state: fromAccount ? "checking" : line.tone === 1 ? "ok" : line.tone === 2 ? "bad" : "checking",
        synced, address: p.server, username: login ? login.username : p.username || "",
      });
    }
    return out;
  }

  /** Asks the open provider about its account in the background (start-up). */
  checkOpen(): void {
    if (this.current && !this.checking.has(this.current)) this.checkStatus(this.current, this.login);
  }

  /** The account check behind a provider's status line. An answer that comes after the check
   *  was cancelled (sign-out, sign-in, edit) or overtaken is dropped. */
  private checkStatus(id: string, login: Login | null): void {
    const z = tzOffset();
    const no = ++this.checkNo;
    this.checking.set(id, no);
    const done = (line: ProviderLine, check: AccountCheck | null) => {
      if (this.checking.get(id) !== no) return;
      this.checking.delete(id);
      this.statuses.set(id, line);
      if (check && id === this.current) this.check = check;
      this.tell();
    };
    if (!login) {
      this.brain.providerLine({ kind: "signed-out" }, z).then((l) => done(l, null), () => undefined);
      return;
    }
    (async () => {
      try {
        const reqs = await this.requestsFor(login);
        const text = await this.tv.network.getText(reqs.account, { timeoutMs: CHECK_MS });
        const check = await this.brain.readAccount(text, z);
        done(await this.brain.providerLine({ kind: "checked", check }, z), check);
      } catch {
        done(await this.brain.providerLine({ kind: "unreachable" }, z), null);
      }
    })().catch(() => undefined);
  }

  /**
   * The provider addresses for a login other than the open one. The brain keeps one login, so
   * this gives it the other login, asks, and gives the open one back, all sent at once: no
   * other call can come between them.
   */
  private requestsFor(l: Login): Promise<ProviderRequests> {
    this.tv.network.hideInErrors([l.username, l.password]);
    const set = this.brain.setLogin(l);
    const asked = this.brain.requests();
    const back = this.login ? this.brain.setLogin(this.login) : this.brain.clearLogin();
    asked.catch(() => undefined);
    return Promise.all([set, back]).then(() => asked);
  }

  /** Checks a typed login with the provider: the account check, or the words to show. */
  private async checkLogin(l: Login): Promise<{ check?: AccountCheck; error?: string }> {
    let text: string;
    try {
      const reqs = await this.requestsFor(l);
      text = await this.tv.network.getText(reqs.account, { timeoutMs: CHECK_MS });
    } catch (e) {
      return { error: isNetwork(e) ? MSG_UNREACHABLE : MSG_UNREADABLE };
    }
    let check: AccountCheck;
    try {
      check = await this.brain.readAccount(text, tzOffset());
    } catch {
      return { error: MSG_UNREADABLE };
    }
    if (check.state === "refused") return { error: check.refusedText || MSG_REFUSED_FALLBACK };
    return { check };
  }

  // ------------------------------------------------------------ Sign in and Edit

  async save(f: ProviderForm): Promise<{ ok: boolean; error?: string }> {
    const server = f.address.trim(), username = f.username.trim();
    if (!server || !username) return { ok: false, error: "Enter the provider address and username." };
    return f.id ? this.edit(f.id, f.name, server, username, f.password) : this.signIn(f.name, server, username, f.password);
  }

  /** A new provider: kept only if the provider accepts the login. */
  private async signIn(name: string, server: string, username: string, password: string): Promise<{ ok: boolean; error?: string }> {
    if (!password) return { ok: false, error: "Enter the password." };
    const login: Login = { server, username, password };
    const r = await this.checkLogin(login);
    if (r.error) return { ok: false, error: r.error };
    const check = r.check!;
    if (check.state === "expired") {
      // as on the PC: the account has ended, nothing is kept
      this.check = check;
      app.go("expired");
      return { ok: false, error: "" };
    }
    const id = await this.providers.newId();
    try {
      await this.tv.login.save(id, login);
    } catch {
      return { ok: false, error: MSG_LOGIN_NOT_SAVED };
    }
    this.providers.list.push({ id, name: name.trim() || (await this.brain.hostOf(server)) || "My provider", server, lastSynced: null, at: Date.now() });
    await this.providers.save();
    this.onEdited();
    await this.open(id);
    this.check = check;
    return { ok: true };
  }

  /** Edit: a new name alone is saved at once; a changed address, username or password is
   *  checked with the provider first. An empty password keeps the saved one. */
  private async edit(id: string, name: string, server: string, username: string, typed: string): Promise<{ ok: boolean; error?: string }> {
    const p = this.providers.get(id);
    if (!p) return { ok: false, error: "This provider is no longer saved." };
    const saved = await this.tv.login.load(id).catch(() => undefined);
    if (saved) this.tv.network.hideInErrors([saved.username, saved.password]);
    let password = typed;
    if (!password) {
      if (!saved) return { ok: false, error: MSG_NO_PASSWORD };
      password = saved.password;
    }
    const login: Login = { server, username, password };
    const same = !!saved && saved.server === server && saved.username === username && saved.password === password;
    if (!same) {
      const mine = ++this.editNo;
      const r = await this.checkLogin(login);
      // the form was left meanwhile (Back): its answer is dropped
      if (mine !== this.editNo || !app.cur || app.cur.name !== "signin") return { ok: false };
      if (r.error) return { ok: false, error: r.error };
      try {
        await this.tv.login.save(id, login);
      } catch {
        return { ok: false, error: MSG_LOGIN_NOT_SAVED };
      }
      this.statuses.delete(id);
      this.checking.delete(id);
      if (this.current === id) {
        await this.useLogin(login);
        this.check = r.check || null;
      }
      p.server = server;
    }
    const old = p.name.trim();
    p.name = name.trim() || p.name;
    p.at = Date.now();
    if (old !== p.name.trim()) this.providers.noteRemoved(old, p.at);
    await this.providers.save();
    this.onEdited();
    return { ok: true };
  }

  /** Sign out of the open provider: its login goes, its lists and history stay. */
  async signOut(): Promise<void> {
    const id = this.current;
    if (!id) return;
    this.jobNo++;
    this.job = null;
    app.refreshState("idle");
    this.statuses.delete(id);
    this.checking.delete(id);
    this.check = null;
    await this.tv.login.remove(id).catch(() => undefined);
    await this.useLogin(null);
  }

  /** Remove: its login, lists, history and settings go (and the IPTViewer account removes it
   *  on the other devices). */
  async remove(id: string): Promise<void> {
    const p = this.providers.get(id);
    if (p) this.providers.noteRemoved(p.name, Date.now());
    await this.drop(id, false);
    this.onEdited();
  }

  /** A login came from the IPTViewer account (2026-12-20): ask the provider about its
   *  account again. */
  loginFromAccount(id: string): void {
    this.statuses.delete(id);
    this.checking.delete(id);
  }

  /** Removed on another device: its entry and login go; its lists stay on this TV. */
  forgetFromAccount(id: string): Promise<void> {
    return this.drop(id, true);
  }

  private async drop(id: string, keepData: boolean): Promise<void> {
    if (this.current === id) {
      this.jobNo++;
      this.job = null;
      app.refreshState("idle");
      this.openNo++;
      this.current = null;
      this.summary = null;
      this.check = null;
      await this.useLogin(null);
    }
    this.statuses.delete(id);
    this.checking.delete(id);
    await this.tv.login.remove(id).catch(() => undefined);
    if (!keepData) await this.tv.storage.removeProvider(id).catch(() => undefined);
    await this.providers.remove(id);
  }

  // ------------------------------------------------------------ syncing

  /** The sync screen: the first sync (no saved catalogue yet), or Try again. */
  sync(step: (steps: SyncStep[]) => void): Promise<SyncEnd> {
    return this.runSync(step, false);
  }

  /** The refresh button, or Settings › Refresh catalogue now: in the background, ending with
   *  a toast. One already running (the daily one) is the refresh asked for. */
  refresh(): void {
    if (this.job || !this.current || !this.login) return;
    this.runSync(() => undefined, true, true).catch(() => undefined);
  }

  /** `quiet`: in the background, shown on the refresh button only; `say`: asked for by the
   *  viewer, so it ends with a toast (and an ended account opens the expired screen). */
  private async runSync(step: (steps: SyncStep[]) => void, quiet: boolean, say = false): Promise<SyncEnd> {
    const mine = ++this.jobNo;
    this.again = null;
    this.job = quiet ? "quiet" : "sync";
    if (quiet) app.refreshState("busy");
    let good = false;
    const id = this.current;
    const had = !!this.summary;
    const steps: SyncStep[] = [
      { label: "Channels", done: 0, total: 0 },
      { label: "Movies", done: 0, total: 0 },
      { label: "Series", done: 0, total: 0 },
      { label: "Reading names and tags", done: 0, total: 0 },
    ];
    const show = () => {
      if (!quiet && mine === this.jobNo) step(steps.map((s) => ({ label: s.label, done: s.done, total: s.total, bytes: s.bytes, waiting: s.waiting })));
    };
    const stale = () => mine !== this.jobNo || id !== this.current;
    const end = (e: SyncEnd): SyncEnd => {
      if (mine === this.jobNo) {
        this.job = null;
        if (quiet) app.refreshState(good ? "ok" : "failed", say);
      } else if (quiet && !this.job) {
        app.refreshState("idle"); // dropped: another provider was opened, or signed out
      }
      return e;
    };
    if (!id || !this.login) return end("failed");
    // the lists are never replaced while something plays (its ids are the old lists'), and the
    // downloads would take the stream's bandwidth: the refresh stops and runs again afterwards
    let paused = false;
    const playing = () => paused || (paused = quiet && !!app.cur && app.cur.name === "player");
    const pause = (): SyncEnd => {
      this.job = null;
      app.refreshState("idle");
      this.again = { id, say };
      this.resume();
      return "ok";
    };
    if (playing()) return pause();
    show();

    let reqs: ProviderRequests;
    let check: AccountCheck;
    try {
      reqs = await this.brain.requests();
      const text = await this.tv.network.getText(reqs.account, { timeoutMs: CHECK_MS });
      check = await this.brain.readAccount(text, tzOffset());
    } catch (e) {
      if (stale()) return end("failed");
      if (playing()) return pause();
      return end(this.failed(quiet, had, isNetwork(e)));
    }
    if (stale()) return end("failed");
    if (playing()) return pause();
    this.check = check;
    if (check.state === "expired") {
      if (!quiet) return end("expired");
      // the app's own refresh leaves it for later; asked for with the button, it is shown
      this.job = null;
      app.refreshState("idle");
      if (say) app.go("expired");
      return "ok";
    }
    if (check.state === "refused") return end(this.failed(quiet, had, false));

    const stepOf: { [a in ListAction]: number } = {
      get_live_categories: 0, get_live_streams: 0, get_vod_categories: 1, get_vod_streams: 1, get_series_categories: 2, get_series: 2,
    };
    // At most two lists download at once (a 2020 TV has little memory for several large
    // answers), the big ones first so they overlap. Each is read as soon as it is in and its
    // text let go; the brain reads one at a time. One failing stops the others.
    const order: ListAction[] = ["get_live_streams", "get_vod_streams", "get_series", "get_live_categories", "get_vod_categories", "get_series_categories"];
    const lists = reqs.lists.slice().sort((a, b) => order.indexOf(a.action) - order.indexOf(b.action));
    const bytes: { [a: string]: number } = {};
    const read: { [a: string]: number } = {};
    for (let i = 0; i < 3; i++) steps[i].waiting = true;
    steps[3].waiting = true;
    const rows = () => {
      for (let i = 0; i < 3; i++) {
        const mine = lists.filter((l) => stepOf[l.action] === i);
        const s = steps[i];
        const streams = mine.filter((l) => /_streams$|^get_series$/.test(l.action));
        if (mine.every((l) => read[l.action] !== undefined)) {
          s.done = s.total = streams.length ? read[streams[0].action] : 0;
          s.waiting = false;
          s.bytes = undefined;
          continue;
        }
        let got = 0, any = false;
        mine.forEach((l) => { if (bytes[l.action] !== undefined) { any = true; got += bytes[l.action]; } });
        s.waiting = !any;
        s.bytes = any ? got : undefined;
      }
    };
    let lastDrawn = 0;
    const progress = () => {
      const t = Date.now();
      if (t - lastDrawn < 250) return; // a few redraws a second is enough
      lastDrawn = t;
      rows();
      show();
    };
    const stop = new AbortController();
    let failure: { e: unknown } | null = null;
    let reading: Promise<unknown> = Promise.resolve();
    let next = 0;
    const one = async (l: { action: ListAction; url: string }) => {
      let text: string | null = await this.tv.network.getText(l.url, {
        timeoutMs: LIST_MS,
        signal: stop.signal,
        onBytes: (n) => { bytes[l.action] = n; if (playing()) stop.abort(); progress(); },
      });
      if (failure || stale() || playing()) return;
      const mine = reading.then(() => this.brain.readList(l.action, text as string));
      reading = mine.catch(() => undefined);
      const n = await mine;
      text = null;
      if (failure || stale()) return;
      read[l.action] = n;
      if (bytes[l.action] === undefined) bytes[l.action] = 0;
      rows();
      show();
    };
    const worker = async () => {
      while (next < lists.length && !failure && !stale() && !playing()) {
        const l = lists[next++];
        try {
          await one(l);
        } catch (e) {
          if (!failure) failure = { e };
          stop.abort();
        }
        if (stale() || playing()) stop.abort();
      }
    };
    show();
    await Promise.all([worker(), worker()]);
    if (stale()) {
      stop.abort();
      return end("failed");
    }
    if (playing()) return pause();
    if (failure) return end(this.failed(quiet, had, isNetwork((failure as { e: unknown }).e)));
    steps[3].waiting = false;
    show();

    try {
      const replace = async (): Promise<Moved | null> => {
        const sum = await this.brain.buildCatalogue(nowSecs());
        if (stale()) return null;
        this.summary = sum;
        this.episodesRead.clear();
        if (quiet && had && sum.changed === false) return null;
        this.listsNo++;
        return (ids) => this.brain.movedIds(ids);
      };
      if (quiet) await app.replaceLists(replace);
      else await replace();
      if (stale()) return end("failed");
      steps[3].done = 1;
      show();
      const bytes = await this.brain.saveCatalogue();
      await this.tv.storage.save(id, "catalogue", bytes);
      const p = this.providers.get(id);
      if (p) {
        p.lastSynced = this.summary ? this.summary.lastSynced : p.lastSynced;
        await this.providers.save();
      }
    } catch (e) {
      console.warn(MSG_NOT_STORED + " " + (e && (e as Error).message));
      if (stale()) return end("failed");
      if (!this.summary) return end(this.failed(quiet, had, false));
    }
    if (stale()) return end("failed");
    this.screen.providerUnreachable(false);
    good = true;
    return end("ok");
  }

  /** Runs a refresh the player stopped, a moment after the player was left. */
  private resume(): void {
    clearTimeout(this.againTimer);
    if (!this.again) return;
    this.againTimer = window.setTimeout(() => {
      const a = this.again;
      if (!a || this.job || a.id !== this.current || !this.login) return;
      if (AWAY.indexOf(app.cur ? app.cur.name : "") >= 0) return; // the next screen shown asks again
      this.runSync(() => undefined, true, a.say).catch(() => undefined);
    }, 2000);
  }

  /** A sync ended without a new catalogue; the saved one stays. */
  private failed(quiet: boolean, had: boolean, network: boolean): SyncEnd {
    if (network) this.screen.providerUnreachable(true);
    if (quiet) {
      this.nextQuietTry = nowSecs() + RETRY_AFTER;
      return "ok";
    }
    if (had) {
      toast(MSG_REFRESH_FAILED);
      return "ok";
    }
    return "failed";
  }

  /** Once a minute: the daily refresh, in the background, once the catalogue is a day old
   *  (not while playing or on the sign-in, sync, providers or expired screens). */
  startDaily(): void {
    window.setInterval(() => this.tick(), 60000);
  }

  private tick(): void {
    const p = this.current ? this.providers.get(this.current) : undefined;
    const t = nowSecs();
    if (!p || !p.lastSynced || !this.login || this.job || t - p.lastSynced < DAILY || t < this.nextQuietTry) return;
    const on = app.cur ? app.cur.name : "";
    if (AWAY.indexOf(on) >= 0) return;
    this.runSync(() => undefined, true).catch(() => undefined);
  }

  // ------------------------------------------------------------ lines the screens show

  accountLine(): string {
    if (this.check) return this.check.accountLine;
    return this.login ? "Checking…" : "Signed out";
  }

  expiredText(): string {
    return this.check && this.check.expiredSentence ? this.check.expiredSentence : MSG_EXPIRED_NO_DATE;
  }
}
