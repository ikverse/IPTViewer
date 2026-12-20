// Builds the brain into samsung/core-wasm/pkg/ for 2020 Samsung TVs (Chromium 69):
//   1. the Rust crate, with nightly Rust and the standard library rebuilt for the first
//      version of WebAssembly (rust-toolchain.toml, .cargo/config.toml);
//   2. wasm-bindgen's JavaScript side ("web" format, which esbuild bundles into the worker);
//   3. a check that reads every instruction of the .wasm and fails on any feature newer than
//      the first version of WebAssembly (Chromium 69 has none of them).
// Usage: node build.mjs          (build and check)
//        node build.mjs --check  (check pkg/ only)

import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const PKG = join(HERE, "pkg");
const NAME = "iptviewer_core_wasm";

function run(cmd, args) {
  const r = spawnSync(cmd, args, { cwd: HERE, stdio: "inherit", shell: false });
  if (r.status !== 0) {
    console.error(`${cmd} failed`);
    process.exit(1);
  }
}

if (!process.argv.includes("--check")) {
  run("cargo", ["build", "--release"]);
  const wasm = join(HERE, "target", "wasm32-unknown-unknown", "release", `${NAME}.wasm`);
  // without the debugging names (310 KB the TV would load for nothing)
  run("wasm-bindgen", [wasm, "--target", "web", "--remove-name-section", "--out-dir", PKG]);
  // The worker passes the .wasm's address itself; leave nothing for esbuild to warn about
  // (`import.meta` has no meaning in the TV's plain-script worker).
  const glue = join(PKG, `${NAME}.js`);
  const js = readFileSync(glue, "utf8");
  let fixed = js.replace(/new URL\('([^']+\.wasm)', import\.meta\.url\)/g, "'$1'");
  // wasm-bindgen uses FinalizationRegistry only where the browser has it (typeof check):
  // mark those lines for the 2020-TV check (build/check-2020.mjs)
  fixed = fixed
    .split("\n")
    .map((l) => (l.includes("FinalizationRegistry") && !l.includes("2020-ok") ? `${l} // 2020-ok: used only when present (typeof check)` : l))
    .join("\n");
  writeFileSync(glue, fixed);
}

let bad = 0;
for (const f of readdirSync(PKG).filter((n) => n.endsWith(".wasm"))) {
  const found = newerFeatures(readFileSync(join(PKG, f)));
  if (found.size) {
    bad++;
    console.error(`${f}: uses WebAssembly features Chromium 69 lacks: ${[...found].join(", ")}`);
  } else {
    console.log(`${f}: first-version WebAssembly only (fine for Chromium 69)`);
  }
}
if (!existsSync(PKG) || bad) process.exit(1);

// ---------------------------------------------------------------------------------------
// The check: a small reader of the WebAssembly binary format.

