// The PC stand-ins' check page. Run by `npm run pc-check` (build/pc-check.mjs) in a hidden Edge.
// Automatic checks run on load and land in window.__auto; key presses sent by the runner are
// recorded in window.__keys; the USB file is driven by the runner through window.__usb.
// Only made-up logins are used here.

import type { KeyEvent, PlayerEvent } from "../../contract/platform";
import { hideSecrets } from "../common/errors";
import { createPcPlatform, recordedAnswer } from "../pc/index";
import { labelTracks, languageIn, languageName } from "../common/tracks";

interface Win extends Window {
  __auto?: { done: boolean; passed: string[]; failed: string[] };
  __keys?: KeyEvent[];
  __usb?: { read(): Promise<string>; write(text: string): Promise<void> };
  __life?: string[];
}
const win = window as Win;

const platform = createPcPlatform({ recordedAnswers: "/fixtures/", dbName: "iptviewer-pc-check" });
const passed: string[] = [];
const failed: string[] = [];
win.__auto = { done: false, passed, failed };

function ok(name: string, cond: boolean, detail = ""): void {
  (cond ? passed : failed).push(cond ? name : `${name}${detail ? ": " + detail : ""}`);
}
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
async function rejects(p: Promise<unknown>): Promise<{ kind?: string; message: string; status?: number } | null> {
  try {
    await p;
    return null;
  } catch (e) {
    return e as { kind?: string; message: string; status?: number };
  }
}

// Keys are recorded from the start, before any check runs.
win.__keys = [];
platform.remote.on((e) => win.__keys!.push(e));
win.__life = [];
platform.life.on((e) => win.__life!.push(e.type));
win.__usb = { read: () => platform.usb.readSettings(), write: (t) => platform.usb.writeSettings(t) };

async function checkPlayer(): Promise<void> {
  const p = platform.player;
  const events: PlayerEvent[] = [];
  const off = p.on((e) => events.push(e));

  await p.open("http://example.invalid/movie/tester/madeup123/1.mkv?duration=1.2", { startSeconds: 0 });
  await sleep(200);
  ok("player: loaded", events.some((e) => e.type === "loaded"));
  ok("player: duration", events.some((e) => e.type === "duration" && e.seconds === 1.2));
  ok("player: tracks", p.audioTracks().length === 3 && p.subtitleTracks().length === 1);
  const labels = p.audioTracks().map((t) => t.label).concat(p.subtitleTracks().map((t) => t.label)).join();
  ok("player: track labels", labels === "Arabic,English,Track 3,English", labels);
  p.selectAudio(2);
  ok("player: select audio", p.audioTracks().filter((t) => t.selected).map((t) => t.id).join() === "2");
  p.selectSubtitle(1);
  p.selectSubtitle(null);
  ok("player: subtitles off", !p.subtitleTracks().some((t) => t.selected));
  p.selectAudio(9);
  ok("player: unknown track is an error event", events.some((e) => e.type === "error"));
  p.pause();
  const at = p.position();
  await sleep(400);
  ok("player: paused holds position", p.isPaused() && Math.abs(p.position() - at) < 0.01);
  p.play();
  p.seekTo(0.2);
  ok("player: seekTo", Math.abs(p.position() - 0.2) < 0.05);
  p.seekBy(-10);
  ok("player: seekBy clamps at 0", p.position() === 0);
  await sleep(1700);
  const ended = events.filter((e) => e.type === "ended");
  ok("player: plays to the end", ended.length === 1 && ended[0].type === "ended" && ended[0].reason.kind === "finished", JSON.stringify(ended));
  ok("player: positions sent", events.filter((e) => e.type === "position").length >= 3);
  ok("player: closed after end", !p.isOpen());

  events.length = 0;
  await p.open("http://example.invalid/live/tester/madeup123/5.ts", { live: true });
  await sleep(150);
  ok("player: live has no length", p.duration() === undefined && !events.some((e) => e.type === "duration"));
  p.seekTo(100);
  ok("player: no seeking on live", p.position() < 1);
  p.stop();
  const stopped = events.filter((e) => e.type === "ended");
  ok("player: stop sends ended/stopped", stopped.length === 1 && stopped[0].type === "ended" && stopped[0].reason.kind === "stopped");

  events.length = 0;
  await p.open("http://example.invalid/x.ts?fail=1");
  await sleep(100);
  const err = events.filter((e) => e.type === "ended");
  ok("player: failing stream ends with error", err.length === 1 && err[0].type === "ended" && err[0].reason.kind === "error");

  events.length = 0;
  await p.open("http://example.invalid/subs.ts?duration=60");
  p.selectSubtitle(1);
  await sleep(400);
  const lines = events.filter((e) => e.type === "subtitle");
  ok("player: subtitle lines while on", lines.length >= 1 && lines[0].type === "subtitle" && lines[0].text === "Made-up subtitle line 1" && lines[0].durationMs > 0, JSON.stringify(lines));
  p.selectSubtitle(null);
  const last = events.filter((e) => e.type === "subtitle").pop();
  ok("player: subtitles off clears the line", !!last && last.type === "subtitle" && last.text === "");
  p.stop();

  events.length = 0;
  await p.open("http://example.invalid/a.ts?duration=60");
  await p.open("http://example.invalid/b.ts?duration=60");
  await sleep(100);
  ok("player: new open stops the old one", events.filter((e) => e.type === "ended").length === 1 && p.isOpen());
  p.stop();
  off();
}

