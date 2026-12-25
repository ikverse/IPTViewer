// The brain's Web Worker: loads the WebAssembly (pkg/, made by build.mjs) and answers the
// messages client.ts sends. esbuild bundles it into dist/brain-worker.js, a plain script
// (Chromium 69 has no module workers); the .wasm sits next to it in dist/.
//
// Messages in:  { id, method, args }                     (args: the contract call's arguments)
//               { init: { wasmUrl } }                    (optional, before anything else)
// Messages out: { id, ok, ms } | { id, err: BrainError, ms }   (ms: the brain's own time)
//               { save: { what: "library" | "settings" | "matches", bytes } }
//
// The login stays in the WebAssembly's memory. Nothing here logs a message or an answer:
// stream and request addresses carry the login.

import init, { Core } from "./pkg/iptviewer_core_wasm.js";

/** The default place of the .wasm: next to this script. */
export const WASM_FILE = "iptviewer_core_wasm_bg.wasm";

type Saves = { library?: string; settings?: string; matches?: string };
type Answer = { ok?: unknown; err?: { kind: string; message: string }; saves?: Saves };
export type Reply = { ok?: unknown; err?: { kind: string; message: string }; saves: { what: "library" | "settings" | "matches"; bytes: Uint8Array }[] };

const encoder = new TextEncoder();
const decoder = new TextDecoder();

function toText(b: unknown): string | null {
  return b instanceof Uint8Array ? decoder.decode(b) : null;
}

/** ProviderLibrary[] with their bytes as text, as the WebAssembly reads them. */
function othersAsText(others: unknown): { name: string; library: string | null }[] {
  if (!Array.isArray(others)) return [];
  return others.map((o: { name: string; library: Uint8Array | null }) => ({ name: o.name, library: toText(o.library) }));
}

function nowSeconds(): number {
  return Math.floor(Date.now() / 1000);
}

/**
 * One call: runs it in the WebAssembly and turns text back into bytes where the contract
 * has bytes. Exported so the Node tests run the same code as the TV.
 */
export function handle(core: Core, method: string, args: unknown[]): Reply {
  let a: Answer;
  switch (method) {
    case "readList":
      a = JSON.parse(core.read_list(String(args[0]), String(args[1])));
      break;
    case "readEpisodes":
      a = JSON.parse(core.read_episodes(String(args[0]), String(args[1])));
      break;
    case "saveCatalogue": {
      const bytes = core.save_catalogue();
      a = bytes.length ? { ok: bytes } : { err: { kind: "no-catalogue", message: "There is no catalogue yet. Sync the provider's lists first." } };
      break;
    }
    case "loadCatalogue":
      a = JSON.parse(core.load_catalogue(args[0] as Uint8Array));
      break;
    case "loadDetails":
      core.load_details(String(args[0] || ""));
      a = {};
      break;
    case "detailsText":
      a = { ok: core.details_text() };
      break;
    case "readRatings":
      a = JSON.parse(core.read_ratings(args[0] as Uint8Array));
      break;
    case "readAccount":
    case "providerLine":
      // the brain needs the time to tell whether the account has ended
      a = JSON.parse(core.call(method, JSON.stringify([args[0], args[1], nowSeconds()])));
      break;
    case "loadLibrary":
    case "loadSettings":
      a = JSON.parse(core.call(method, JSON.stringify([toText(args[0])])));
      break;
    case "exportSettings":
      a = JSON.parse(core.call(method, JSON.stringify([args[0], othersAsText(args[1])])));
      break;
    case "previewImport":
    case "mergeImport":
      a = JSON.parse(core.call(method, JSON.stringify([args[0], args[1], othersAsText(args[2])])));
      if (method === "mergeImport" && a.ok) {
        const r = a.ok as { lines: string[]; settings: string; libraries: { name: string; library: string }[] };
        a.ok = { lines: r.lines, settings: encoder.encode(r.settings), libraries: r.libraries.map((l) => ({ name: l.name, library: encoder.encode(l.library) })) };
      }
      break;
    default:
      a = JSON.parse(core.call(method, JSON.stringify(args)));
  }
  const saves: Reply["saves"] = [];
  if (a.saves && a.saves.library !== undefined) saves.push({ what: "library", bytes: encoder.encode(a.saves.library) });
  if (a.saves && a.saves.settings !== undefined) saves.push({ what: "settings", bytes: encoder.encode(a.saves.settings) });
  if (a.saves && a.saves.matches !== undefined) saves.push({ what: "matches", bytes: encoder.encode(a.saves.matches) });
  return a.err ? { err: a.err, saves } : { ok: a.ok === undefined ? null : a.ok, saves };
}