/** The post-MVP features a module uses: walks every section and every instruction. */
export function newerFeatures(buf) {
  const found = new Set();
  let p = 8; // magic and version
  const u8 = () => buf[p++];
  const leb = () => {
    let r = 0, shift = 0, b;
    do {
      b = buf[p++];
      if (shift < 32) r |= (b & 0x7f) << shift;
      shift += 7;
    } while (b & 0x80);
    return r >>> 0;
  };
  // a length, then that many bytes (`p += leb()` would add to the old `p`)
  const skipBytes = () => {
    const len = leb();
    p += len;
  };
  const skipLeb = () => {
    while (buf[p++] & 0x80);
  };
  const valtype = () => {
    const t = u8();
    if (t === 0x7b) found.add("simd");
    else if (t === 0x70 || t === 0x6f) found.add("reference-types");
    else if (t < 0x7c || t > 0x7f) found.add(`unknown value type 0x${t.toString(16)}`);
  };
  const limits = () => {
    const f = u8();
    leb();
    if (f & 1) leb();
    if (f & 2) found.add("threads (shared memory)");
    if (f & 4) found.add("memory64");
  };
  const tabletype = () => {
    const t = u8();
    if (t !== 0x70) found.add("reference-types");
    limits();
  };
  const blocktype = () => {
    const b = buf[p];
    if (b === 0x40) return void p++;
    if (b >= 0x7c && b <= 0x7f) return void p++;
    if (b === 0x7b || b === 0x70 || b === 0x6f) return valtype();
    found.add("multivalue (block with a type index)");
    skipLeb();
  };
  let tables = 0;
  while (p < buf.length) {
    const id = u8();
    const size = leb();
    const end = p + size;
    if (id === 1) {
      // types
      for (let n = leb(); n > 0; n--) {
        if (u8() !== 0x60) found.add("non-function type");
        for (let k = leb(); k > 0; k--) valtype();
        const results = leb();
        if (results > 1) found.add("multivalue (several results)");
        for (let k = results; k > 0; k--) valtype();
      }
    } else if (id === 2) {
      // imports
      for (let n = leb(); n > 0; n--) {
        skipBytes(); // module
        skipBytes(); // name
        const kind = u8();
        if (kind === 0) leb();
        else if (kind === 1) (tables++, tabletype());
        else if (kind === 2) limits();
        else if (kind === 3) {
          valtype();
          if (u8() === 1) found.add("mutable-globals (imported)");
        } else found.add(`import kind ${kind}`);
      }
    } else if (id === 4) {
      for (let n = leb(); n > 0; n--) (tables++, tabletype());
    } else if (id === 5) {
      for (let n = leb(); n > 0; n--) limits();
    } else if (id === 6) {
      // globals: type, mutability, constant expression
      for (let n = leb(); n > 0; n--) {
        valtype();
        u8();
        code(true);
      }
    } else if (id === 7) {
      // exports
      const mutable = globalMutability();
      for (let n = leb(); n > 0; n--) {
        skipBytes();
        const kind = u8();
        const index = leb();
        if (kind === 3 && mutable[index]) found.add("mutable-globals (exported)");
      }
    } else if (id === 9) {
      for (let n = leb(); n > 0; n--) {
        const flags = leb();
        if (flags !== 0) found.add("bulk-memory / reference-types (element segment kind)");
        else {
          code(true);
          for (let k = leb(); k > 0; k--) leb();
        }
      }
    } else if (id === 10) {
      for (let n = leb(); n > 0; n--) {
        const bodyEnd = leb() + p;
        for (let k = leb(); k > 0; k--) (leb(), valtype());
        code(false, bodyEnd);
        p = bodyEnd;
      }
    } else if (id === 11) {
      for (let n = leb(); n > 0; n--) {
        const flags = leb();
        if (flags !== 0) found.add("bulk-memory (passive data)");
        else {
          code(true);
          skipBytes();
        }
      }
    } else if (id === 12) {
      found.add("bulk-memory (data count)");
    } else if (id === 0) {
      // custom: Rust lists the features it used in "target_features"
      const nameLen = leb();
      const name = buf.subarray(p, p + nameLen).toString();
      p += nameLen;
      if (name === "target_features") {
        for (let n = leb(); n > 0; n--) {
          const prefix = String.fromCharCode(u8());
          const fl = leb();
          const feat = buf.subarray(p, p + fl).toString();
          p += fl;
          if (prefix === "+") found.add(`${feat} (target_features)`);
        }
      }
    } else if (id !== 3 && id !== 8) {
      found.add(`section ${id}`);
    }
    p = end;
  }
  if (tables > 1) found.add("reference-types (several tables)");
  return found;

  /** Each global's mutability, imported ones first (read without moving `p`). */
  function globalMutability() {
    const keep = p;
    const out = [];
    let q = 8;
    p = q;
    while (p < buf.length) {
      const id = u8();
      const size = leb();
      const end = p + size;
      if (id === 2) {
        for (let n = leb(); n > 0; n--) {
          skipBytes();
          skipBytes();
          const kind = u8();
          if (kind === 0) leb();
          else if (kind === 1) (u8(), limitsQuiet());
          else if (kind === 2) limitsQuiet();
          else if (kind === 3) (u8(), out.push(u8() === 1));
        }
      } else if (id === 6) {
        for (let n = leb(); n > 0; n--) {
          u8();
          out.push(u8() === 1);
          const save = new Set(found);
          code(true);
          found.clear();
          save.forEach((f) => found.add(f));
        }
      }
      p = end;
    }
    p = keep;
    return out;
  }
  function limitsQuiet() {
    const f = u8();
    leb();
    if (f & 1) leb();
  }

  /** Walks instructions: a constant expression (to its `end`), or a function body. */
  function code(constant, bodyEnd) {
    let depth = 0;
    while (constant ? true : p < bodyEnd) {
      const op = u8();
      if (op === 0x0b) {
        if (constant || depth === 0) {
          if (constant) return;
        }
        depth--;
        continue;
      }
      if (op === 0x02 || op === 0x03 || op === 0x04) {
        blocktype();
        depth++;
      } else if (op === 0x0c || op === 0x0d || op === 0x10) leb();
      else if (op === 0x0e) {
        for (let n = leb(); n > 0; n--) leb();
        leb();
      } else if (op === 0x11) {
        leb();
        if (leb() !== 0) found.add("reference-types (call_indirect on another table)");
      } else if (op >= 0x20 && op <= 0x24) leb();
      else if (op === 0x25 || op === 0x26) (found.add("reference-types (table.get/set)"), leb());
      else if (op >= 0x28 && op <= 0x3e) (leb(), leb());
      else if (op === 0x3f || op === 0x40) leb();
      else if (op === 0x41 || op === 0x42) skipLeb();
      else if (op === 0x43) p += 4;
      else if (op === 0x44) p += 8;
      else if (op >= 0xc0 && op <= 0xc4) found.add("sign-ext");
      else if (op === 0x1c) {
        found.add("reference-types (typed select)");
        for (let n = leb(); n > 0; n--) valtype();
      } else if (op >= 0xd0 && op <= 0xd2) {
        found.add("reference-types (ref instructions)");
        if (op === 0xd0) u8();
        if (op === 0xd2) leb();
      } else if (op === 0xfc) {
        const sub = leb();
        if (sub <= 7) found.add("nontrapping-fptoint");
        else {
          found.add(sub <= 11 ? "bulk-memory" : "reference-types (table instructions)");
          // immediates: 8 memory.init (data, mem), 9 data.drop (data), 10 memory.copy (2),
          // 11 memory.fill (1), 12 table.init (2), 13 elem.drop (1), 14 table.copy (2),
          // 15-17 table.grow/size/fill (1)
          const counts = { 8: 2, 9: 1, 10: 2, 11: 1, 12: 2, 13: 1, 14: 2, 15: 1, 16: 1, 17: 1 };
          for (let n = counts[sub] || 0; n > 0; n--) leb();
        }
      } else if (op === 0xfd) {
        found.add("simd");
        return void (p = bodyEnd ?? p);
      } else if (op === 0xfe) {
        found.add("threads (atomics)");
        return void (p = bodyEnd ?? p);
      } else if (op === 0x06 || op === 0x07 || op === 0x08 || op === 0x09 || op === 0x18 || op === 0x19 || op === 0x0a) {
        found.add(`exception handling (opcode 0x${op.toString(16)})`);
        return void (p = bodyEnd ?? p);
      } else if (op > 0xc4 && op < 0xfc) {
        found.add(`unknown opcode 0x${op.toString(16)}`);
        return void (p = bodyEnd ?? p);
      }
      // everything else in the first version has no immediates
    }
  }
}
