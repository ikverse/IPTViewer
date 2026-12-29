// The main-thread side of the brain: gives the app and the screens the `Brain` of
// samsung/contract/brain.d.ts, each call a message to the worker (worker.ts) and a Promise.
//
//   import { createBrain } from "../core-wasm/client";
//   const brain = createBrain("brain-worker.js");
//
// Calls that fail reject with a BrainError ({ kind, message }), whose message never carries
// the login.

import type { Brain, BrainError, SaveEvent } from "../contract/brain";

type Pending = { method: string; sent: number; resolve: (v: unknown) => void; reject: (e: BrainError) => void };

/** How long one call took: inside the brain, and from sending it to its answer. */
export type CallTiming = { method: string; brainMs: number; totalMs: number };

/** Not in the contract: for speed tests, to tell the brain's time from waiting. */
export interface BrainTiming {
  onTiming(listener: (t: CallTiming) => void): void;
}

type WorkerLike = { postMessage(m: unknown, transfer?: Transferable[]): void; onmessage: ((e: MessageEvent) => void) | null };

/**
 * Starts the brain's worker. `workerUrl`: the bundled worker (dist/brain-worker.js);
 * `wasmUrl`: its .wasm, when not next to the worker.
 */
export function createBrain(workerUrl: string, wasmUrl?: string): Brain & BrainTiming {
  const worker = new Worker(workerUrl);
  if (wasmUrl) worker.postMessage({ init: { wasmUrl } });
  return brainOver(worker);
}

