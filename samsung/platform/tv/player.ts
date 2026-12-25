// The TV's player: Samsung AVPlay (MPEG-TS, HLS, HEVC, AC3 in hardware).
// The video is drawn full screen behind the page by an <object type="application/avplayer">,
// so the page above it must be transparent where the video should show.
// Going to the background suspends AVPlay and coming back restores it, as Samsung asks.
// Untested on a TV so far: checked only against a fake AVPlay in a PC browser.

import type { EndReason, OpenOptions, Player, PlayerEvent, Track, Unsubscribe } from "../../contract/platform";
import { hideSecrets } from "../common/errors";
import { Listeners } from "../common/listeners";
import { labelTracks, languageIn, type RawTrack } from "../common/tracks";
import type { AVPlay, AVPlayTrackInfo } from "./samsung";

const POSITION_EVERY_MS = 250;

function errorText(eventType: string): string {
  const t = String(eventType || "");
  if (/CONNECTION_FAILED|NETWORK|STREAMING/.test(t)) return "The stream could not be reached or the connection was lost.";
  if (/NOT_?SUPPORTED|INVALID_URI|UNSUPPORTED/i.test(t)) return "The TV cannot play this stream's format.";
  if (/PERMISSION|NOT_PERMITTED/.test(t)) return "The TV did not allow this stream to play.";
  return "The stream could not be played.";
}

/** AVPlay's own name for a failure ("PLAYER_ERROR_CONNECTION_FAILED"). Only a plain name is
 *  taken, never its free text, which may carry the address. */
function codeOf(e: unknown): string {
  const t = typeof e === "string" ? e : String((e && (e as { name?: unknown }).name) || "");
  return /^[A-Za-z_]{3,60}$/.test(t) ? t : "";
}

/** Plain words, then the step that failed and AVPlay's name for it. */
function because(step: string, e: unknown): string {
  const code = codeOf(e);
  return hideSecrets(`${errorText(code)} (${step}${code ? " · " + code : ""})`);
}

function trackOf(info: AVPlayTrackInfo, selected: boolean): RawTrack | null {
  const kind = info.type === "AUDIO" ? "audio" : info.type === "TEXT" ? "subtitle" : null;
  if (!kind) return null;
  let extra: { fourCC?: string; title?: string; track_name?: string } = {};
  try {
    extra = JSON.parse(info.extra_info || "{}") || {};
  } catch {
    // Some streams send no or broken track details; the language is still looked for as text.
  }
  const lang = languageIn(info.extra_info);
  const title = extra.title || extra.track_name;
  const track: { id: number; kind: "audio" | "subtitle"; selected: boolean; lang?: string; codec?: string; title?: string } = {
    id: info.index,
    kind,
    selected,
  };
  if (lang) track.lang = lang;
  if (extra.fourCC) track.codec = extra.fourCC;
  if (title && typeof title === "string") track.title = title;
  return track;
}

