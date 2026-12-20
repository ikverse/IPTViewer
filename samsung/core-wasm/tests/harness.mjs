// Runs the brain in Node for the tests: the WebAssembly from pkg/, the worker's own message
// loop (worker.ts) and the client (client.ts), joined by a stand-in for the Worker.

import { readFileSync } from "node:fs";
import { initSync } from "../pkg/iptviewer_core_wasm.js";
import { start } from "../worker.ts";
import { brainOver } from "../client.ts";

initSync({ module: readFileSync(new URL("../pkg/iptviewer_core_wasm_bg.wasm", import.meta.url)) });

/** A message as a browser passes it: cloned, and what is in `transfer` handed over (the
 *  sender's copy goes empty), so a test that reuses handed-over bytes fails as on the TV. */
const pass = (m, transfer) => structuredClone(m, { transfer: transfer || [] });

/** A brain with its own worker loop; `saves` collects the save events. */
export function makeBrain() {
  const scope = { onmessage: null, postMessage: (m, t) => { const c = pass(m, t); setTimeout(() => side.onmessage({ data: c }), 0); } };
  const side = { onmessage: null, postMessage: (m, t) => { const c = pass(m, t); setTimeout(() => scope.onmessage({ data: c }), 0); } };
  start(scope);
  const brain = brainOver(side);
  const saves = [];
  brain.onSave((e) => saves.push(e));
  return { brain, saves };
}
