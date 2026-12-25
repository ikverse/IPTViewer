// IPTViewer on a TV: the joined app, the same on a Samsung TV (app/main.ts) and an LG TV
// (lg/app/main.ts), which each choose their own platform and call `boot`. The brain (WebAssembly in a Web Worker), the
// platform (the TV's parts, or the PC stand-ins in a PC browser) and the screens (ui/).
//
// Start-up: the brain is started first thing, so its WebAssembly loads while the first screen
// appears. Then the saved providers are read and the last one is opened: Home shows at once and
// fills in when its saved catalogue has loaded (search becomes ready a moment later, in the
// background). With no catalogue yet the sync screen follows; with no login, Choose a provider;
// with no provider at all, Sign in.
//
// In a PC browser (not a TV) the PC stand-ins are used. For tests:
//   index.html?recorded=<address of core/tests/fixtures>&db=<IndexedDB name>

import { createBrain } from "../core-wasm/client";
import type { Platform as TvPlatform } from "../contract/platform";
import { createPcPlatform } from "../platform/pc/index";
import { startUi } from "../ui/main.ts";
import { applyTextSize } from "../ui/screens/settings.ts";
import { fitStage } from "../ui/fit.ts";
import { app } from "../ui/app.ts";
import { Account } from "./account";
import { screenBrain } from "./adapter";
import { Backup } from "./backup";
import { Cloud } from "./cloud";
import { Details } from "./details";
import { Diagnostics } from "./diagnostics";
import { Matches } from "./matches";
import { Posters } from "./posters";
import { screenPlatform } from "./platform";
import { screenPlayer } from "./player";
import { Providers } from "./providers";
import { SETTINGS_KEY, asBytes, wireSaving } from "./saving";

/** The package's own version, put in by the build (config.xml on Samsung, appinfo.json on LG). */
declare const APP_VERSION: string;

/** Start-up times in milliseconds from the page's start (for the diagnostics screen). */
export const startTimes: { [step: string]: number } = {};
const t0 = window.performance && performance.timing ? performance.timing.navigationStart : Date.now();
const mark = (step: string) => (startTimes[step] = Date.now() - t0);

mark("script");
const core = createBrain("brain-worker.js");

export interface BootOptions {
  /** This TV's platform, or `null` when the page is not running on that TV (a PC browser). */
  tv(): TvPlatform | null;
  /** Whether this kind of TV lets apps use a USB stick (Export and Import settings). */
  usbFiles: boolean;
}

async function start(options: BootOptions): Promise<void> {
  const q = new URLSearchParams(location.search);
  const tv = options.tv() || createPcPlatform({ recordedAnswers: q.get("recorded") || undefined, dbName: q.get("db") || undefined });
  tv.remote.register().catch(() => undefined);

  const screen = screenPlatform(tv);
  const providers = new Providers(tv.storage);
  const account = new Account(core, tv, screen, providers);
  wireSaving(core, tv.storage, () => account.current);
  // Settings › Preferred audio and Subtitles by default, chosen when a stream's tracks arrive
  const prefs = () => core.settings().then((all) => {
    const value = (k: string) => (all.filter((s) => s.key === k)[0] || { value: "" }).value;
    return { audio: value("audio"), subs: value("subs") };
  });
  const player = screenPlayer(tv.player, tv.kind === "pc", prefs);
  const diagnostics = new Diagnostics(startTimes, account, tv.login.kind, () => screen.lastKey(), () => player.lastFailure());
  core.onTiming((t) => diagnostics.timing(t));
  const matches = new Matches(core, tv, account);
  const cloud = new Cloud(core, tv, account);
  // tests: a made-up server (in a PC browser the real services are never asked)
  const details = new Details(core, tv, account, tv.kind === "pc" ? q.get("details") : null);
  const brain = screenBrain({
    core, account, network: tv.network, playingLength: () => player.length(), version: APP_VERSION,
    posters: new Posters(core, tv, account), details, matches, backup: new Backup(core, tv, account), diagnostics, cloud,
    usbFiles: options.usbFiles,
  });

  await core.loadSettings(asBytes(await tv.storage.loadApp(SETTINGS_KEY)));
  await providers.load();
  // tests: a made-up account service (never the real one)
  if (tv.kind === "pc" && q.get("cloud")) await core.accountEndpoints(q.get("cloud"));
  await cloud.start();
  const last = (await providers.lastOpen()) || (providers.list.length ? providers.list[0].id : null);
  const hasLogin = !!last && !!(await tv.login.load(last).catch(() => undefined));
  const first = !last ? "signin" : hasLogin ? "home" : "providers";
  // opening the provider (its saved catalogue) runs while the first screen appears
  const opening = last && hasLogin ? account.open(last) : null;

  const stage = document.createElement("div");
  stage.id = "stage";
  // Settings › Text size, one of the settings shared with the PC (and the USB settings file)
  applyTextSize(stage, (await brain.settings()).textSize);
  document.body.appendChild(stage);
  // The stage widens on a wide screen (21:9, 32:9 monitors), as the PC app does. On the TV the
  // shape is taken once, at start: the TV's keyboard takes the lower half of the window while
  // it is open, and the app keeps its full size behind it. A PC window follows its shape.
  const tvShape = innerWidth / Math.max(1, innerHeight);
  const fit = () => fitStage(stage, tv.kind === "pc" ? innerWidth / Math.max(1, innerHeight) : tvShape, innerWidth);
  addEventListener("resize", fit);
  fit();
  const fonts = (document as Document & { fonts?: { load(f: string): Promise<unknown> } }).fonts;
  if (fonts) await fonts.load("600 24px Manrope").catch(() => undefined);

  startUi(stage, { brain, player, platform: screen }, first);
  const p = last ? providers.get(last) : undefined;
  if (p) app.setProvider(p.name);
  mark("firstScreen");
  account.startDaily();
  // after the first screen: the saved schedule, then the background downloads
  void matches.start();
  if (tv.kind !== "pc" || q.get("details")) void details.start();
  (window as unknown as { __ready: boolean }).__ready = true;

  if (opening) {
    const to = await opening;
    mark("catalogueReady");
    if (to === "sync") app.replace("sync", {});
    account.checkOpen();
  }
}

/** Starts the app on the TV `options.tv()` gives, or on the PC stand-ins. */
export function boot(options: BootOptions): void {
  start(options).catch((e) => {
    // no login can be in this: start-up reads no provider answer
    document.body.textContent = "IPTViewer could not start: " + (e && (e as Error).message ? (e as Error).message : String(e));
  });
}
