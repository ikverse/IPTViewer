/**
 * What the TV platform offers the screens (Session B). See docs/samsung-architecture.md, section 4.
 *
 * The screens never touch `tizen`, `webapis`, `fetch` or IndexedDB directly: they receive one
 * `Platform` object and use only what is typed here. On the TV it is backed by AVPlay, IndexedDB,
 * `fetch` and the TV's key and power APIs; in a PC browser by stand-ins (HTML video or a fake
 * clock, the browser's IndexedDB, the keyboard, page visibility, a file picker).
 *
 * Conventions:
 * - Times are seconds (floating point).
 * - Every `on...` call returns a function that removes the listener.
 * - Calls that can fail reject with a `PlatformError`; its `message` is plain words for the user
 *   and never contains a login or a stream address with a login in it.
 */

/** Removes a listener added with an `on...` call. */
export type Unsubscribe = () => void;

/** Why a platform call failed. `message` is plain words, safe to show and to log. */
export interface PlatformError extends Error {
  readonly kind: PlatformErrorKind;
  readonly message: string;
}

export type PlatformErrorKind =
  /** No answer within the time allowed. */
  | "timeout"
  /** No network, or the server could not be reached. */
  | "offline"
  /** The server answered with an error status (see `NetworkError.status`). */
  | "http"
  /** The request was cancelled with its `AbortSignal`. */
  | "aborted"
  /** Storage is full or not allowed. */
  | "storage"
  /** The feature does not exist on this TV (for example no USB stick). */
  | "unavailable"
  /** The player could not open or play the stream. */
  | "player"
  | "other";

// ---------------------------------------------------------------------------------------------
// Player
// ---------------------------------------------------------------------------------------------

export type TrackKind = "audio" | "subtitle";

/** One audio or subtitle track of the current stream. */
export interface Track {
  /** Unique per kind within the current stream. Pass it to `selectAudio` / `selectSubtitle`. */
  readonly id: number;
  readonly kind: TrackKind;
  /**
   * A readable name to show as it is: the language's name ("Arabic", "English"), else the
   * stream's own title, else "Track 1", "Track 2" (numbered per kind). Two tracks with the same
   * name are numbered ("English 1", "English 2").
   */
  readonly label: string;
  /** Language code as the stream gives it (for example `ara`, `eng`), if any. */
  readonly lang?: string;
  /** The stream's own title for the track, if any. */
  readonly title?: string;
  /** Codec name if the player reports it (for example `AC3`, `AAC`). */
  readonly codec?: string;
  readonly selected: boolean;
}

/** Why playback ended. */
export type EndReason =
  /** The end of the stream was reached. */
  | { readonly kind: "finished" }
  /** `stop()` or a new `open()` replaced it. */
  | { readonly kind: "stopped" }
  /** Playback failed; `message` says why in plain words. */
  | { readonly kind: "error"; readonly message: string };

/** Something that happened in the player. Same shape as the PC player's events. */
export type PlayerEvent =
  /** The stream was opened and is about to play. */
  | { readonly type: "loaded" }
  /** Current position. Sent about 4 times a second while playing, and after each seek. */
  | { readonly type: "position"; readonly seconds: number }
  /** The length is known. Live channels never send this. */
  | { readonly type: "duration"; readonly seconds: number }
  | { readonly type: "paused"; readonly paused: boolean }
  /** Waiting for the network (`true`) or playing again (`false`). */
  | { readonly type: "buffering"; readonly buffering: boolean; readonly percent?: number }
  /** New stream, or the selection changed. Carries the full list of both kinds. */
  | { readonly type: "tracks"; readonly tracks: readonly Track[] }
  /** Playback ended. After this the player is idle until the next `open()`. */
  | { readonly type: "ended"; readonly reason: EndReason }
  /**
   * A subtitle line to show now, while subtitles are on. The TV's player does not draw
   * subtitles itself: the screens draw `text` over the video, keep it for `durationMs`, and
   * replace it when the next line comes. An empty `text` clears the line. Lines may contain
   * line breaks ("\n"). Sent with an empty `text` when subtitles are turned off.
   */
  | { readonly type: "subtitle"; readonly text: string; readonly durationMs: number }
  /** An error that does not end playback (for example a track could not be chosen). */
  | { readonly type: "error"; readonly message: string };

export interface OpenOptions {
  /** Where to start, in seconds. Default 0. Ignored for live channels. */
  readonly startSeconds?: number;
  /** A live channel: no length, no seeking. Lets the TV player tune its buffering. */
  readonly live?: boolean;
}

