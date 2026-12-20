// The parts of Samsung's TV functions (`webapis`, from $WEBAPIS/webapis/webapis.js) and Tizen's
// (`tizen`) that the platform uses, typed from Samsung's API reference pages:
//   developer.samsung.com/smarttv/develop/api-references/samsung-product-api-references/avplay-api.html
//   .../samsung-product-api-references/appcommon-api.html
//   .../tizen-web-device-api-references/{tvinputdevice,application,keymanager,filesystem}-api.html
// Only what is used is typed. Both objects are missing in a PC browser.

export type AVPlayState = "NONE" | "IDLE" | "READY" | "PLAYING" | "PAUSED";
export type AVPlayTrackType = "VIDEO" | "AUDIO" | "TEXT";

export interface AVPlayTrackInfo {
  index: number;
  type: AVPlayTrackType;
  /** JSON text, for example {"language":"eng","channels":"2","fourCC":"AAC"}. */
  extra_info: string;
}

export interface AVPlayListener {
  onbufferingstart?(): void;
  onbufferingprogress?(percent: number): void;
  onbufferingcomplete?(): void;
  onstreamcompleted?(): void;
  /** Current time in milliseconds. */
  oncurrentplaytime?(ms: number): void;
  onerror?(eventType: string): void;
  onevent?(eventType: string, eventData: string): void;
  onsubtitlechange?(duration: number, text: string, type: number, attributes: unknown): void;
  ondrmevent?(drmEvent: string, drmData: unknown): void;
}

export interface AVPlay {
  open(url: string): void;
  close(): void;
  prepareAsync(onSuccess: () => void, onError: (e: unknown) => void): void;
  setDisplayRect(x: number, y: number, width: number, height: number): void;
  setDisplayMethod(method: string): void;
  setListener(listener: AVPlayListener): void;
  setBufferingParam(option: string, unit: string, amount: number): void;
  setStreamingProperty(type: string, value: string): void;
  play(): void;
  pause(): void;
  stop(): void;
  seekTo(ms: number, onSuccess?: () => void, onError?: (e: unknown) => void): void;
  getState(): AVPlayState;
  getCurrentTime(): number;
  getDuration(): number;
  getTotalTrackInfo(): AVPlayTrackInfo[];
  getCurrentStreamInfo(): AVPlayTrackInfo[];
  setSelectTrack(type: AVPlayTrackType, index: number): void;
  setSilentSubtitle(silent: boolean): void;
  suspend(): void;
  restore(url?: string, resumeTimeMs?: number, prepare?: boolean): void;
}

export interface AppCommon {
  AppCommonScreenSaverState: { SCREEN_SAVER_OFF: number; SCREEN_SAVER_ON: number };
  setScreenSaver(state: number, onSuccess?: () => void, onError?: (e: unknown) => void): void;
}

export interface WebApis {
  avplay: AVPlay;
  appcommon: AppCommon;
}

export interface TvInputDevice {
  registerKeyBatch(keyNames: string[], onSuccess?: () => void, onError?: (e: unknown) => void): void;
  getKey(keyName: string): { name: string; code: number } | null;
}

export interface TizenApplication {
  getCurrentApplication(): { exit(): void; hide(): void };
}

export interface KeyManagerAlias {
  name: string;
  packageId?: string;
}

export interface KeyManager {
  saveData(name: string, rawData: string, password: string | null, onSuccess?: () => void, onError?: (e: unknown) => void): void;
  getData(alias: KeyManagerAlias, password?: string | null): string;
  removeData(alias: KeyManagerAlias): void;
}

export interface FileSystemStorage {
  label: string;
  type: "INTERNAL" | "EXTERNAL";
  state: "MOUNTED" | "REMOVED" | "UNMOUNTABLE";
}

export interface FileHandle {
  readString(count?: number, inputEncoding?: string): string;
  writeString(text: string, outputEncoding?: string): number;
  close(): void;
}

export interface FileSystemManager {
  listStorages(onSuccess: (storages: FileSystemStorage[]) => void, onError?: (e: unknown) => void): void;
  openFile(path: string, openMode: "r" | "rw" | "rwo" | "w" | "a"): FileHandle;
  pathExists(path: string): boolean;
}

export interface Tizen {
  tvinputdevice: TvInputDevice;
  application: TizenApplication;
  keymanager?: KeyManager;
  filesystem?: FileSystemManager;
}

/** Samsung's and Tizen's objects, if this page runs on a TV. */
export function samsungApis(): { webapis?: WebApis; tizen?: Tizen } {
  const w = window as unknown as { webapis?: WebApis; tizen?: Tizen };
  return { webapis: w.webapis, tizen: w.tizen };
}
