// `npm run package`: builds, then packages dist/ as a signed IPTViewer.wgt for the user's TV,
// with Samsung's `tizen` command-line tool. The result is samsung/dist/IPTViewer.wgt.
//
// Signing uses a certificate profile the user made in Tizen Studio's Certificate Manager
// (Samsung account sign-in, TV's DUID). The certificate and its password stay in Tizen Studio's
// own folders, outside this project; this script only names the profile.
//
//   set the profile name once per terminal:   $env:IPTVIEWER_CERT_PROFILE = "IPTViewerTV"
//   or pass it:                               npm run package -- IPTViewerTV
//   where Tizen Studio is, if not found:      $env:TIZEN_STUDIO = "D:\tizen-studio"
//
// `npm run package -- --unsigned` makes samsung/dist/IPTViewer-unsigned.wgt instead, with no
// certificate and no Tizen Studio: the file IPTViewer Installer (installer/) carries inside it
// and signs for each user's own TVs.

import { spawnSync } from "node:child_process";
import { copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, extname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { crc32, deflateRawSync } from "node:zlib";
import { requireTitles } from "./titles.mjs";

const SAMSUNG = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const PROJECT = resolve(SAMSUNG, "..");
const DIST = join(SAMSUNG, "dist");
const WORK = join(tmpdir(), "iptviewer-wgt");

requireTitles(DIST, PROJECT);
if (process.argv[2] === "--unsigned") {
  packUnsigned();
  process.exit(0);
}

// The files of dist/ in a plain zip (no signatures), sorted, with "/" in names.
function packUnsigned() {
  if (!existsSync(join(DIST, "config.xml"))) {
    console.error("dist/ is not built. Run `npm run build` first (npm run package does this for you).");
    process.exit(1);
  }
  const files = [];
  (function walk(dir) {
    for (const name of readdirSync(dir)) {
      const p = join(dir, name);
      if (statSync(p).isDirectory()) walk(p);
      else if (!name.endsWith(".wgt") && !/^(author-signature|signature\d*)\.xml$/.test(name)) files.push(relative(DIST, p).split("\\").join("/"));
    }
  })(DIST);
  files.sort();
  const local = [];
  const central = [];
  let offset = 0;
  for (const name of files) {
    const data = readFileSync(join(DIST, name));
    const packed = deflateRawSync(data, { level: 9 });
    const nameBuf = Buffer.from(name, "utf8");
    const crc = crc32(data);
    // DOS date 1 Jan 2026 00:00: the same bytes every build
    const time = 0, date = ((2026 - 1980) << 9) | (1 << 5) | 1;
    const head = Buffer.alloc(30);
    head.writeUInt32LE(0x04034b50, 0); head.writeUInt16LE(20, 4); head.writeUInt16LE(0x0800, 6); head.writeUInt16LE(8, 8);
    head.writeUInt16LE(time, 10); head.writeUInt16LE(date, 12); head.writeUInt32LE(crc, 14);
    head.writeUInt32LE(packed.length, 18); head.writeUInt32LE(data.length, 22); head.writeUInt16LE(nameBuf.length, 26); head.writeUInt16LE(0, 28);
    local.push(head, nameBuf, packed);
    const c = Buffer.alloc(46);
    c.writeUInt32LE(0x02014b50, 0); c.writeUInt16LE(20, 4); c.writeUInt16LE(20, 6); c.writeUInt16LE(0x0800, 8); c.writeUInt16LE(8, 10);
    c.writeUInt16LE(time, 12); c.writeUInt16LE(date, 14); c.writeUInt32LE(crc, 16); c.writeUInt32LE(packed.length, 20);
    c.writeUInt32LE(data.length, 24); c.writeUInt16LE(nameBuf.length, 28); c.writeUInt32LE(offset, 42);
    central.push(c, nameBuf);
    offset += head.length + nameBuf.length + packed.length;
  }
  const centralBuf = Buffer.concat(central);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0); end.writeUInt16LE(files.length, 8); end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(centralBuf.length, 12); end.writeUInt32LE(offset, 16);
  const out = join(DIST, "IPTViewer-unsigned.wgt");
  writeFileSync(out, Buffer.concat([...local, centralBuf, end]));
  console.log(`\nPackaged (unsigned, for IPTViewer Installer): ${relative(SAMSUNG, out)} (${(statSync(out).size / 1024 / 1024).toFixed(1)} MB, ${files.length} files)`);
  console.log("Build the installer next: cargo build --release -p iptviewer-installer (in pc/).");
}