/**
 * The video player. One per app; video is drawn full screen behind the page, so the screens
 * draw their controls over it and keep the page background transparent while it plays.
 */
export interface Player {
  /** Opens a stream and starts playing it. Replaces any stream already open. */
  open(url: string, options?: OpenOptions): Promise<void>;
  play(): void;
  pause(): void;
  /** Jumps to a time. Clamped to the stream. Does nothing on live channels. */
  seekTo(seconds: number): void;
  /** Moves by a number of seconds (negative goes back). */
  seekBy(deltaSeconds: number): void;
  /** Stops and closes the stream. Sends `ended` with reason `stopped`. */
  stop(): void;

  /** Current position in seconds (0 when nothing is open). */
  position(): number;
  /** Length in seconds, or `undefined` for live channels or when not yet known. */
  duration(): number | undefined;
  isPaused(): boolean;
  /** True while a stream is open (playing, paused or buffering). */
  isOpen(): boolean;

  audioTracks(): readonly Track[];
  subtitleTracks(): readonly Track[];
  /** Chooses an audio track by its `id`. */
  selectAudio(id: number): void;
  /** Chooses a subtitle track by its `id`, or `null` to turn subtitles off. */
  selectSubtitle(id: number | null): void;

  on(listener: (event: PlayerEvent) => void): Unsubscribe;
}

// ---------------------------------------------------------------------------------------------
// Storage
// ---------------------------------------------------------------------------------------------

/**
 * What is kept per provider. The brain decides the contents; storage only keeps them.
 * `catalogue` is bytes; the others are text (JSON written by the brain).
 */
export type StoreKey = "catalogue" | "watchState" | "settings";

/** A provider's own id, chosen by the brain (never the login itself). */
export type ProviderId = string;

/** The app's saved data on the TV (IndexedDB), kept per provider. */
export interface Storage {
  /** Saves bytes (`catalogue`) or text (the others). Replaces what was there. */
  save(provider: ProviderId, key: "catalogue", value: Uint8Array): Promise<void>;
  save(provider: ProviderId, key: "watchState" | "settings", value: string): Promise<void>;
  /** Reads what was saved, or `undefined` if nothing was. */
  load(provider: ProviderId, key: "catalogue"): Promise<Uint8Array | undefined>;
  load(provider: ProviderId, key: "watchState" | "settings"): Promise<string | undefined>;
  remove(provider: ProviderId, key: StoreKey): Promise<void>;

  /** Providers that have anything saved. */
  providers(): Promise<ProviderId[]>;
  /** Removes everything saved for one provider (its login is removed through `LoginStore`). */
  removeProvider(provider: ProviderId): Promise<void>;

  /** App-wide values not tied to a provider (for example the last provider used). */
  saveApp(key: string, value: string): Promise<void>;
  loadApp(key: string): Promise<string | undefined>;
  removeApp(key: string): Promise<void>;
}

// ---------------------------------------------------------------------------------------------
// Network
// ---------------------------------------------------------------------------------------------

export interface RequestOptions {
  /** Milliseconds before giving up with kind `timeout`. Default 30000. */
  readonly timeoutMs?: number;
  /** Cancels the request; it then fails with kind `aborted`. */
  readonly signal?: AbortSignal;
  readonly headers?: Readonly<Record<string, string>>;
  /** `getText` only: called with the bytes received so far as the answer arrives (where the
   *  web engine cannot read an answer in parts, once at the end). */
  readonly onBytes?: (received: number) => void;
}

export interface NetworkError extends PlatformError {
  readonly kind: "timeout" | "offline" | "http" | "aborted" | "other";
  /** The HTTP status when `kind` is `http`. */
  readonly status?: number;
}

/** GET requests for the provider's lists and the poster lookups. Fails with a `NetworkError`. */
/** An answer to `send`: its status and text, whatever the status. */
export interface SendAnswer {
  readonly status: number;
  readonly body: string;
}

export interface Network {
  getText(url: string, options?: RequestOptions): Promise<string>;
  getBytes(url: string, options?: RequestOptions): Promise<Uint8Array>;
  /**
   * A request with a body (the IPTViewer account: POST and PATCH, 2026-12-19). Unlike
   * `getText`, an error status is an answer, not a failure: the caller reads it. Fails only
   * when no answer came (kinds `timeout`, `offline`, `aborted`).
   */
  send(method: string, url: string, body: string, options?: RequestOptions): Promise<SendAnswer>;
  /**
   * Words to hide in every error message from now on (the login's user name and password).
   * The platform also hides the user and password parts of any Xtream address on its own.
   */
  hideInErrors(secrets: readonly string[]): void;
  /** Whether the device has a network connection now (the browser's own online signal). */
  online(): boolean;
  /** Called with `false` when the connection is lost and `true` when it comes back. */
  onOnlineChange(listener: (online: boolean) => void): Unsubscribe;
}

