// The PC stand-in for the TV's player.
//
// - An address ending in .mp4, .webm or .ogg (a file a PC browser can play) plays in an HTML
//   video element drawn full screen behind the page, as AVPlay is on the TV.
// - Any other address (an IPTV stream, which PC browsers cannot play) runs on a fake clock with
//   made-up tracks: Arabic and English audio, English subtitles. It "plays" in real time.
//   Optional query parts for tests: `duration=<seconds>` (else 600, or none when `live`),
//   `fail=1` (ends with an error after loading), `buffer=<ms>` (buffers that long first).

import type { EndReason, OpenOptions, Player, PlayerEvent, Track, Unsubscribe } from "../../contract/platform";
import { hideSecrets } from "../common/errors";
import { Listeners } from "../common/listeners";
import { labelTracks } from "../common/tracks";

// Labelled as on the TV: "Arabic", "English", and "Track 3" for the one with no language.
const FAKE_TRACKS: Track[] = labelTracks([
  { id: 1, kind: "audio", lang: "ara", codec: "AAC", selected: true },
  { id: 2, kind: "audio", lang: "eng", codec: "AC3", selected: false },
  { id: 3, kind: "audio", codec: "audio/mpeg", selected: false },
  { id: 1, kind: "subtitle", lang: "eng", selected: false },
]);

const TICK_MS = 250;

function param(url: string, name: string): string | undefined {
  const m = new RegExp("[?&]" + name + "=([^&#]*)").exec(url);
  return m ? decodeURIComponent(m[1]) : undefined;
}

export function createPcPlayer(): Player {
  const listeners = new Listeners<PlayerEvent>();
  const emit = (e: PlayerEvent) => listeners.emit(e);

  let open = false;
  let paused = false;
  let live = false;
  let position = 0;
  let length: number | undefined;
  let tracks: Track[] = [];
  let timer = 0;
  let lastTick = 0;
  let lastLine = -1;
  let generation = 0; // a newer open() makes older timers do nothing
  let video: HTMLVideoElement | null = null;

  function end(reason: EndReason): void {
    if (!open) return;
    open = false;
    clearInterval(timer);
    if (video) {
      video.pause();
      video.removeAttribute("src");
      video.load();
    }
    emit({ type: "ended", reason });
  }

  function startClock(): void {
    clearInterval(timer);
    lastTick = Date.now();
    timer = window.setInterval(() => {
      const now = Date.now();
      if (!paused) {
        position += (now - lastTick) / 1000;
        if (length !== undefined && position >= length) {
          position = length;
          emit({ type: "position", seconds: position });
          end({ kind: "finished" });
          return;
        }
        emit({ type: "position", seconds: position });
        // Made-up subtitle lines, one every 2 seconds while subtitles are on.
        const line = Math.floor(position / 2);
        if (line !== lastLine && tracks.some((t) => t.kind === "subtitle" && t.selected)) {
          emit({ type: "subtitle", text: `Made-up subtitle line ${line + 1}`, durationMs: 1500 });
        }
        lastLine = line;
      }
      lastTick = now;
    }, TICK_MS);
  }

  function getVideo(): HTMLVideoElement {
    if (video) return video;
    const v = document.createElement("video");
    v.style.cssText = "position:fixed;left:0;top:0;width:100%;height:100%;z-index:-1;background:#000;";
    v.addEventListener("timeupdate", () => {
      if (open) {
        position = v.currentTime;
        emit({ type: "position", seconds: position });
      }
    });
    v.addEventListener("durationchange", () => {
      if (open && isFinite(v.duration)) {
        length = v.duration;
        emit({ type: "duration", seconds: length });
      }
    });
    v.addEventListener("waiting", () => open && emit({ type: "buffering", buffering: true }));
    v.addEventListener("playing", () => open && emit({ type: "buffering", buffering: false }));
    v.addEventListener("ended", () => end({ kind: "finished" }));
    v.addEventListener("error", () => end({ kind: "error", message: "This video could not be played." }));
    document.body.insertBefore(v, document.body.firstChild);
    video = v;
    return v;
  }

  const player: Player = {
    async open(url: string, options: OpenOptions = {}): Promise<void> {
      if (open) end({ kind: "stopped" });
      const gen = ++generation;
      open = true;
      paused = false;
      live = !!options.live;
      position = live ? 0 : options.startSeconds || 0;
      length = undefined;

      if (/\.(mp4|webm|ogg)(\?|#|$)/i.test(url)) {
        tracks = [];
        const v = getVideo();
        v.src = url;
        v.currentTime = position;
        try {
          await v.play();
        } catch {
          end({ kind: "error", message: hideSecrets("This video could not be played.") });
          return;
        }
        emit({ type: "loaded" });
        return;
      }

      // Fake clock.
      const bufferMs = Number(param(url, "buffer") || 0);
      const d = param(url, "duration");
      length = live ? undefined : d ? Number(d) : 600;
      tracks = FAKE_TRACKS.map((t) => ({ ...t }));
      await new Promise((r) => setTimeout(r, 30));
      if (gen !== generation || !open) return;
      emit({ type: "buffering", buffering: true, percent: 0 });
      if (bufferMs) await new Promise((r) => setTimeout(r, bufferMs));
      if (gen !== generation || !open) return;
      if (param(url, "fail")) {
        end({ kind: "error", message: "The stream could not be opened." });
        return;
      }
      emit({ type: "loaded" });
      if (length !== undefined) emit({ type: "duration", seconds: length });
      emit({ type: "tracks", tracks: tracks.slice() });
      emit({ type: "buffering", buffering: false, percent: 100 });
      emit({ type: "paused", paused: false });
      startClock();
    },
    play() {
      if (!open || !paused) return;
      paused = false;
      lastTick = Date.now();
      if (video && video.src) video.play().catch(() => undefined);
      emit({ type: "paused", paused: false });
    },
    pause() {
      if (!open || paused) return;
      paused = true;
      if (video && video.src) video.pause();
      emit({ type: "paused", paused: true });
    },
    seekTo(seconds: number) {
      if (!open || live) return;
      const max = length === undefined ? seconds : length;
      position = Math.max(0, Math.min(seconds, max));
      if (video && video.src) video.currentTime = position;
      emit({ type: "position", seconds: position });
    },
    seekBy(delta: number) {
      player.seekTo(position + delta);
    },
    stop() {
      generation++;
      end({ kind: "stopped" });
    },
    position: () => (open ? position : 0),
    duration: () => (open ? length : undefined),
    isPaused: () => paused,
    isOpen: () => open,
    audioTracks: () => tracks.filter((t) => t.kind === "audio"),
    subtitleTracks: () => tracks.filter((t) => t.kind === "subtitle"),
    selectAudio(id: number) {
      select("audio", id);
    },
    selectSubtitle(id: number | null) {
      select("subtitle", id);
    },
    on(listener: (event: PlayerEvent) => void): Unsubscribe {
      return listeners.on(listener);
    },
  };

  function select(kind: "audio" | "subtitle", id: number | null): void {
    if (!open) return;
    if (id !== null && !tracks.some((t) => t.kind === kind && t.id === id)) {
      emit({ type: "error", message: "That track is not in this stream." });
      return;
    }
    tracks = tracks.map((t) => (t.kind === kind ? { ...t, selected: t.id === id } : t));
    emit({ type: "tracks", tracks: tracks.slice() });
    if (kind === "subtitle") {
      lastLine = -1; // the current line shows at once
      if (id === null) emit({ type: "subtitle", text: "", durationMs: 0 });
    }
  }

  return player;
}
