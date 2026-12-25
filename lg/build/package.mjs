// `npm run package`: builds, then packages lg/dist/ as lg/dist/IPTViewer-LG.ipk, the file an LG
// TV installs. LG asks for no certificate, so there is nothing to sign and no LG tool is needed:
// the .ipk is written here.
//
// An .ipk is an `ar` archive of three files:
//   debian-binary     the text "2.0"
//   control.tar.gz    one file, `control`: the package's name, version and size
//   data.tar.gz       the app under usr/palm/applications/<id>/ and
//                     usr/palm/packages/<id>/packageinfo.json
// This is the layout LG's own packager (ares-package) writes.
// Untested on a TV so far.

import { existsSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";
import { requireTitles } from "../../samsung/build/titles.mjs";

const LG = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const DIST = join(LG, "dist");
const OUT = join(DIST, "IPTViewer-LG.ipk");
// 1 Jan 2026 00:00 UTC: the same bytes every build
const TIME = Date.UTC(2026, 0, 1) / 1000;

requireTitles(DIST, resolve(LG, ".."));
if (!existsSync(join(DIST, "appinfo.json"))) {
  console.error("dist/ is not built. Run `npm run build` first (npm run package does this for you).");
  process.exit(1);
}
const info = JSON.parse(readFileSync(join(DIST, "appinfo.json"), "utf8"));
for (const key of ["id", "version", "title", "vendor"]) {
  if (!info[key] || typeof info[key] !== "string") {
    console.error(`Packaging FAILED: appinfo.json has no "${key}".`);
    process.exit(1);
  }
}

// ---- tar --------------------------------------------------------------------------------------

function field(buf, at, length, text) {
  buf.write(text, at, length, "utf8");
}
const octal = (n, length) => n.toString(8).padStart(length - 1, "0") + "\0";

/** One tar entry's 512-byte header (the "ustar" form). A folder's name ends with "/". */
function tarHeader(name, size, isDir) {
  let prefix = "";
  let short = name;
  if (Buffer.byteLength(name) > 100) {
    // a long path is split at a "/" into a folder part (up to 155 bytes) and the rest (up to 100)
    let at = -1;
    for (let i = name.indexOf("/"); i >= 0 && i < name.length - 1; i = name.indexOf("/", i + 1)) {
      if (Buffer.byteLength(name.slice(i + 1)) <= 100 && Buffer.byteLength(name.slice(0, i)) <= 155) {
        at = i;
        break;
      }
    }
    if (at < 0) {
      console.error(`Packaging FAILED: this file's path is too long for the package: ${name}`);
      process.exit(1);
    }
    prefix = name.slice(0, at);
    short = name.slice(at + 1);
  }
  const h = Buffer.alloc(512);
  field(h, 0, 100, short);
  field(h, 100, 8, octal(isDir ? 0o755 : 0o644, 8));
  field(h, 108, 8, octal(0, 8));
  field(h, 116, 8, octal(0, 8));
  field(h, 124, 12, octal(size, 12));
  field(h, 136, 12, octal(TIME, 12));
  h.fill(" ", 148, 156); // the checksum's own place counts as spaces
  field(h, 156, 1, isDir ? "5" : "0");
  field(h, 257, 6, "ustar\0");
  field(h, 263, 2, "00");
  field(h, 265, 32, "root");
  field(h, 297, 32, "root");
  field(h, 345, 155, prefix);
  let sum = 0;
  for (const b of h) sum += b;
  field(h, 148, 8, sum.toString(8).padStart(6, "0") + "\0 ");
  return h;
}

/** A tar archive of `entries` ({ name, data }), with each folder listed before what is in it. */
function tar(entries) {
  const parts = [];
  const folders = new Set();
  for (const e of entries) {
    const steps = e.name.split("/");
    for (let i = 1; i < steps.length; i++) {
      const dir = steps.slice(0, i).join("/") + "/";
      if (folders.has(dir)) continue;
      folders.add(dir);
      parts.push(tarHeader(dir, 0, true));
    }
    parts.push(tarHeader(e.name, e.data.length, false), e.data);
    const rest = e.data.length % 512;
    if (rest) parts.push(Buffer.alloc(512 - rest));
  }
  parts.push(Buffer.alloc(1024));
  return Buffer.concat(parts);
}

// ---- ar ---------------------------------------------------------------------------------------

function ar(members) {
  const parts = [Buffer.from("!<arch>\n", "latin1")];
  for (const m of members) {
    const head =
      m.name.padEnd(16) + String(TIME).padEnd(12) + "0".padEnd(6) + "0".padEnd(6) + "100644".padEnd(8) + String(m.data.length).padEnd(10) + "`\n";
    parts.push(Buffer.from(head, "latin1"), m.data);
    if (m.data.length % 2) parts.push(Buffer.from("\n", "latin1"));
  }
  return Buffer.concat(parts);
}

// ---- the package ------------------------------------------------------------------------------

const appFiles = [];
(function walk(dir) {
  for (const name of readdirSync(dir).sort()) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p);
    else if (!name.endsWith(".ipk")) appFiles.push(relative(DIST, p).split("\\").join("/"));
  }
})(DIST);

const appDir = `usr/palm/applications/${info.id}/`;
const entries = appFiles.map((name) => ({ name: appDir + name, data: readFileSync(join(DIST, name)) }));
const packageInfo = { app: info.id, id: info.id, loc_name: info.title, vendor: info.vendor, version: info.version };
entries.push({ name: `usr/palm/packages/${info.id}/packageinfo.json`, data: Buffer.from(JSON.stringify(packageInfo, null, 2) + "\n", "utf8") });
const installedSize = entries.reduce((sum, e) => sum + e.data.length, 0);

const control =
  [
    `Package: ${info.id}`,
    `Version: ${info.version}`,
    "Section: misc",
    "Priority: optional",
    "Architecture: all",
    `Installed-Size: ${installedSize}`,
    "Maintainer: N/A <nobody@example.com>",
    "Description: This is a webOS application.",
    "webOS-Package-Format-Version: 2",
    "webOS-Packager-Version: x.y.z",
  ].join("\n") + "\n";

const gz = (buf) => gzipSync(buf, { level: 9 });
const ipk = ar([
  { name: "debian-binary", data: Buffer.from("2.0\n", "latin1") },
  { name: "control.tar.gz", data: gz(tar([{ name: "control", data: Buffer.from(control, "utf8") }])) },
  { name: "data.tar.gz", data: gz(tar(entries)) },
]);
writeFileSync(OUT, ipk);
console.log(`\nPackaged: ${relative(LG, OUT)} (${(statSync(OUT).size / 1024 / 1024).toFixed(1)} MB, ${appFiles.length} files, ${info.id} ${info.version})`);
console.log("Build the installer next: cargo build --release -p iptviewer-installer (in pc/).");