export function createTvPlayer(avplay: AVPlay): Player {
  const listeners = new Listeners<PlayerEvent>();
  const emit = (e: PlayerEvent) => listeners.emit(e);

  let open = false;
  let paused = false;
  let live = false;
  let position = 0;
  let length: number | undefined;
  let subtitlesOff = true;
  let tracks: Track[] = [];
  let lastPositionAt = 0;
  let generation = 0;
  let suspended = false;
  /** what `safely` caught last */
  let caught: unknown = null;

  function ensureVideoObject(): void {
    if (document.getElementById("iptviewer-avplay")) return;
    const obj = document.createElement("object");
    obj.id = "iptviewer-avplay";
    obj.setAttribute("type", "application/avplayer");
    obj.style.cssText = "position:fixed;left:0;top:0;width:1920px;height:1080px;z-index:-1;";
    document.body.insertBefore(obj, document.body.firstChild);
  }

  function safely(fn: () => void): boolean {
    try {
      fn();
      return true;
    } catch (e) {
      caught = e;
      return false;
    }
  }

  function close(): void {
    safely(() => avplay.stop());
    safely(() => avplay.close());
  }

  function end(reason: EndReason): void {
    if (!open) return;
    open = false;
    suspended = false;
    close();
    emit({ type: "ended", reason });
  }

  function readTracks(): void {
    let all: AVPlayTrackInfo[] = [];
    let current: AVPlayTrackInfo[] = [];
    safely(() => (all = avplay.getTotalTrackInfo() || []));
    safely(() => (current = avplay.getCurrentStreamInfo() || []));
    const chosen = (type: string, index: number) => current.some((c) => c.type === type && c.index === index);
    const list: RawTrack[] = [];
    for (const info of all) {
      const sel = info.type === "TEXT" ? !subtitlesOff && chosen("TEXT", info.index) : chosen(info.type, info.index);
      const t = trackOf(info, sel);
      if (t) list.push(t);
    }
    tracks = labelTracks(list);
  }

  function stateIs(state: string): boolean {
    let s = "";
    safely(() => (s = avplay.getState()));
    return s === state;
  }

  /** Makes AVPlay really paused when the app is paused: pauses it if it is playing. */
  function holdPause(): void {
    if (!open || !paused) return;
    if (stateIs("PLAYING")) safely(() => avplay.pause());
  }

  function sendPosition(force: boolean): void {
    const now = Date.now();
    if (!force && now - lastPositionAt < POSITION_EVERY_MS) return;
    lastPositionAt = now;
    emit({ type: "position", seconds: position });
  }

  // Background and back: Samsung asks apps to suspend AVPlay when hidden and restore it after.
  document.addEventListener("visibilitychange", () => {
    if (!open) return;
    if (document.hidden && !suspended) {
      suspended = safely(() => avplay.suspend());
    } else if (!document.hidden && suspended) {
      suspended = false;
      if (!safely(() => avplay.restore())) end({ kind: "error", message: because("resuming", caught) });
    }
  });

  const player: Player = {
    open(url: string, options: OpenOptions = {}): Promise<void> {
      if (open) end({ kind: "stopped" });
      const gen = ++generation;
      ensureVideoObject();
      open = true;
      paused = false;
      live = !!options.live;
      position = live ? 0 : options.startSeconds || 0;
      length = undefined;
      subtitlesOff = true;
      tracks = [];
      let step = "opening";

      const ok = safely(() => {
        avplay.open(url);
        avplay.setListener({
          onbufferingstart: () => gen === generation && emit({ type: "buffering", buffering: true, percent: 0 }),
          onbufferingprogress: (p) => gen === generation && emit({ type: "buffering", buffering: true, percent: p }),
          onbufferingcomplete: () => {
            if (gen !== generation) return;
            emit({ type: "buffering", buffering: false, percent: 100 });
            if (paused) holdPause();
          },
          onstreamcompleted: () => gen === generation && end({ kind: "finished" }),
          oncurrentplaytime: (ms) => {
            if (gen !== generation || !open) return;
            // While paused the reported time stands still, whatever AVPlay sends; if AVPlay is
            // still playing (a pause given while it was loading or buffering), pause it again.
            if (paused) {
              holdPause();
              return;
            }
            position = ms / 1000;
            sendPosition(false);
          },
          onerror: (type) => gen === generation && end({ kind: "error", message: because(step, type) }),
          onevent: () => undefined,
          // AVPlay hands over each subtitle line; the screens draw it (see the contract).
          onsubtitlechange: (duration, text) => {
            if (gen !== generation || !open || subtitlesOff) return;
            emit({ type: "subtitle", text: String(text || "").replace(/\r\n?/g, "\n"), durationMs: Number(duration) || 0 });
          },
        });
        avplay.setDisplayRect(0, 0, 1920, 1080);
        avplay.setDisplayMethod("PLAYER_DISPLAY_MODE_LETTER_BOX");
      });
      if (!ok) {
        end({ kind: "error", message: because(step, caught) });
        return Promise.resolve();
      }
      step = "preparing";

      return new Promise<void>((resolve) => {
        avplay.prepareAsync(
          () => {
            if (gen !== generation || !open) return resolve();
            const ms = avplay.getDuration();
            if (!live && ms > 0) {
              length = ms / 1000;
              emit({ type: "duration", seconds: length });
            }
            safely(() => avplay.setSilentSubtitle(true));
            const start = () => {
              if (gen !== generation || !open) return resolve();
              step = "playing";
              if (!safely(() => avplay.play())) {
                end({ kind: "error", message: because(step, caught) });
                return resolve();
              }
              emit({ type: "loaded" });
              readTracks();
              emit({ type: "tracks", tracks: tracks.slice() });
              // Pause pressed while the stream was still opening: honour it now.
              if (paused) holdPause();
              emit({ type: "paused", paused });
              sendPosition(true);
              resolve();
            };
            if (!live && position > 0) avplay.seekTo(Math.round(position * 1000), start, start);
            else start();
          },
          (e) => {
            if (gen === generation) end({ kind: "error", message: because(step, e) });
            resolve();
          },
        );
      });
    },
    play() {
      if (!open || !paused) return;
      paused = false;
      // Fails harmlessly when AVPlay never paused (it is then already playing).
      if (stateIs("PAUSED")) safely(() => avplay.play());
      safely(() => (position = avplay.getCurrentTime() / 1000));
      emit({ type: "paused", paused: false });
      sendPosition(true);
    },
    pause() {
      if (!open || paused) return;
      // Paused from now on for the app, even if AVPlay is still opening or buffering and
      // ignores this: holdPause() repeats it as soon as AVPlay is really playing.
      paused = true;
      holdPause();
      emit({ type: "paused", paused: true });
    },
    seekTo(seconds: number) {
      if (!open || live) return;
      const max = length === undefined ? seconds : Math.max(0, length - 1);
      const target = Math.max(0, Math.min(seconds, max));
      const gen = generation;
      safely(() =>
        avplay.seekTo(
          Math.round(target * 1000),
          () => undefined,
          () => gen === generation && emit({ type: "error", message: "Could not jump to that point." }),
        ),
      );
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
      if (!tracks.some((t) => t.kind === "audio" && t.id === id) || !safely(() => avplay.setSelectTrack("AUDIO", id))) {
        emit({ type: "error", message: "That audio track could not be chosen." });
        return;
      }
      readTracks();
      emit({ type: "tracks", tracks: tracks.slice() });
    },
    selectSubtitle(id: number | null) {
      if (!open) return;
      if (id === null) {
        safely(() => avplay.setSilentSubtitle(true));
        subtitlesOff = true;
        emit({ type: "subtitle", text: "", durationMs: 0 });
      } else {
        if (!tracks.some((t) => t.kind === "subtitle" && t.id === id) || !safely(() => avplay.setSelectTrack("TEXT", id))) {
          emit({ type: "error", message: "Those subtitles could not be chosen." });
          return;
        }
        safely(() => avplay.setSilentSubtitle(false));
        subtitlesOff = false;
      }
      readTracks();
      emit({ type: "tracks", tracks: tracks.slice() });
    },
    on(listener: (event: PlayerEvent) => void): Unsubscribe {
      return listeners.on(listener);
    },
  };
  return player;
}
