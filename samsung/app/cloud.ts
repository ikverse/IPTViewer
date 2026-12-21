// The IPTViewer account on the TV (not in the mockup, 2026-12-19; docs/account-sync.md), as
// the PC app has it (pc/crates/app/src/app.rs): sign in, create an account, the reset email,
// Sync now, Sign out of sync, and the sync itself.
//
// The brain builds every request and reads every answer; this only sends them. The account's
// password is passed on once and never kept; what is kept (in the login storage, as
// "account") is the account's id, its email and the long-lived pass Firebase gives back.
//
// A sync: after signing in, on opening a provider, within a minute after a change, every 5
// minutes, and Sync now. It carries the providers (name, address, username: never a
// password), the shared settings and the open provider's lists. Providers that come from
// the account join the list with "Enter password".

import type { Brain, HttpRequest, SyncDone, SyncProvider } from "../contract/brain";
import type { Platform as TvPlatform } from "../contract/platform";
import { app, toast } from "../ui/app.ts";
import type { Account } from "./account";
import { nowSecs } from "./account";

/** The login storage's name for the account (provider ids are "p1", "p2" …). */
export const ACCOUNT_ENTRY = "account";
/** A sync at least this often (seconds) while signed in. */
const SYNC_EVERY = 300;
const SEND_MS = 30000;

export const MSG_NEED_EMAIL = "Enter your email address.";

export class Cloud {
  /** the signed-in account's email (null: signed out of sync) */
  email: string | null = null;
  /** Unix seconds of the last good sync */
  lastSynced: number | null = null;
  busy = false;
  failed = false;
  private again = false;
  private lastTry = 0;
  private listeners: (() => void)[] = [];

  constructor(private readonly core: Brain, private readonly tv: TvPlatform, private readonly account: Account) {
    account.onEdited = () => this.sync();
    account.onOpened = () => this.sync();
  }

  onChanged(fn: () => void): void {
    this.listeners.push(fn);
  }

  private tell(): void {
    this.listeners.forEach((f) => f());
  }

  /** At start: the saved account (no sync yet: the first comes with the open provider). */
  async start(): Promise<void> {
    const saved = await this.tv.login.load(ACCOUNT_ENTRY).catch(() => undefined);
    if (saved && saved.server && saved.password) {
      this.tv.network.hideInErrors([saved.password, saved.username]);
      await this.core.accountSet({ uid: saved.server, email: saved.username, refresh: saved.password });
      this.email = saved.username;
    }
    this.lastTry = nowSecs();
    window.setInterval(() => this.tick(), 60000);
  }

  private async send(r: HttpRequest): Promise<{ status: number; body: string }> {
    try {
      return await this.tv.network.send(r.method, r.url, r.body, { headers: r.headers, timeoutMs: SEND_MS });
    } catch {
      return { status: 0, body: "" };
    }
  }

  /** Sign in (or create the account): the words to show when it did not work. */
  async signIn(email: string, password: string, create: boolean): Promise<{ ok: boolean; error?: string }> {
    email = email.trim();
    const wrong = await this.core.accountCheck(email, password);
    if (wrong) return { ok: false, error: wrong };
    this.tv.network.hideInErrors([password]);
    const kind = create ? "create" : "signIn";
    const req = await this.core.accountRequest(kind, email, password);
    password = "";
    const r = await this.send(req);
    const a = await this.core.accountAnswer(kind, r.status, r.body);
    if (!a.account) return { ok: false, error: a.error || "" };
    this.tv.network.hideInErrors([a.account.refresh, a.account.email]);
    try {
      await this.tv.login.save(ACCOUNT_ENTRY, { server: a.account.uid, username: a.account.email, password: a.account.refresh });
    } catch {
      // still signed in until the app closes
    }
    this.email = a.account.email;
    this.failed = false;
    this.tell();
    this.sync();
    return { ok: true };
  }

  /** Forgot password?: the reset email. The words to show, and whether it went. */
  async forgot(email: string): Promise<{ ok: boolean; message: string }> {
    email = email.trim();
    if (!email) return { ok: false, message: MSG_NEED_EMAIL };
    const wrong = await this.core.accountCheck(email, "........");
    if (wrong) return { ok: false, message: wrong };
    const r = await this.send(await this.core.accountRequest("reset", email, ""));
    const a = await this.core.accountAnswer("reset", r.status, r.body);
    return a.note ? { ok: true, message: a.note } : { ok: false, message: a.error || "" };
  }

  /** Sign out of sync: the saved pass goes; the lists stay. */
  async signOut(): Promise<void> {
    await this.tv.login.remove(ACCOUNT_ENTRY).catch(() => undefined);
    await this.core.accountSet(null);
    this.email = null;
    this.lastSynced = null;
    this.failed = false;
    this.tell();
  }

