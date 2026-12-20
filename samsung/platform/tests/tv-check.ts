// The TV parts' check page, against FAKE Samsung objects (webapis, tizen) made here.
// Run by `node build/tv-check.mjs` in a hidden Edge. It catches wiring mistakes in
// platform/tv/ only: whether the real TV behaves like these fakes is not tested.
// Only made-up logins are used here.

import type { KeyEvent, PlayerEvent } from "../../contract/platform";
import type { AVPlayListener, AVPlayState, AVPlayTrackInfo, FileHandle, FileSystemStorage } from "../tv/samsung";

interface Win extends Window {
  __auto?: { done: boolean; passed: string[]; failed: string[] };
  __keys?: KeyEvent[];
  webapis?: unknown;
  tizen?: unknown;
}
const win = window as Win;

// ---- Fakes ----------------------------------------------------------------------------------

const calls: string[] = [];
let listener: AVPlayListener = {};
let state: AVPlayState = "NONE";
let url = "";
let timeMs = 0;
let durationMs = 0;
let clock = 0;
let audio = 1;
let text = 3;
const TRACKS: AVPlayTrackInfo[] = [
  { index: 0, type: "VIDEO", extra_info: '{"fourCC":"H264"}' },
  { index: 1, type: "AUDIO", extra_info: '{"language":"ara","fourCC":"AAC"}' },
  { index: 2, type: "AUDIO", extra_info: '{"language":"eng","fourCC":"AC3"}' },
  { index: 3, type: "TEXT", extra_info: '{"track_lang":"eng"}' },
  // As the user's TV sent it: a format and no language.
  { index: 4, type: "AUDIO", extra_info: '{"fourCC":"audio/mpeg","language":"und"}' },
];
let ignorePause = false; // AVPlay ignoring a pause, as when it is still loading or buffering
function tick() {
  clearInterval(clock);
  clock = window.setInterval(() => {
    if (state !== "PLAYING") return;
    timeMs += 100;
    if (durationMs && timeMs >= durationMs) {
      timeMs = durationMs;
      clearInterval(clock);
      listener.onstreamcompleted && listener.onstreamcompleted();
      return;
    }
    listener.oncurrentplaytime && listener.oncurrentplaytime(timeMs);
  }, 100);
}
const avplay = {
  open(u: string) { if (/badformat/.test(u)) throw new Error("PLAYER_ERROR_INVALID_URI"); url = u; state = "IDLE"; timeMs = 0; calls.push("open"); },
  close() { state = "NONE"; clearInterval(clock); calls.push("close"); },
  prepareAsync(ok: () => void, err: (e: unknown) => void) {
    setTimeout(() => {
      if (/prepfail/.test(url)) return err(new Error("x"));
      const m = /duration=(\d+)/.exec(url);
      durationMs = /live/.test(url) ? 0 : m ? Number(m[1]) * 1000 : 600000;
      state = "READY";
      ok();
      if (/neterror/.test(url)) setTimeout(() => listener.onerror && listener.onerror("PLAYER_ERROR_CONNECTION_FAILED"), 50);
    }, 20);
  },
  setDisplayRect(x: number, y: number, w: number, h: number) { calls.push(`rect ${x},${y},${w},${h}`); },
  setDisplayMethod(m: string) { calls.push("method " + m); },
  setListener(l: AVPlayListener) { listener = l; },
  setBufferingParam() {},
  setStreamingProperty() {},
  play() { if (state !== "READY" && state !== "PAUSED") throw new Error("state"); state = "PLAYING"; tick(); },
  pause() { if (ignorePause) return; if (state !== "PLAYING") throw new Error("state"); state = "PAUSED"; calls.push("avplay pause"); },
  stop() { state = "IDLE"; clearInterval(clock); },
  seekTo(ms: number, ok?: () => void) { timeMs = ms; calls.push("seek " + ms); setTimeout(() => ok && ok(), 10); },
  getState: () => state,
  getCurrentTime: () => timeMs,
  getDuration: () => durationMs,
  getTotalTrackInfo: () => TRACKS,
  getCurrentStreamInfo: () => TRACKS.filter((t) => (t.type === "AUDIO" && t.index === audio) || (t.type === "TEXT" && t.index === text) || t.type === "VIDEO"),
  setSelectTrack(type: string, index: number) {
    if (!TRACKS.some((t) => t.type === type && t.index === index)) throw new Error("no track");
    if (type === "AUDIO") audio = index; else text = index;
  },
  setSilentSubtitle(s: boolean) { calls.push("silent " + s); },
  suspend() { calls.push("suspend"); },
  restore() { calls.push("restore"); },
};
let screenSaver = "unset";
const registered: string[] = [];
let exited = false;
const keyStore = new Map<string, string>();
let keymanagerRefuses = false;
const files = new Map<string, string>();
let usbSticks: FileSystemStorage[] = [];