async function checkStorage(): Promise<void> {
  const s = platform.storage;
  await s.removeProvider("p1");
  await s.removeProvider("p2");
  const bytes = new Uint8Array([1, 2, 3, 250]);
  await s.save("p1", "catalogue", bytes);
  await s.save("p1", "settings", '{"a":1}');
  await s.save("p2", "watchState", "[]");
  const back = await s.load("p1", "catalogue");
  ok("storage: bytes round trip", !!back && back instanceof Uint8Array && Array.prototype.join.call(back) === "1,2,3,250");
  ok("storage: text round trip", (await s.load("p1", "settings")) === '{"a":1}');
  ok("storage: missing is undefined", (await s.load("p2", "settings")) === undefined);
  ok("storage: providers", (await s.providers()).sort().join() === "p1,p2");
  await s.remove("p1", "settings");
  ok("storage: remove", (await s.load("p1", "settings")) === undefined);
  await s.removeProvider("p1");
  ok("storage: removeProvider", (await s.providers()).join() === "p2" && (await s.load("p1", "catalogue")) === undefined);
  await s.saveApp("lastProvider", "p2");
  ok("storage: app values", (await s.loadApp("lastProvider")) === "p2");
  await s.removeApp("lastProvider");
  ok("storage: app remove", (await s.loadApp("lastProvider")) === undefined);
  await s.removeProvider("p2");
}

