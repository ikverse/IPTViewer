// The LG TV's player: the page's own video element, which webOS plays in hardware (MPEG-TS,
// HLS, MKV, MP4, HEVC, AC3). LG has no player of its own for apps as Samsung's AVPlay is.
// The video is drawn full screen behind the page, so the page above it must be transparent
// where the video should show.
// Going to the background lets go of the stream (webOS takes the TV's decoder away from a
// hidden app); coming back opens it again at the same place.
// Untested on a TV so far: checked only in a PC browser. Unproven there: choosing between
// several audio tracks, and subtitles carried inside a stream.

import type { EndReason, OpenOptions, Player, PlayerEvent, Track, Unsubscribe } from "../../samsung/contract/platform";
import { finalAddress } from "../../samsung/platform/common/address";
import { hideSecrets } from "../../samsung/platform/common/errors";
import { Listeners } from "../../samsung/platform/common/listeners";
import { labelTracks, type RawTrack } from "../../samsung/platform/common/tracks";

const POSITION_EVERY_MS = 250;

/** The web engine's audio track list; LG's has it, a PC browser usually does not. */
interface AudioTrackLike {
  enabled: boolean;
  language?: string;
  label?: string;
}
interface AudioTrackListLike {
  readonly length: number;
  [index: number]: AudioTrackLike;
  addEventListener?(type: string, listener: () => void): void;
}

function errorText(code: number | undefined): string {
  if (code === 2) return "The stream could not be reached or the connection was lost.";
  if (code === 3 || code === 4) return "The TV cannot play this stream's format.";
  return "The stream could not be played.";
}

function cueText(cue: TextTrackCue | null | undefined): string {
  const text = cue ? (cue as unknown as { text?: string }).text : "";
  return String(text || "").replace(/<[^>]+>/g, "").replace(/\r\n?/g, "\n").trim();
}

