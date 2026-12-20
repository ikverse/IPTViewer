// GET requests (and the account's POST and PATCH: `send`) with a timeout and plain-words errors. The same code on the TV and in a PC browser.
// The timeout covers the whole request, including reading the answer.
// Error messages never contain the address (it may hold the login) and are cleaned by hideSecrets.

import type { Network, RequestOptions } from "../../contract/platform";
import { addSecrets, fail } from "./errors";

const DEFAULT_TIMEOUT_MS = 30000;

/** Rewrites an address before it is fetched (the PC stand-in's recorded answers use this). */
export type UrlRewrite = (url: string) => string;

export function createFetchNetwork(rewrite: UrlRewrite = (u) => u): Network {
  async function get<T>(url: string, options: RequestOptions, read: (r: Response) => Promise<T>): Promise<T> {
    const timeoutMs = options.timeoutMs === undefined ? DEFAULT_TIMEOUT_MS : options.timeoutMs;
    const controller = new AbortController();
    let timedOut = false;
    const timer = setTimeout(() => {
      timedOut = true;
      controller.abort();
    }, timeoutMs);
    const outer = options.signal;
    const onOuterAbort = () => controller.abort();
    if (outer) {
      if (outer.aborted) controller.abort();
      else outer.addEventListener("abort", onOuterAbort);
    }
    try {
      const response = await fetch(rewrite(url), {
        method: "GET",
        headers: options.headers ? { ...options.headers } : undefined,
        signal: controller.signal,
        credentials: "omit",
        cache: "no-store",
      });
      if (!response.ok) {
        throw fail("http", `The server answered with error ${response.status}.`, response.status);
      }
      return await read(response);
    } catch (e) {
      if (e && (e as { kind?: string }).kind) throw e;
      if (timedOut) throw fail("timeout", `No answer from the server within ${Math.round(timeoutMs / 1000)} seconds.`);
      if (outer && outer.aborted) throw fail("aborted", "The request was cancelled.");
      throw fail("offline", "Could not reach the server. Check the internet connection.");
    } finally {
      clearTimeout(timer);
      if (outer) outer.removeEventListener("abort", onOuterAbort);
    }
  }

  return {
    getText(url, options = {}) {
      const onBytes = options.onBytes;
      return get(url, options, onBytes ? (r) => readInParts(r, onBytes) : (r) => r.text());
    },
    getBytes(url, options = {}) {
      return get(url, options, async (r) => new Uint8Array(await r.arrayBuffer()));
    },
    // the IPTViewer account's requests: never rewritten (the recorded answers are the provider's)
    async send(method, url, body, options = {}) {
      const timeoutMs = options.timeoutMs === undefined ? DEFAULT_TIMEOUT_MS : options.timeoutMs;
      const controller = new AbortController();
      let timedOut = false;
      const timer = setTimeout(() => {
        timedOut = true;
        controller.abort();
      }, timeoutMs);
      try {
        const response = await fetch(url, {
          method,
          headers: options.headers ? { ...options.headers } : undefined,
          body: method === "GET" ? undefined : body,
          signal: controller.signal,
          credentials: "omit",
          cache: "no-store",
        });
        return { status: response.status, body: await response.text() };
      } catch (e) {
        if (timedOut) throw fail("timeout", `No answer from the server within ${Math.round(timeoutMs / 1000)} seconds.`);
        throw fail("offline", "Could not reach the server. Check the internet connection.");
      } finally {
        clearTimeout(timer);
      }
    },
    hideInErrors(secrets) {
      addSecrets(secrets);
    },
    // The browser's own online signal (navigator.onLine and its "online" / "offline" events),
    // which the TVs' web engine has. A change is sent once, not repeated.
    online() {
      return navigator.onLine !== false;
    },
    onOnlineChange(listener) {
      let last = navigator.onLine !== false;
      const changed = () => {
        const now = navigator.onLine !== false;
        if (now === last) return;
        last = now;
        listener(now);
      };
      window.addEventListener("online", changed);
      window.addEventListener("offline", changed);
      return () => {
        window.removeEventListener("online", changed);
        window.removeEventListener("offline", changed);
      };
    },
  };
}

/** The answer as text, reporting the bytes received so far as each part arrives. Where the
 *  web engine has no body reader, the whole answer is read and reported once at the end. */
async function readInParts(r: Response, onBytes: (received: number) => void): Promise<string> {
  const body = r.body;
  if (!body || typeof body.getReader !== "function" || typeof TextDecoder === "undefined") {
    const text = await r.text();
    const length = Number(r.headers.get("content-length"));
    onBytes(length > 0 ? length : text.length);
    return text;
  }
  const reader = body.getReader();
  const decoder = new TextDecoder("utf-8");
  const parts: string[] = [];
  let received = 0;
  for (;;) {
    const step = await reader.read();
    if (step.done) break;
    const chunk = step.value as Uint8Array;
    received += chunk.length;
    parts.push(decoder.decode(chunk, { stream: true }));
    onBytes(received);
  }
  parts.push(decoder.decode());
  return parts.join("");
}