// ---------------------------------------------------------------------------------------------
// Remote
// ---------------------------------------------------------------------------------------------

export type RemoteKey =
  | "up" | "down" | "left" | "right"
  | "ok"
  | "back"
  | "playPause" | "play" | "pause" | "stop" | "rewind" | "fastForward"
  | "channelUp" | "channelDown"
  /** Next / Previous: headphones' and the remote's track buttons (not in the mockup) */
  | "next" | "previous"
  | "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9";

/**
 * A key from the remote.
 *
 * OK is special: a short press sends one `ok` with `hold: false` when it is let go; holding it
 * for `HOLD_OK_MS` sends one `ok` with `hold: true` at that moment, and nothing when it is let
 * go. So the screens see either a short OK or a hold, never both.
 * Every other key is sent when pressed, and again with `repeat: true` while held.
 */
export interface KeyEvent {
  readonly key: RemoteKey;
  /** The key is held down and the TV is repeating it (never set for `ok`). */
  readonly repeat: boolean;
  /** OK was held (see above). Always false for other keys. */
  readonly hold: boolean;
}

/** How long OK must be held to count as a hold, in milliseconds (a type only: no runtime value). */
export type HOLD_OK_MS = 550;

export interface Remote {
  /** Tells the TV to send the media, channel and number keys to the app. Call once at start. */
  register(): Promise<void>;
  on(listener: (event: KeyEvent) => void): Unsubscribe;
}

// ---------------------------------------------------------------------------------------------
// Login storage
// ---------------------------------------------------------------------------------------------

/** A provider's login. Typed by the user on the sign-in screen; never logged or shown. */
export interface Login {
  readonly server: string;
  readonly username: string;
  readonly password: string;
}

/**
 * Where logins are kept. `secure` is Samsung's secure key storage; `private` is the app's own
 * storage on the TV, which other apps cannot read; `browser` is the PC stand-in (test logins only).
 */
export type LoginStoreKind = "secure" | "private" | "browser";

export interface LoginStore {
  readonly kind: LoginStoreKind;
  save(provider: ProviderId, login: Login): Promise<void>;
  load(provider: ProviderId): Promise<Login | undefined>;
  remove(provider: ProviderId): Promise<void>;
}

// ---------------------------------------------------------------------------------------------
// App life
// ---------------------------------------------------------------------------------------------

export type AppLifeEvent =
  /** The app went to the background (Home key, another app, TV off). Save and pause now. */
  | { readonly type: "background" }
  /** The app is in front again. */
  | { readonly type: "foreground" };

export interface AppLife {
  on(listener: (event: AppLifeEvent) => void): Unsubscribe;
  /** Closes the app (after "Press Back again to exit"). */
  exit(): void;
  /** Keeps the screen saver off (`true`, while something plays) or lets it run again. */
  keepScreenOn(on: boolean): void;
  /** True while the app is in front. */
  isForeground(): boolean;
}

// ---------------------------------------------------------------------------------------------
// USB file (Export / Import settings)
// ---------------------------------------------------------------------------------------------

/** The settings file's name on the stick (a type only: no runtime value). */
export type SETTINGS_FILE_NAME = "IPTViewer-settings.json";

export interface UsbFile {
  /**
   * Whether export and import can work now: `true` when the TV allows it and a stick is in.
   * When the TV never allows it, this is always `false` and the screens leave the buttons out.
   */
  available(): Promise<boolean>;
  /** Reads `IPTViewer-settings.json` from the stick. Fails with kind `unavailable` if absent. */
  readSettings(): Promise<string>;
  /** Writes `IPTViewer-settings.json` to the stick, replacing an older one. */
  writeSettings(text: string): Promise<void>;
}

// ---------------------------------------------------------------------------------------------
// Everything together
// ---------------------------------------------------------------------------------------------

/** What the screens receive. On the TV from `createTvPlatform()`, on the PC from `createPcPlatform()`. */
export interface Platform {
  /** `tv` on the Samsung TV, `pc` for the browser stand-ins. */
  readonly kind: "tv" | "pc";
  readonly player: Player;
  readonly storage: Storage;
  readonly network: Network;
  readonly remote: Remote;
  readonly login: LoginStore;
  readonly life: AppLife;
  readonly usb: UsbFile;
}