async function checkNetwork(): Promise<void> {
  const n = platform.network;
  const login = "username=tester&password=madeup123";
  const text = await n.getText(`http://example.invalid/player_api.php?${login}`);
  ok("network: recorded account answer", text.indexOf('"user_info"') >= 0);
  const cats = await n.getText(`http://example.invalid/player_api.php?${login}&action=get_live_categories`);
  ok("network: recorded list answer", cats.indexOf("category_id") >= 0);
  ok("network: series_info maps", recordedAnswer("/f/", "http://x/player_api.php?a=1&action=get_series_info&series_id=3") === "/f/series_info.json");
  const bytes = await n.getBytes("/fixtures/account.json");
  ok("network: bytes", bytes instanceof Uint8Array && bytes.length > 100);

  n.hideInErrors(["tester", "madeup123"]);
  const e404 = await rejects(n.getText(`/missing?${login}`));
  ok("network: 404 is http", !!e404 && e404.kind === "http" && e404.status === 404, JSON.stringify(e404));
  ok("network: error has no login", !!e404 && e404.message.indexOf("madeup123") < 0 && e404.message.indexOf("tester") < 0);
  const slow = await rejects(n.getText("/slow", { timeoutMs: 300 }));
  ok("network: timeout", !!slow && slow.kind === "timeout", JSON.stringify(slow));
  const ctrl = new AbortController();
  const pending = n.getText("/slow", { signal: ctrl.signal });
  setTimeout(() => ctrl.abort(), 50);
  const ab = await rejects(pending);
  ok("network: abort", !!ab && ab.kind === "aborted", JSON.stringify(ab));
  const off = await rejects(n.getText("http://127.0.0.1:9/", { timeoutMs: 5000 }));
  ok("network: no server is offline", !!off && off.kind === "offline", JSON.stringify(off));
  const stall = await rejects(n.getText("/stall", { timeoutMs: 400 }));
  ok("network: stalled body times out", !!stall && stall.kind === "timeout", JSON.stringify(stall));

  // Online signal: the page pretends the connection drops and comes back.
  ok("network: online now", n.online());
  const changes: boolean[] = [];
  const offOnline = n.onOnlineChange((v) => changes.push(v));
  Object.defineProperty(navigator, "onLine", { configurable: true, get: () => false });
  window.dispatchEvent(new Event("offline"));
  window.dispatchEvent(new Event("offline"));
  ok("network: offline seen", !n.online() && changes.join() === "false", changes.join());
  Object.defineProperty(navigator, "onLine", { configurable: true, get: () => true });
  window.dispatchEvent(new Event("online"));
  ok("network: back online seen", n.online() && changes.join() === "false,true", changes.join());
  offOnline();
  delete (navigator as { onLine?: boolean }).onLine;

  // Track names.
  const named = labelTracks([
    { id: 0, kind: "audio", lang: "und", codec: "audio/mpeg", selected: true },
    { id: 1, kind: "audio", lang: "fr", selected: false },
    { id: 2, kind: "audio", lang: "fre", selected: false },
    { id: 3, kind: "audio", lang: "xyz", selected: false },
    { id: 4, kind: "audio", title: "Director's comments", selected: false },
    { id: 5, kind: "audio", title: "audio/mpeg", selected: false },
    { id: 0, kind: "subtitle", lang: "en-US", selected: false },
  ]).map((t) => t.label).join("|");
  ok("tracks: readable names", named === "Track 1|French 1|French 2|XYZ|Director's comments|Track 6|English", named);
  ok("tracks: language from JSON", languageIn('{"Language":"ara","fourCC":"mp4a"}') === "ara");
  ok("tracks: language from text", languageIn("track_lang=eng, channels=2") === "eng");
  ok("tracks: no language", languageIn('{"fourCC":"audio/mpeg"}') === undefined && languageName("und") === undefined);

  const hidden = hideSecrets("http://h:80/live/someone/secret9/12.ts and http://h/player_api.php?username=a&password=b");
  ok("network: addresses hidden", hidden.indexOf("someone") < 0 && hidden.indexOf("secret9") < 0 && hidden.indexOf("password=b") < 0, hidden);
}

async function checkLogin(): Promise<void> {
  const l = platform.login;
  ok("login: kind is browser", l.kind === "browser");
  await l.save("test", { server: "http://example.invalid:8080", username: "tester", password: "madeup123" });
  const back = await l.load("test");
  ok("login: round trip", !!back && back.username === "tester" && back.password === "madeup123");
  await l.remove("test");
  ok("login: remove", (await l.load("test")) === undefined);
}

function checkLife(): void {
  const life = platform.life;
  life.keepScreenOn(true);
  ok("life: keep screen on", document.documentElement.getAttribute("data-keep-screen-on") === "1");
  life.keepScreenOn(false);
  ok("life: screen saver allowed", document.documentElement.getAttribute("data-keep-screen-on") === "0");
  let exited = false;
  window.addEventListener("iptviewer-exit", () => (exited = true));
  life.exit();
  ok("life: exit event", exited);
  // Pretend the page was hidden and shown again.
  const doc = document as { hidden: boolean };
  Object.defineProperty(document, "hidden", { configurable: true, get: () => true });
  document.dispatchEvent(new Event("visibilitychange"));
  ok("life: background", !life.isForeground());
  Object.defineProperty(document, "hidden", { configurable: true, get: () => false });
  document.dispatchEvent(new Event("visibilitychange"));
  ok("life: foreground", life.isForeground() && win.__life!.join() === "background,foreground", win.__life!.join());
  void doc;
}

(async () => {
  for (const [name, run] of [
    ["player", checkPlayer],
    ["storage", checkStorage],
    ["network", checkNetwork],
    ["login", checkLogin],
    ["life", async () => checkLife()],
  ] as Array<[string, () => Promise<void>]>) {
    try {
      await run();
    } catch (e) {
      failed.push(`${name}: threw ${(e as Error).message}`);
    }
  }
  ok("usb: available", await platform.usb.available());
  await platform.remote.register();
  win.__auto!.done = true;
})();