win.webapis = {
  avplay,
  appcommon: {
    AppCommonScreenSaverState: { SCREEN_SAVER_OFF: 0, SCREEN_SAVER_ON: 1 },
    setScreenSaver(s: number, ok?: () => void) { screenSaver = s === 0 ? "off" : "on"; ok && ok(); },
  },
};
win.tizen = {
  tvinputdevice: {
    registerKeyBatch(names: string[], ok?: () => void) { registered.push(...names); ok && ok(); },
    getKey(name: string) { return name === "ChannelUp" ? { name, code: 427 } : null; },
  },
  application: { getCurrentApplication: () => ({ exit() { exited = true; }, hide() {} }) },
  keymanager: {
    saveData(name: string, raw: string, _p: string | null, ok?: () => void, err?: (e: unknown) => void) {
      if (keymanagerRefuses) return err && err(new Error("refused"));
      if (keyStore.has(name)) return err && err(new Error("exists"));
      keyStore.set(name, raw);
      ok && ok();
    },
    getData(a: { name: string }) { const v = keyStore.get(a.name); if (v === undefined) throw new Error("NotFound"); return v; },
    removeData(a: { name: string }) { if (!keyStore.delete(a.name)) throw new Error("NotFound"); },
  },
  filesystem: {
    listStorages(ok: (s: FileSystemStorage[]) => void) { setTimeout(() => ok(usbSticks.concat([{ label: "internal0", type: "INTERNAL", state: "MOUNTED" }])), 5); },
    pathExists: (p: string) => files.has(p),
    openFile(p: string, mode: string): FileHandle {
      if (mode === "r" && !files.has(p)) throw new Error("NotFound");
      if (mode === "w") files.set(p, "");
      return {
        readString: () => files.get(p) || "",
        writeString: (t: string) => { files.set(p, (files.get(p) || "") + t); return t.length; },
        close() {},
      };
    },
  },
};

// ---- Checks ---------------------------------------------------------------------------------

const passed: string[] = [];
const failed: string[] = [];
win.__auto = { done: false, passed, failed };
const ok = (name: string, cond: boolean, detail = "") => (cond ? passed : failed).push(cond ? name : `${name}: ${detail}`);
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

