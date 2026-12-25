// Where a stream's link really leads, shared by the Samsung and LG players.

const LOOK_UP_MS = 5000;

/** The address a stream's link redirects to: Samsung's player refuses links that redirect to another
 *  server, and LG's may. Any failure gives the link itself back. `note` is for the error line and Diagnostics;
 *  the address is never put in it. Only the answer's head is awaited: the rest is dropped, so
 *  this does not hold one of the provider's connections. */
export function finalAddress(url: string, live: boolean): Promise<{ address: string; note: string }> {
  const stop = new AbortController();
  let timer = 0;
  const looked = fetch(url, { signal: stop.signal, cache: "no-store", headers: live ? {} : { Range: "bytes=0-1" } }).then((r) => {
    if (!r.ok) return { address: url, note: "link answered " + r.status };
    return r.redirected && r.url ? { address: r.url, note: "link redirected" } : { address: url, note: "no redirect" };
  });
  const late = new Promise<{ address: string; note: string }>((done) => {
    timer = window.setTimeout(() => done({ address: url, note: "link look-up too slow" }), LOOK_UP_MS);
  });
  return Promise.race([looked, late])
    .catch(() => ({ address: url, note: "link look-up failed" }))
    .then((found) => {
      window.clearTimeout(timer);
      stop.abort();
      return found;
    });
}