// ---------------------------------------------------------------------------------------
// The worker itself (not run when the Node tests import this file).

export interface Scope {
  postMessage(message: unknown, transfer?: ArrayBuffer[]): void;
  onmessage: ((e: MessageEvent) => void) | null;
}

declare const importScripts: unknown;

/** Answers messages on `scope` (the worker; the Node tests pass a stand-in). */
export function start(scope: Scope): void {
  let core: Core | null = null;
  let wasmUrl = WASM_FILE;
  const waiting: { id: number; method: string; args: unknown[] }[] = [];
  // the newest search waits one turn, so a newer one arriving meanwhile overtakes it
  let search: { id: number; query: string } | null = null;

  const send = (id: number, r: Reply, ms: number): void => {
    for (const s of r.saves) scope.postMessage({ save: s }, [s.bytes.buffer as ArrayBuffer]);
    const bytes = r.ok instanceof Uint8Array ? [r.ok.buffer as ArrayBuffer] : [];
    scope.postMessage(r.err ? { id, err: r.err, ms } : { id, ok: r.ok, ms }, bytes);
  };

  // Once a catalogue is ready the search index is made when the brain has been quiet for a
  // while, so Home does not wait for it (a search before then makes it at once).
  let warm: ReturnType<typeof setTimeout> | null = null;
  let warmWanted = false;
  const warmLater = (): void => {
    if (warm !== null) clearTimeout(warm);
    warm = null;
    if (!warmWanted) return;
    warm = setTimeout(() => {
      warm = null;
      warmWanted = false;
      if (core) core.call("warmSearch", "[]");
    }, 1500);
  };

  const timed = (method: string, args: unknown[]): { r: Reply; ms: number } => {
    const t = Date.now();
    let r: Reply;
    try {
      r = handle(core as Core, method, args);
    } catch (e) {
      r = { err: { kind: "invalid", message: "The brain stopped on this call." }, saves: [] };
    }
    return { r, ms: Date.now() - t };
  };

  const run = (id: number, method: string, args: unknown[]): void => {
    if (!core) return void waiting.push({ id, method, args });
    if (method === "search") {
      if (search) scope.postMessage({ id: search.id, ok: null }); // overtaken
      search = { id, query: String(args[0]) };
      setTimeout(() => {
        if (!search || search.id !== id || !core) return;
        search = null;
        const { r, ms } = timed("search", args);
        send(id, r, ms);
        warmLater();
      }, 0);
      return;
    }
    const { r, ms } = timed(method, args);
    if ((method === "loadCatalogue" || method === "buildCatalogue") && !r.err && r.ok !== null) warmWanted = true;
    send(id, r, ms);
    warmLater();
  };

  // A second way to the .wasm, tried only when the first fails: some TVs (LG) refuse `fetch`
  // for a file inside the app but allow an old-style request for it.
  const byRequest = (why: unknown): Promise<unknown> => {
    if (typeof XMLHttpRequest !== "function") return Promise.reject(why);
    return new Promise<ArrayBuffer>((resolve, reject) => {
      const x = new XMLHttpRequest();
      x.open("GET", wasmUrl);
      x.responseType = "arraybuffer";
      // a file inside the app answers with status 0
      x.onload = () => (x.response && (x.status === 200 || x.status === 0) ? resolve(x.response as ArrayBuffer) : reject(why));
      x.onerror = () => reject(why);
      x.send();
    }).then((bytes) => init({ module_or_path: bytes }));
  };

  let loading: Promise<void> | null = null;
  const load = (): Promise<void> =>
    loading ||
    (loading = init({ module_or_path: wasmUrl }).catch(byRequest).then(
      () => {
        core = new Core();
        for (const w of waiting.splice(0)) run(w.id, w.method, w.args);
      },
      () => {
        // without its WebAssembly the brain answers every call with this
        for (const w of waiting.splice(0)) scope.postMessage({ id: w.id, err: { kind: "invalid", message: "The app's brain could not be loaded." } });
        loading = null;
      },
    ));

  scope.onmessage = (e: MessageEvent) => {
    const m = e.data as { id: number; method: string; args: unknown[]; init?: { wasmUrl: string } };
    if (m.init) {
      wasmUrl = m.init.wasmUrl || WASM_FILE;
      void load();
      return;
    }
    run(m.id, m.method, m.args || []);
    void load();
  };

  // Start loading the WebAssembly at once, not at the first call; the turn's wait lets an
  // init message sent with the worker's start (createBrain) name another file first.
  setTimeout(() => void load(), 0);
}

if (typeof importScripts === "function") start(self as unknown as Scope);
