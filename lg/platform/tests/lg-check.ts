// The checks of LG's TV parts that a PC browser can run (build/lg-check.mjs runs them in a
// hidden Edge): the remote's key codes, holding OK, the login storage, the absent USB stick,
// and the player's answers to a stream that cannot be opened. Playing a real stream, audio
// tracks and subtitles need an LG TV and are not checked here.

import type { KeyEvent, PlayerEvent } from "../../../samsung/contract/platform";
import { createLgPlatform } from "../index";

const lines: string[] = [];
let failed = 0;
function check(what: string, ok: boolean, detail = ""): void {
  if (!ok) failed++;
  lines.push((ok ? "ok    " : "FAILED ") + what + (detail ? "  (" + detail + ")" : ""));
}
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

function press(type: "keydown" | "keyup", keyCode: number): void {
  const e = new KeyboardEvent(type, { bubbles: true, cancelable: true });
  Object.defineProperty(e, "keyCode", { get: () => keyCode });
  document.dispatchEvent(e);
}

async function run(): Promise<void> {
  const tv = createLgPlatform();
  check("the platform says it is a TV", tv.kind === "tv");

  // ---- remote
  const keys: KeyEvent[] = [];
  await tv.remote.register();
  tv.remote.on((e) => keys.push(e));
  const table: [number, string][] = [
    [37, "left"], [38, "up"], [39, "right"], [40, "down"], [461, "back"], [415, "play"], [19, "pause"], [413, "stop"],
    [412, "rewind"], [417, "fastForward"], [33, "channelUp"], [34, "channelDown"], [48, "0"], [57, "9"],
  ];
  for (const [code, name] of table) {
    keys.length = 0;
    press("keydown", code);
    press("keyup", code);
    check(`key ${code} is ${name}`, keys.length === 1 && keys[0].key === name && !keys[0].hold, JSON.stringify(keys));
  }
  keys.length = 0;
  press("keydown", 10009);
  check("Samsung's Back code (10009) is not a key here", keys.length === 0);
  keys.length = 0;
  press("keydown", 13);
  press("keyup", 13);
  check("a short OK is one ok", keys.length === 1 && keys[0].key === "ok" && !keys[0].hold, JSON.stringify(keys));
  keys.length = 0;
  press("keydown", 13);
  await sleep(700);
  press("keyup", 13);
  check("holding OK is one held ok", keys.length === 1 && keys[0].key === "ok" && keys[0].hold, JSON.stringify(keys));

  // ---- login storage (a made-up login)
  check("logins are kept in the app's private storage", tv.login.kind === "private");
  const login = { server: "http://provider.test:8080", username: "tester", password: "made-up-pass-123" };
  await tv.login.save("p1", login);
  const back = await tv.login.load("p1");
  check("a saved login is read back", !!back && back.server === login.server && back.username === login.username && back.password === login.password);
  await tv.login.remove("p1");
  check("a removed login is gone", (await tv.login.load("p1")) === undefined);

  // ---- USB
  check("no USB stick for apps", (await tv.usb.available()) === false);
  let refused = "";
  await tv.usb.writeSettings("{}").catch((e) => (refused = e.kind));
  check("writing to a stick is refused as unavailable", refused === "unavailable", refused);

  // ---- storage and app life
  await tv.storage.saveApp("lg-check", "1");
  check("app values are saved", (await tv.storage.loadApp("lg-check")) === "1");
  await tv.storage.removeApp("lg-check");
  check("the app is in front", tv.life.isForeground() === !document.hidden);

  // ---- player: a stream that is not there
  const events: PlayerEvent[] = [];
  tv.player.on((e) => events.push(e));
  check("nothing is open at first", !tv.player.isOpen() && tv.player.position() === 0);
  const opening = tv.player.open("/no-such-stream/tester/made-up-pass-123/1.ts", { live: true });
  check("open() marks the player open", tv.player.isOpen());
  tv.player.pause();
  check("pause while opening is kept", tv.player.isPaused());
  await Promise.race([opening, sleep(8000)]);
  const ended = events.filter((e) => e.type === "ended")[0];
  check("a missing stream ends with an error", !!ended && ended.type === "ended" && ended.reason.kind === "error", JSON.stringify(events.map((e) => e.type)));
  check("the error's words carry no login", !!ended && ended.type === "ended" && ended.reason.kind === "error" && !/made-up-pass|tester/.test(ended.reason.message));
  check("the player is closed after the error", !tv.player.isOpen() && tv.player.duration() === undefined);
  check("the video element sits behind the page", !!document.getElementById("iptviewer-video"));

  // ---- player: stop while opening
  events.length = 0;
  const second = tv.player.open("/no-such-stream/2.m3u8", { startSeconds: 30 });
  check("a movie starts from its resume point", tv.player.position() === 30);
  tv.player.stop();
  await Promise.race([second, sleep(3000)]);
  const stopped = events.filter((e) => e.type === "ended")[0];
  check("stop() ends with reason stopped", !!stopped && stopped.type === "ended" && stopped.reason.kind === "stopped", JSON.stringify(events.map((e) => e.type)));
  await sleep(500);
  check("no error follows a stop", events.filter((e) => e.type === "ended").length === 1);

  // ---- player: a link that redirects to another server (the look-up's answer is made up)
  const realFetch = window.fetch;
  const source = () => (document.getElementById("iptviewer-video") as HTMLVideoElement).getAttribute("src");
  const sources: (string | null)[] = [];
  const watch = new MutationObserver(() => { if (source() && sources[sources.length - 1] !== source()) sources.push(source()); });
  watch.observe(document.getElementById("iptviewer-video")!, { attributes: true });
  const link = "/no-such-stream/tester/made-up-pass-123/3.ts";
  for (const to of ["/no-such-final/token-abc/3.m3u8", ""]) {
    let asked = 0;
    events.length = 0;
    sources.length = 0;
    window.fetch = (() => { asked++; return Promise.resolve({ ok: true, status: 200, redirected: !!to, url: to || link }); }) as unknown as typeof fetch;
    await Promise.race([tv.player.open(link, { live: true }), sleep(8000)]);
    await sleep(50);
    const ends = events.filter((e) => e.type === "ended");
    const words = ends[0] && ends[0].type === "ended" && ends[0].reason.kind === "error" ? ends[0].reason.message : "";
    check(to ? "a stream that fails is tried once more where its link leads" : "without a redirect it is not tried again", asked === 1 && sources.join() === (to ? [link, to].join() : link), JSON.stringify(sources));
    check("it ends once, saying what the link did, without the address", ends.length === 1 && words.indexOf(to ? "link redirected" : "no redirect") > 0 && !/tester|made-up|token-abc/.test(words), words);
  }
  watch.disconnect();
  window.fetch = realFetch;
}

run()
  .catch((e) => check("the checks ran to the end", false, String(e && (e as Error).message ? (e as Error).message : e)))
  .then(() => {
    const out = document.createElement("pre");
    out.id = "result";
    out.textContent = lines.join("\n") + `\n${failed ? "FAILED" : "PASSED"}: ${lines.length - failed} of ${lines.length}`;
    document.body.appendChild(out);
    document.title = failed ? "FAILED" : "PASSED";
    // build/lg-check.mjs waits for this
    fetch("/result", { method: "POST", body: out.textContent || "" }).catch(() => undefined);
  });