// Loaded after the fakes exist, as the real page loads webapis.js first.
import("../tv/index").then(async ({ createTvPlatform, isSamsungTv }) => {
  ok("tv: detected", isSamsungTv());
  const platform = createTvPlatform();
  ok("tv: kind", platform.kind === "tv");
  win.__keys = [];
  platform.remote.on((e) => win.__keys!.push(e));

  // Remote registration.
  await platform.remote.register();
  ok("remote: media, channel and number keys registered", ["MediaPlayPause", "ChannelUp", "ChannelDown", "0", "9", "MediaStop"].every((k) => registered.indexOf(k) >= 0), registered.join());

  // Player.
  const p = platform.player;
  const ev: PlayerEvent[] = [];
  p.on((e) => ev.push(e));
  await p.open("http://example.invalid/movie/tester/madeup123/1.ts?duration=1", { startSeconds: 0.3 });
  ok("player: video object behind the page", !!document.getElementById("iptviewer-avplay"));
  ok("player: full-screen rect", calls.indexOf("rect 0,0,1920,1080") >= 0);
  ok("player: started at the resume point", calls.indexOf("seek 300") >= 0, calls.join(" | "));
  ok("player: loaded and duration", ev.some((e) => e.type === "loaded") && ev.some((e) => e.type === "duration" && e.seconds === 1));
  ok("player: tracks read", p.audioTracks().length === 3 && p.subtitleTracks().length === 1 && p.audioTracks()[0].lang === "ara" && p.audioTracks()[1].codec === "AC3");
  const names = p.audioTracks().map((t) => t.label).concat(p.subtitleTracks().map((t) => t.label)).join();
  ok("player: readable track names", names === "Arabic,English,Track 3,English", names);
  ok("player: subtitles start off", !p.subtitleTracks().some((t) => t.selected));
  p.selectAudio(2);
  ok("player: audio chosen", p.audioTracks().filter((t) => t.selected).map((t) => t.id).join() === "2");
  listener.onsubtitlechange && listener.onsubtitlechange(1500, "Hidden while off", 0, null);
  ok("player: no subtitle lines while off", !ev.some((e) => e.type === "subtitle"));
  p.selectSubtitle(3);
  ok("player: subtitles on", p.subtitleTracks()[0].selected && calls.indexOf("silent false") >= 0);
  listener.onsubtitlechange && listener.onsubtitlechange(1500, "Made-up\r\nline", 0, null);
  const sub = ev.filter((e) => e.type === "subtitle");
  ok("player: subtitle line passed on", sub.length === 1 && sub[0].type === "subtitle" && sub[0].text === "Made-up\nline" && sub[0].durationMs === 1500, JSON.stringify(sub));
  p.selectSubtitle(null);
  ok("player: subtitles off", !p.subtitleTracks()[0].selected);
  const cleared = ev.filter((e) => e.type === "subtitle").pop();
  ok("player: subtitles off clears the line", !!cleared && cleared.type === "subtitle" && cleared.text === "");
  p.pause();
  ok("player: pause", p.isPaused() && ev.some((e) => e.type === "paused" && e.paused));
  p.play();
  // Background and back.
  Object.defineProperty(document, "hidden", { configurable: true, get: () => true });
  document.dispatchEvent(new Event("visibilitychange"));
  Object.defineProperty(document, "hidden", { configurable: true, get: () => false });
  document.dispatchEvent(new Event("visibilitychange"));
  ok("player: suspend and restore", calls.indexOf("suspend") >= 0 && calls.indexOf("restore") >= 0);
  await sleep(1200);
  const ends = ev.filter((e) => e.type === "ended");
  ok("player: plays to the end", ends.length === 1 && ends[0].type === "ended" && ends[0].reason.kind === "finished", JSON.stringify(ends));
  ok("player: positions sent", ev.filter((e) => e.type === "position").length >= 2);

  // Pause that holds: AVPlay ignores the pause at first, keeps playing and sending times.
  ev.length = 0;
  await p.open("http://example.invalid/movie/tester/madeup123/2.ts?duration=60");
  await sleep(250);
  ignorePause = true;
  p.pause();
  const held = p.position();
  await sleep(350);
  ok("player: paused time stands still while AVPlay still sends times", p.position() === held && avplay.getState() === "PLAYING", `${held} -> ${p.position()}, ${avplay.getState()}`);
  ignorePause = false;
  await sleep(250);
  ok("player: pause given again once AVPlay plays", avplay.getState() === "PAUSED" && p.position() === held, avplay.getState());
  p.play();
  await sleep(250);
  ok("player: play resumes from AVPlay's time", !p.isPaused() && avplay.getState() === "PLAYING" && p.position() > held);
  // Pause pressed while the stream is still opening.
  ev.length = 0;
  const opening = p.open("http://example.invalid/movie/tester/madeup123/3.ts?duration=60");
  p.pause();
  await opening;
  ok("player: pause while opening holds", p.isPaused() && avplay.getState() === "PAUSED" && ev.some((e) => e.type === "paused" && e.paused), avplay.getState());
  p.stop();

  ev.length = 0;
  await p.open("http://example.invalid/live/tester/madeup123/5.ts", { live: true });
  ok("player: live has no length", p.duration() === undefined && !ev.some((e) => e.type === "duration"));
  p.stop();
  ok("player: stop", ev.some((e) => e.type === "ended" && e.reason.kind === "stopped") && !p.isOpen());

  ev.length = 0;
  await p.open("http://example.invalid/neterror.ts");
  await sleep(120);
  const ne = ev.filter((e) => e.type === "ended");
  ok("player: network error in plain words", ne.length === 1 && ne[0].type === "ended" && ne[0].reason.kind === "error" && /connection/.test(ne[0].reason.message), JSON.stringify(ne));
  ev.length = 0;
  await p.open("http://example.invalid/prepfail.ts");
  ok("player: failed open", ev.some((e) => e.type === "ended" && e.reason.kind === "error"));
  ev.length = 0;
  await p.open("http://example.invalid/badformat.ts");
  ok("player: refused address", ev.some((e) => e.type === "ended" && e.reason.kind === "error"));

  // App life.
  platform.life.keepScreenOn(true);
  ok("life: screen saver off", screenSaver === "off");
  platform.life.keepScreenOn(false);
  ok("life: screen saver on", screenSaver === "on");
  platform.life.exit();
  ok("life: exit", exited);

  // Login storage.
  const l = platform.login;
  ok("login: secure when the TV allows it", l.kind === "secure");
  const login = { server: "http://example.invalid:8080", username: "tester", password: "madeup123" };
  await l.save("prov/1", login);
  await l.save("prov/1", { ...login, password: "madeup456" });
  const back = await l.load("prov/1");
  ok("login: saved over in Key Manager", !!back && back.password === "madeup456" && keyStore.size === 1);
  ok("login: not in private storage", !localStorage.getItem("iptviewer.login.prov/1"));
  await l.remove("prov/1");
  ok("login: removed", (await l.load("prov/1")) === undefined && keyStore.size === 0);
  keymanagerRefuses = true;
  await l.save("p2", login);
  ok("login: falls back to private storage", l.kind === "private" && !!(await l.load("p2")));
  await l.remove("p2");
  localStorage.removeItem("iptviewer.keymanager-unusable");

  // USB file.
  ok("usb: no stick", !(await platform.usb.available()));
  usbSticks = [{ label: "removable_sda1", type: "EXTERNAL", state: "MOUNTED" }];
  ok("usb: stick found", await platform.usb.available());
  let missing = "";
  await platform.usb.readSettings().catch((e: Error) => (missing = e.message));
  ok("usb: missing file in plain words", /There is no IPTViewer-settings.json/.test(missing), missing);
  await platform.usb.writeSettings('{"made_up":1}');
  ok("usb: written at the stick's top", files.get("removable_sda1/IPTViewer-settings.json") === '{"made_up":1}');
  await platform.usb.writeSettings('{"made_up":2}');
  ok("usb: written over", (await platform.usb.readSettings()) === '{"made_up":2}');

  win.__auto!.done = true;
}).catch((e: Error) => {
  failed.push("page: " + e.message);
  win.__auto!.done = true;
});