const profile = process.argv[2] || process.env.IPTVIEWER_CERT_PROFILE;
if (!profile) {
  console.error("Name your certificate profile: npm run package -- <profile name>");
  console.error("(the name shown in Tizen Studio > Tools > Certificate Manager; see build/INSTALL-ON-TV.md)");
  process.exit(1);
}

// 1. No certificate or key file may sit in the project folder.
const SKIP = new Set(["node_modules", "target", ".git", "dist", ".pc-preview"]);
const found = [];
(function walk(dir) {
  for (const name of readdirSync(dir)) {
    if (SKIP.has(name)) continue;
    const p = join(dir, name);
    let st;
    try { st = statSync(p); } catch { continue; }
    if (st.isDirectory()) walk(p);
    else if ([".p12", ".pfx", ".pem", ".key", ".jks", ".keystore"].includes(extname(name).toLowerCase()) || name === "profiles.xml") found.push(relative(PROJECT, p));
  }
})(PROJECT);
if (found.length) {
  console.error("Packaging STOPPED: certificate or key files are inside the project folder. Move them out first:");
  for (const f of found) console.error("  " + f);
  process.exit(1);
}

// 2. Samsung's tool.
function findTizen() {
  const roots = [process.env.TIZEN_STUDIO, "C:\\tizen-studio", join(homedir(), "tizen-studio"), "C:\\tizen-sdk", join(homedir(), "tizen-sdk")].filter(Boolean);
  for (const r of roots) {
    const bat = join(r, "tools", "ide", "bin", "tizen.bat");
    if (existsSync(bat)) return bat;
  }
  const onPath = spawnSync("where", ["tizen.bat"], { encoding: "utf8" });
  if (onPath.status === 0 && onPath.stdout.trim()) return onPath.stdout.trim().split(/\r?\n/)[0];
  return null;
}
const tizen = findTizen();
if (!tizen) {
  console.error("Samsung's `tizen` tool was not found. Install Tizen Studio (build/INSTALL-ON-TV.md, step 1),");
  console.error("or tell this script where it is: $env:TIZEN_STUDIO = \"<the Tizen Studio folder>\"");
  process.exit(1);
}

if (!existsSync(join(DIST, "config.xml"))) {
  console.error("dist/ is not built. Run `npm run build` first (npm run package does this for you).");
  process.exit(1);
}

// 3. Package a copy of dist/ (so the .wgt is not packed into itself), then put it in dist/.
rmSync(WORK, { recursive: true, force: true });
const stage = join(WORK, "stage");
const out = join(WORK, "out");
mkdirSync(out, { recursive: true });
cpSync(DIST, stage, { recursive: true, filter: (src) => !src.endsWith(".wgt") });

console.log(`Packaging with certificate profile "${profile}"...`);
const r = spawnSync(`"${tizen}"`, ["package", "-t", "wgt", "-s", `"${profile}"`, "-o", `"${out}"`, "--", `"${stage}"`], { stdio: "inherit", shell: true });
const wgts = existsSync(out) ? readdirSync(out).filter((n) => n.endsWith(".wgt")) : [];
if (r.status !== 0 || !wgts.length) {
  console.error("Packaging FAILED (see Samsung's message above). Check the profile name and that its certificate is valid.");
  process.exit(1);
}
const result = join(DIST, "IPTViewer.wgt");
copyFileSync(join(out, wgts[0]), result);
rmSync(WORK, { recursive: true, force: true });
console.log(`\nPackaged: ${relative(SAMSUNG, result)} (${(statSync(result).size / 1024 / 1024).toFixed(1)} MB)`);
console.log("Install it on the TV with the commands in build/INSTALL-ON-TV.md, step 5.");
