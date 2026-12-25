// The screens' Player (ui/services.ts) over the TV platform's player (AVPlay on the TV, the
// fake clock or a <video> on the PC): its events, its audio and subtitle tracks by their
// readable names (`label`), and the subtitle lines the screens draw over the video.

import type { Player as TvPlayer, Track } from "../contract/platform";
import type { Player, PlayerEvent, Tracks } from "../ui/services.ts";

/** "ar", "en" or null: the PC's rule (pc/crates/app/src/playback.rs, `lang_of`). */
function langOf(t: Track): "ar" | "en" | null {
  const l = (t.lang || "").toLowerCase();
  const title = (t.title || "").toLowerCase();
  if (["ar", "ara", "arb", "arabic"].indexOf(l) >= 0 || title.indexOf("arabic") >= 0 || title.indexOf("عربي") >= 0) return "ar";
  if (["en", "eng", "english"].indexOf(l) >= 0 || title.indexOf("english") >= 0) return "en";
  return null;
}

/** The track a setting asks for ("Arabic", "English"); null for "Original" or none. */
function preferred(list: readonly Track[], setting: string): Track | null {
  const want = setting === "Arabic" ? "ar" : setting === "English" ? "en" : null;
  if (!want) return null;
  return list.filter((t) => langOf(t) === want)[0] || null;
}

/** Preferred audio and Subtitles by default, from Settings. */
export type TrackPrefs = () => Promise<{ audio: string; subs: string }>;

/** An Xtream live address: /live/<user>/<pass>/<id>.<ext>. Live streams have no length. */
const isLive = (url: string) => /\/live\//.test(url);

/** What was asked for, without the address: "movie .m3u8". */
function kindOfUrl(url: string): string {
  const kind = /\/(live|movie|series)\//.exec(url), ext = /\.([a-z0-9]{2,5})$/i.exec(url.split("?")[0]);
  return (kind ? kind[1] : "stream") + (ext ? " ." + ext[1].toLowerCase() : "");
}

/** The screens' player, and the last failure for Settings › Diagnostics ("" when none). */
export interface WatchedPlayer extends Player {
  lastFailure(): string;
}

export function screenPlayer(p: TvPlayer, standIn: boolean, prefs: TrackPrefs): WatchedPlayer {
  const fns: { [e: string]: (() => void)[] } = {};
  const fire = (e: PlayerEvent) => (fns[e] || []).forEach((f) => f());
  const subFns: ((text: string, ms: number) => void)[] = [];
  let len = 0;
  let opening = 0;
  let failed = false;
  let reason = "", asked = "", last = "";
  /** the settings' tracks are chosen once per stream, at its first track list (as on the PC) */
  let prefsDone = true;

  function fail(why: string): void {
    failed = true;
    reason = why;
    const t = new Date(), two = (n: number) => (n < 10 ? "0" : "") + n;
    last = `${two(t.getHours())}:${two(t.getMinutes())} · ${asked} · ${why || "no reason given"}`;
    fire("error");
  }

  function applyPrefs(mine: number): void {
    prefs().then((want) => {
      if (mine !== opening) return;
      const a = preferred(p.audioTracks(), want.audio);
      if (a && !a.selected) p.selectAudio(a.id);
      const subs = p.subtitleTracks();
      if (want.subs === "Off") {
        if (subs.some((t) => t.selected)) p.selectSubtitle(null);
      } else {
        const s = preferred(subs, want.subs);
        if (s && !s.selected) p.selectSubtitle(s.id);
      }
    }, () => undefined);
  }

  p.on((ev) => {
    switch (ev.type) {
      case "position":
      case "paused":
        fire("time");
        break;
      case "duration":
        len = ev.seconds;
        fire("time");
        break;
      case "buffering":
        fire(ev.buffering ? "buffering" : "time");
        break;
      case "ended":
        if (ev.reason.kind === "finished") fire("ended");
        else if (ev.reason.kind === "error" && !failed) fail(ev.reason.message);
        break;
      case "tracks":
        if (!prefsDone) {
          prefsDone = true;
          applyPrefs(opening);
        }
        break;
      case "subtitle":
        subFns.forEach((f) => f(ev.text, ev.durationMs));
        break;
    }
  });

  const pick = (list: readonly Track[]) => list.map((t) => ({ id: t.id, label: t.label }));
  const length = () => p.duration() || len;

  return {
    standIn,
    open(url, start, length0) {
      const mine = ++opening;
      len = length0;
      failed = false;
      reason = "";
      asked = kindOfUrl(url);
      prefsDone = false;
      fire("buffering");
      p.open(url, { startSeconds: start, live: isLive(url) }).catch(() => {
        if (mine !== opening || failed) return;
        fail("");
      });
    },
    play: () => p.play(),
    pause: () => p.pause(),
    paused: () => p.isPaused(),
    seek: (sec) => p.seekTo(sec),
    stop() {
      opening++;
      p.stop();
    },
    position: () => p.position(),
    length,
    tracks(): Tracks {
      const a = p.audioTracks(), s = p.subtitleTracks();
      const on = a.filter((t) => t.selected)[0];
      const sub = s.filter((t) => t.selected)[0];
      return { audio: pick(a), subs: pick(s), audioOn: on ? on.id : a.length ? a[0].id : 0, subsOn: sub ? sub.id : null };
    },
    setAudio: (id) => p.selectAudio(id),
    setSubs: (id) => p.selectSubtitle(id),
    why: () => reason,
    lastFailure: () => last,
    on(e, f) {
      (fns[e] = fns[e] || []).push(f);
    },
    onSubtitle(f) {
      subFns.push(f);
    },
  };
}