export function createLgPlayer(): Player {
  const listeners = new Listeners<PlayerEvent>();
  const emit = (e: PlayerEvent) => listeners.emit(e);

  let open = false;
  let paused = false;
  let live = false;
  let url = "";
  let position = 0;
  let length: number | undefined;
  let tracks: Track[] = [];
  let subtitleId: number | null = null;
  let lastPositionAt = 0;
  let generation = 0;
  /** The stream is loading: nothing has played yet since `load()`. */
  let starting = false;
  let startAt = 0;
  /** This stream's link was looked up already: what was found, for the error's words. */
  let looked = false;
  let note = "";
  /** Let go of while the app is hidden. */
  let suspended = false;
  let video: HTMLVideoElement | null = null;
  let opened: (() => void) | null = null;

  const audioList = (v: HTMLVideoElement): AudioTrackListLike | undefined =>
    (v as unknown as { audioTracks?: AudioTrackListLike }).audioTracks;

  function safely(fn: () => void): boolean {
    try {
      fn();
      return true;
    } catch {
      return false;
    }
  }

  function settle(): void {
    const done = opened;
    opened = null;
    if (done) done();
  }

  function unload(): void {
    const v = video;
    if (!v) return;
    safely(() => v.pause());
    safely(() => {
      v.removeAttribute("src");
      v.load();
    });
  }

  function end(reason: EndReason): void {
    if (!open) return;
    open = false;
    suspended = false;
    starting = false;
    unload();
    emit({ type: "ended", reason });
    settle();
  }

  function sendPosition(force: boolean): void {
    const now = Date.now();
    if (!force && now - lastPositionAt < POSITION_EVERY_MS) return;
    lastPositionAt = now;
    emit({ type: "position", seconds: position });
  }

  function isSubtitle(t: TextTrack): boolean {
    return t.kind === "subtitles" || t.kind === "captions";
  }

  function readTracks(): void {
    const v = video;
    const list: RawTrack[] = [];
    if (v) {
      const audio = audioList(v);
      if (audio) {
        for (let i = 0; i < audio.length; i++) {
          const a = audio[i];
          const t: { id: number; kind: "audio"; selected: boolean; lang?: string; title?: string } = { id: i, kind: "audio", selected: !!a.enabled };
          if (a.language) t.lang = a.language;
          if (a.label) t.title = a.label;
          list.push(t);
        }
      }
      const text = v.textTracks;
      for (let i = 0; text && i < text.length; i++) {
        const s = text[i];
        if (!isSubtitle(s)) continue;
        const t: { id: number; kind: "subtitle"; selected: boolean; lang?: string; title?: string } = { id: i, kind: "subtitle", selected: subtitleId === i };
        if (s.language) t.lang = s.language;
        if (s.label) t.title = s.label;
        list.push(t);
      }
    }
    tracks = labelTracks(list);
  }

  /**
   * Subtitles: the chosen track is read but not drawn by the TV ("hidden"); each line is handed
   * to the screens, which draw it, as on Samsung. Every other track is switched off.
   */
  function applySubtitle(): void {
    const v = video;
    if (!v || !v.textTracks) return;
    for (let i = 0; i < v.textTracks.length; i++) {
      const s = v.textTracks[i];
      if (!isSubtitle(s)) continue;
      const on = subtitleId === i;
      safely(() => (s.mode = on ? "hidden" : "disabled"));
      s.oncuechange = on
        ? () => {
            if (!open || subtitleId !== i) return;
            const cue = s.activeCues && s.activeCues.length ? s.activeCues[0] : null;
            const text = cueText(cue);
            const ms = cue ? Math.max(0, (cue.endTime - cue.startTime) * 1000) : 0;
            emit({ type: "subtitle", text, durationMs: text ? Math.round(ms) : 0 });
          }
        : null;
    }
  }

  function tracksChanged(): void {
    if (!open || starting || suspended) return;
    readTracks();
    emit({ type: "tracks", tracks: tracks.slice() });
  }

  function getVideo(): HTMLVideoElement {
    if (video) return video;
    const v = document.createElement("video");
    v.id = "iptviewer-video";
    v.style.cssText = "position:fixed;left:0;top:0;width:100%;height:100%;z-index:-1;background:#000;";
    v.setAttribute("playsinline", "");

    v.addEventListener("loadedmetadata", () => {
      if (!open || suspended) return;
      if (!live && startAt > 0) safely(() => (v.currentTime = startAt));
      readLength();
    });
    v.addEventListener("durationchange", readLength);
    v.addEventListener("playing", () => {
      if (!open || suspended) return;
      if (starting) {
        starting = false;
        emit({ type: "loaded" });
        readTracks();
        applySubtitle();
        emit({ type: "tracks", tracks: tracks.slice() });
        // Pause pressed while the stream was still opening: honour it now.
        if (paused) safely(() => v.pause());
        emit({ type: "paused", paused });
        sendPosition(true);
        settle();
      }
      emit({ type: "buffering", buffering: false, percent: 100 });
    });
    v.addEventListener("waiting", () => {
      if (open && !suspended) emit({ type: "buffering", buffering: true });
    });
    v.addEventListener("timeupdate", () => {
      if (!open || suspended || starting) return;
      position = v.currentTime;
      sendPosition(false);
    });
    v.addEventListener("ended", () => {
      if (open && !suspended) end({ kind: "finished" });
    });
    v.addEventListener("error", () => {
      if (!open || suspended || !v.getAttribute("src")) return;
      const words = hideSecrets(errorText(v.error ? v.error.code : undefined));
      if (starting && !looked) return lookUp(words);
      end({ kind: "error", message: words + (note ? ` (${note})` : "") });
    });

    const audio = audioList(v);
    if (audio && audio.addEventListener) audio.addEventListener("addtrack", tracksChanged);
    if (v.textTracks && v.textTracks.addEventListener) v.textTracks.addEventListener("addtrack", tracksChanged);

    document.body.insertBefore(v, document.body.firstChild);
    video = v;
    return v;
  }

  function readLength(): void {
    const v = video;
    if (!v || !open || suspended || live) return;
    if (isFinite(v.duration) && v.duration > 0 && v.duration !== length) {
      length = v.duration;
      emit({ type: "duration", seconds: length });
    }
  }

  /** The stream would not start: the address its link redirects to is tried once. */
  function lookUp(words: string): void {
    const gen = generation;
    looked = true;
    finalAddress(url, live).then((f) => {
      if (gen !== generation || !open || suspended) return;
      note = f.note;
      if (f.address !== url) load(startAt, f.address);
      else end({ kind: "error", message: `${words} (${note})` });
    });
  }

  function load(from: number, address = url): void {
    const gen = generation;
    const v = getVideo();
    starting = true;
    startAt = from;
    emit({ type: "buffering", buffering: true, percent: 0 });
    v.src = address;
    let playing: Promise<void> | undefined;
    if (!safely(() => (playing = v.play()))) {
      end({ kind: "error", message: "The TV cannot play this stream's format." });
      return;
    }
    if (playing && playing.catch) {
      playing.catch((e: unknown) => {
        // "AbortError": a newer open() or stop() replaced this one. A format or network failure
        // also arrives as the element's own error, which ends playback with better words.
        const name = e && (e as { name?: string }).name;
        if (gen !== generation || !open || suspended || name === "AbortError") return;
        if (name === "NotAllowedError") end({ kind: "error", message: "The TV did not allow this stream to play." });
      });
    }
  }

  document.addEventListener("visibilitychange", () => {
    if (!open) return;
    if (document.hidden && !suspended) {
      suspended = true;
      unload();
    } else if (!document.hidden && suspended) {
      suspended = false;
      looked = false;
      note = "";
      load(live ? 0 : position);
    }
  });

  const player: Player = {
    open(address: string, options: OpenOptions = {}): Promise<void> {
      if (open) end({ kind: "stopped" });
      generation++;
      open = true;
      paused = false;
      suspended = false;
      live = !!options.live;
      url = address;
      looked = false;
      note = "";
      position = live ? 0 : options.startSeconds || 0;
      length = undefined;
      subtitleId = null;
      tracks = [];
      return new Promise<void>((resolve) => {
        opened = resolve;
        load(position);
      });
    },
    play() {
      if (!open || !paused) return;
      paused = false;
      const v = video;
      if (v && !starting && !suspended) {
        const p = v.play();
        if (p && p.catch) p.catch(() => undefined);
      }
      emit({ type: "paused", paused: false });
      sendPosition(true);
    },
    pause() {
      if (!open || paused) return;
      // Paused from now on for the app, even while the stream is still opening: the element is
      // paused as soon as it starts playing.
      paused = true;
      const v = video;
      if (v && !starting && !suspended) safely(() => v.pause());
      emit({ type: "paused", paused: true });
    },
    seekTo(seconds: number) {
      if (!open || live) return;
      const max = length === undefined ? seconds : Math.max(0, length - 1);
      const target = Math.max(0, Math.min(seconds, max));
      const v = video;
      if (starting || suspended) startAt = target;
      else if (v && !safely(() => (v.currentTime = target))) {
        emit({ type: "error", message: "Could not jump to that point." });
        return;
      }
      position = target;
      sendPosition(true);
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
      if (!open) return;
      const audio = video ? audioList(video) : undefined;
      if (!audio || !tracks.some((t) => t.kind === "audio" && t.id === id)) {
        emit({ type: "error", message: "That audio track could not be chosen." });
        return;
      }
      for (let i = 0; i < audio.length; i++) {
        const on = i === id;
        if (audio[i].enabled !== on) safely(() => (audio[i].enabled = on));
      }
      readTracks();
      emit({ type: "tracks", tracks: tracks.slice() });
    },
    selectSubtitle(id: number | null) {
      if (!open) return;
      if (id !== null && !tracks.some((t) => t.kind === "subtitle" && t.id === id)) {
        emit({ type: "error", message: "Those subtitles could not be chosen." });
        return;
      }
      subtitleId = id;
      applySubtitle();
      if (id === null) emit({ type: "subtitle", text: "", durationMs: 0 });
      readTracks();
      emit({ type: "tracks", tracks: tracks.slice() });
    },
    on(listener: (event: PlayerEvent) => void): Unsubscribe {
      return listeners.on(listener);
    },
  };
  return player;
}