/** The Brain over a worker already started (tests pass their own). */
export function brainOver(worker: WorkerLike): Brain & BrainTiming {
  let next = 1;
  const pending = new Map<number, Pending>();
  const listeners: ((e: SaveEvent) => void)[] = [];
  const timings: ((t: CallTiming) => void)[] = [];

  worker.onmessage = (e: MessageEvent) => {
    const m = e.data as { id?: number; ok?: unknown; err?: BrainError; save?: SaveEvent; ms?: number };
    if (m.save) {
      for (const l of listeners) l(m.save);
      return;
    }
    const p = m.id === undefined ? undefined : pending.get(m.id);
    if (!p || m.id === undefined) return;
    pending.delete(m.id);
    if (timings.length) {
      const t = { method: p.method, brainMs: m.ms || 0, totalMs: Date.now() - p.sent };
      for (const l of timings) l(t);
    }
    if (m.err) p.reject(m.err);
    else p.resolve(m.ok);
  };

  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const call = (method: string, ...args: unknown[]): Promise<any> =>
    new Promise((resolve, reject) => {
      const id = next++;
      pending.set(id, { method, sent: Date.now(), resolve, reject });
      // a saved catalogue (tens of megabytes) is handed over, not copied, when it fills its
      // own buffer (a view into a larger one would take the rest along)
      const b = method === "loadCatalogue" ? args[0] : null;
      if (b instanceof Uint8Array && b.byteOffset === 0 && b.byteLength === b.buffer.byteLength) {
        worker.postMessage({ id, method, args }, [b.buffer as ArrayBuffer]);
      } else {
        worker.postMessage({ id, method, args });
      }
    });

  return {
    setLogin: (login) => call("setLogin", login),
    clearLogin: () => call("clearLogin"),
    requests: () => call("requests"),
    readAccount: (text, tz) => call("readAccount", text, tz),
    providerLine: (state, tz) => call("providerLine", state, tz),
    hostOf: (server) => call("hostOf", server),
    mask: (text) => call("mask", text),

    clockLabel: (now, tz) => call("clockLabel", now, tz),
    syncedLabel: (then, now, tz) => call("syncedLabel", then, now, tz),

    readList: (action, text) => call("readList", action, text),
    buildCatalogue: (now) => call("buildCatalogue", now),
    saveCatalogue: () => call("saveCatalogue"),
    loadCatalogue: (bytes) => call("loadCatalogue", bytes),
    summary: () => call("summary"),
    movedIds: (ids) => call("movedIds", ids),

    home: (day) => call("home", day),
    liveCategories: (filters) => call("liveCategories", filters),
    channels: (category, filters, from, count) => call("channels", category, filters, from, count),
    channel: (id) => call("channel", id),
    filters: (list, chosen) => call("filters", list, chosen),
    filterValues: (list, facet, chosen) => call("filterValues", list, facet, chosen),
    titles: (list, chosen, from, count) => call("titles", list, chosen, from, count),
    detail: (id, season) => call("detail", id, season === undefined ? null : season),
    episodesRequest: (id) => call("episodesRequest", id),
    readEpisodes: (id, text) => call("readEpisodes", id, text),
    myList: () => call("myList"),

    search: (query) => call("search", query),
    suggestions: (year) => call("suggestions", year),

    savePosition: (key, pos, len, now) => call("savePosition", key, pos, len, now),
    startPosition: (key) => call("startPosition", key),
    progress: (key) => call("progress", key),
    nextEpisode: (key) => call("nextEpisode", key),
    removeFromContinue: (key) => call("removeFromContinue", key),
    watchedChannel: (id, version, now) => call("watchedChannel", id, version, now),
    removeRecentChannel: (id) => call("removeRecentChannel", id),
    history: () => call("history"),
    clearHistory: () => call("clearHistory"),

    setInMyList: (id, on, now) => call("setInMyList", id, on, now),
    isInMyList: (id) => call("isInMyList", id),
    setFavourite: (id, on, now) => call("setFavourite", id, on, now),
    isFavourite: (id) => call("isFavourite", id),
    favouriteChannels: () => call("favouriteChannels"),

    marks: (id) => call("marks", id),
    setIntro: (id, start, end) => call("setIntro", id, start, end),
    setOutro: (id, fromEnd) => call("setOutro", id, fromEnd),
    clearMarks: (id) => call("clearMarks", id),
    clearAllMarks: () => call("clearAllMarks"),
    skipOffer: (key, pos, len) => call("skipOffer", key, pos, len),

    posterLookup: (id) => call("posterLookup", id),
    posterFromAnswer: (id, service, text) => call("posterFromAnswer", id, service, text),

    loadDetails: (text) => call("loadDetails", text),
    detailsText: () => call("detailsText"),
    detailsDue: (list, now, slow) => call("detailsDue", list, now, slow),
    detailsBegin: (list, now, slow) => call("detailsBegin", list, now, slow),
    detailsQuestion: () => call("detailsQuestion"),
    detailsAnswer: (answer) => call("detailsAnswer", answer),
    detailsOpen: (name) => call("detailsOpen", name),
    readPiece: (piece) => call("readPiece", piece),
    detailsClose: () => call("detailsClose"),
    detailsEnd: (now) => call("detailsEnd", now),
    detailsStop: () => call("detailsStop"),
    detailsFill: () => call("detailsFill"),
    detailsLines: (doing) => call("detailsLines", doing),
    badges: (ids) => call("badges", ids),

    loadMatches: (text) => call("loadMatches", text),
    matchesDue: (now, days, force) => call("matchesDue", now, days, force),
    matchesFromAnswer: (kind, text, now) => call("matchesFromAnswer", kind, text, now),
    matchesView: (filter, now, days) => call("matchesView", filter, now, days),
    logoSteps: (filter, now, days, max) => call("logoSteps", filter, now, days, max),
    logoFromAnswer: (step, text, now) => call("logoFromAnswer", step, text, now),

    settings: () => call("settings"),
    cycleSetting: (key) => call("cycleSetting", key),
    exportSettings: (openName, others) => call("exportSettings", openName, others),
    previewImport: (text, openName, others) => call("previewImport", text, openName, others),
    mergeImport: (text, openName, others) => call("mergeImport", text, openName, others),

    liveUrl: (id, version) => call("liveUrl", id, version),
    movieUrl: (id, copy) => call("movieUrl", id, copy),
    episodeUrl: (key) => call("episodeUrl", key),

    loadLibrary: (bytes) => call("loadLibrary", bytes),
    loadSettings: (bytes) => call("loadSettings", bytes),

    accountEndpoints: (base) => call("accountEndpoints", base),
    accountCheck: (email, password) => call("accountCheck", email, password),
    accountRequest: (kind, email, password) => call("accountRequest", kind, email, password),
    accountAnswer: (kind, status, body) => call("accountAnswer", kind, status, body),
    accountSet: (account) => call("accountSet", account),
    syncPending: () => call("syncPending"),
    syncStart: (providers, open) => call("syncStart", providers, open),
    syncAnswer: (status, body, open) => call("syncAnswer", status, body, open),
    onSave: (listener) => {
      listeners.push(listener);
    },
    onTiming: (listener) => {
      timings.push(listener);
    },
  };
}