  /** The line under "Signed in as". */
  async line(): Promise<string> {
    if (this.busy) return "Syncing…";
    if (this.failed) return "Couldn't sync";
    if (!this.lastSynced) return "Not synced yet";
    const label = await this.core.syncedLabel(this.lastSynced, nowSecs(), -new Date().getTimezoneOffset() * 60);
    const i = label.lastIndexOf(" ");
    let day = i < 0 ? label : label.slice(0, i);
    if (day === "Today" || day === "Yesterday") day = day.toLowerCase();
    return i < 0 ? "Last synced " + label : "Last synced " + day + " at " + label.slice(i + 1);
  }

  private async tick(): Promise<void> {
    if (!this.email || this.busy) return;
    const due = nowSecs() - this.lastTry >= SYNC_EVERY;
    if (due || (await this.core.syncPending())) this.sync();
  }

  /** A sync now (one at a time: one asked for meanwhile follows). */
  sync(): void {
    if (!this.email) return;
    if (this.busy) {
      this.again = true;
      return;
    }
    this.busy = true;
    this.lastTry = nowSecs();
    this.tell();
    this.run()
      .catch(() => ({ ok: false } as SyncDone))
      .then((d) => this.finished(d));
  }

  private async run(): Promise<SyncDone> {
    const list = await this.account.providers.syncList(this.tv.login);
    let step = await this.core.syncStart(list, this.account.currentName());
    while (step.send) {
      const r = await this.send(step.send);
      // the open provider's lists are merged only if it is still the one open
      step = await this.core.syncAnswer(r.status, r.body, this.account.currentName());
    }
    return step.done || { ok: false };
  }

  private async finished(d: SyncDone): Promise<void> {
    this.busy = false;
    if (d.account) {
      this.tv.network.hideInErrors([d.account.refresh]);
      await this.tv.login.save(ACCOUNT_ENTRY, { server: d.account.uid, username: d.account.email, password: d.account.refresh }).catch(() => undefined);
    }
    if (d.signedOut) {
      await this.tv.login.remove(ACCOUNT_ENTRY).catch(() => undefined);
      this.email = null;
      this.lastSynced = null;
      this.failed = false;
      if (d.message) toast(d.message);
    } else if (d.ok) {
      this.failed = false;
      this.lastSynced = nowSecs();
      if (d.providers) await this.applyProviders(d.providers);
      if (d.changed) app.changed();
    } else {
      this.failed = true;
    }
    this.tell();
    if (this.again) {
      this.again = false;
      this.sync();
    }
  }

  /** The account's providers: new ones join the list, signed in with the account's password
   *  (2026-12-20), or with "Enter password" when the account has none; ones removed on
   *  another device leave it (their lists stay on this TV); a newer login from the account
   *  replaces this TV's, and one with no password here takes the account's address and
   *  username. */
  private async applyProviders(list: SyncProvider[]): Promise<void> {
    const ps = this.account.providers;
    const hadNone = !ps.list.length;
    let changed = false;
    for (const r of list) {
      const password = r.password || "";
      this.tv.network.hideInErrors([r.username, password].filter((x) => !!x));
      const local = ps.list.filter((p) => p.name.trim() === r.name)[0];
      if (local && r.removed) {
        await this.account.forgetFromAccount(local.id);
        changed = true;
      } else if (local) {
        const login = await this.tv.login.load(local.id).catch(() => undefined);
        const newer = r.at > (local.at || 0);
        const differs = !login || login.server !== r.server || login.username !== r.username || login.password !== password;
        let took = false;
        if (password && (!login || (newer && differs))) {
          took = await this.tv.login.save(local.id, { server: r.server, username: r.username, password }).then(() => true, () => false);
        }
        if (took) {
          local.server = r.server;
          local.username = r.username;
          local.at = Math.max(local.at || 0, r.at);
          this.account.loginFromAccount(local.id);
          changed = true;
        } else if (!login && newer && (local.server !== r.server || local.username !== r.username)) {
          local.server = r.server;
          local.username = r.username;
          local.at = r.at;
          changed = true;
        }
      } else if (!r.removed) {
        const id = await ps.newId();
        if (password) await this.tv.login.save(id, { server: r.server, username: r.username, password }).catch(() => undefined);
        ps.list.push({ id, name: r.name, server: r.server, lastSynced: null, username: r.username, at: r.at });
        changed = true;
      }
    }
    for (const r of list) {
      if (r.removed && !ps.removed.some((x) => x.name === r.name && x.at >= r.at)) ps.noteRemoved(r.name, r.at);
    }
    await ps.save();
    if (!changed) return;
    this.account.tell();
    // the first start: Sign in gives way to the providers from the account
    if (hadNone && ps.list.length && !this.account.current && app.cur && app.cur.name === "signin") app.go("providers", undefined, true);
  }
}
