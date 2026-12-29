// A walk through the brain's calls on the made-up lists in core/tests/fixtures, run on the
// WebAssembly build under Node, through the same worker and client code the TV runs.
// Usage (after `node build.mjs`): node tests/brain.mjs
// The login below is made up; nothing here is a real provider.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { gzipSync } from "node:zlib";
import { fileURLToPath } from "node:url";
import { makeBrain } from "./harness.mjs";

const FIX = fileURLToPath(new URL("../../../core/tests/fixtures/", import.meta.url));
const fixture = (n) => readFileSync(FIX + n, "utf8");
const LOGIN = { server: "line.example.test:8080", username: "tester", password: "made-up-pw" };
const TZ = 7200;
const NOW = 1_797_109_440; // Sat 12 Dec 2026 21:04 UTC

let checks = 0;
const ok = (cond, what) => {
  assert.ok(cond, what);
  checks++;
};
const eq = (a, b, what) => {
  assert.deepEqual(a, b, what);
  checks++;
};
const fails = async (p, kind, what) => {
  await p.then(
    () => assert.fail(`${what}: expected a ${kind} error`),
    (e) => {
      assert.equal(e.kind, kind, what);
      assert.ok(!String(e.message).includes(LOGIN.password), `${what}: the error text shows the password`);
    },
  );
  checks++;
};

const { brain, saves } = makeBrain();

// ---- before a login or a catalogue
await fails(brain.requests(), "no-login", "requests without a login");
await fails(brain.home(20513), "no-catalogue", "home without a catalogue");
eq(await brain.summary(), null, "no summary yet");

// ---- provider
await brain.setLogin(LOGIN);
const req = await brain.requests();
ok(req.account.startsWith("http://line.example.test:8080/player_api.php?username=tester&password=made-up-pw"), "account address");
eq(req.lists.map((l) => l.action), ["get_live_categories", "get_live_streams", "get_vod_categories", "get_vod_streams", "get_series_categories", "get_series"], "list order");
ok(req.lists.every((l) => l.url.endsWith(`&action=${l.action}`)), "list addresses");
eq(await brain.mask(`GET ${req.account} failed`), "GET http://line.example.test:8080/player_api.php?username=tester&password=*** failed", "mask");
eq(await brain.hostOf("http://line.example.test:8080/"), "line.example.test", "hostOf");

const acc = await brain.readAccount(fixture("account.json"), TZ);
ok(["active", "expired"].includes(acc.state), "account read");
const refused = await brain.readAccount(fixture("account_refused.json"), TZ);
eq(refused.state, "refused", "refused login");
eq(refused.refusedText, "The provider did not accept this username and password.", "refused text");
await fails(brain.readAccount("<html>not xtream</html>", TZ), "parse", "an answer that is not Xtream");
eq(await brain.providerLine({ kind: "checking" }, TZ), { status: "Checking…", tone: 0 }, "checking line");
eq(await brain.providerLine({ kind: "unreachable" }, TZ), { status: "Can't be reached", tone: 2 }, "unreachable line");
eq((await brain.providerLine({ kind: "checked", check: refused }, TZ)).status, "Login not accepted", "refused line");
eq(await brain.clockLabel(NOW, 0), "Sat 12 Dec · 21:04", "clock");
eq(await brain.syncedLabel(NOW - 3600, NOW, 0), "Today 20:04", "synced today");

// ---- catalogue
const counts = {};
for (const l of req.lists) counts[l.action] = await brain.readList(l.action, fixture(`${l.action}.json`));
ok(Object.values(counts).every((n) => n > 0), "every list has entries");
await fails(brain.readList("get_vod_streams", "{not json"), "parse", "a broken list");
const sum = await brain.buildCatalogue(NOW);
ok(sum.channels > 0 && sum.movies > 0 && sum.series > 0, "catalogue built");
eq(sum.lastSynced, NOW, "sync time");
const bytes = await brain.saveCatalogue();
ok(bytes instanceof Uint8Array && bytes.length > 100, "catalogue bytes");
ok(!new TextDecoder().decode(bytes).includes(LOGIN.password), "no password in the saved catalogue");
ok(!new TextDecoder().decode(bytes).includes(LOGIN.username + "/"), "no login in the saved catalogue");
const { changed, ...kept } = sum; // only a build says whether the lists changed
eq(changed, true, "the first catalogue is a new one");
eq(await brain.loadCatalogue(bytes.slice()), kept, "catalogue loads back");
eq(await brain.loadCatalogue(new TextEncoder().encode('{"format":"other"}')), null, "unknown catalogue bytes");
const handed = bytes.slice();
eq(await brain.loadCatalogue(handed), kept, "and again");
eq(handed.byteLength, 0, "the loaded bytes were handed over, not copied");

// ---- browsing
const home = await brain.home(20513);
ok(Array.isArray(home.banner) && home.banner.length >= 1 && home.banner.length <= 5, "banner");
ok(home.banner.every((b) => b.kicker === "Movie · Recently added" && b.listLabel === "Add to my list"), "banner words");
ok(home.rows.every((r) => r.tiles.length > 0 && r.tiles.length <= 60), "rows hold 1–60 tiles");

const cats = await brain.liveCategories({});
eq(cats.slice(0, 2).map((c) => c.name), ["Favourites", "All"], "Favourites and All first");
eq(cats[0].count, 0, "no favourites yet");
const all = await brain.channels("All", {}, 0, 1000);
eq(all.total, sum.channels, "All holds every channel");
const page = await brain.channels("All", {}, 1, 2);
eq(page.from, 1, "page start");
eq(page.items.map((c) => c.id), all.items.slice(1, 3).map((c) => c.id), "a page is a slice");
const ch = all.items[0];
ok(ch.versions.length >= 1 && typeof ch.versionsLine === "string", "channel versions");
eq(await brain.channel(ch.id), ch, "one channel");
await fails(brain.channel("st99999"), "invalid", "unknown channel");

for (const list of ["live", "movies", "series"]) {
  const f = await brain.filters(list, {});
  ok(f.every((x) => x.value === null && x.shown === "All"), `${list} filters start at All`);
  if (f.length) {
    const vals = await brain.filterValues(list, f[0].facet, {});
    ok(vals.length >= 2, `${list} ${f[0].facet} has values`);
    const pick = vals[0];
    const chosen = { [f[0].facet]: pick.value };
    const f2 = await brain.filters(list, chosen);
    eq(f2.find((x) => x.facet === f[0].facet).shown, pick.label, "chosen value shown");
    if (list !== "live") eq((await brain.titles(list, chosen, 0, 5)).total, pick.count, `${list} count matches the filter value`);
    else eq((await brain.channels("All", chosen, 0, 5)).total, pick.count, "live count matches the filter value");
  }
}
const movies = await brain.titles("movies", {}, 0, 1000);
eq(movies.total, sum.movies, "every movie");
// pages one at a time come from the remembered list, and a changed filter starts a new one
const pages = [];
for (let i = 0; i < sum.movies; i++) pages.push(...(await brain.titles("movies", {}, i, 1)).items);
eq(pages.map((t) => t.id), movies.items.map((t) => t.id), "pages one by one give the same movies");
{
  const f = (await brain.filters("movies", {}))[0];
  const v = (await brain.filterValues("movies", f.facet, {}))[0];
  eq((await brain.titles("movies", { [f.facet]: v.value }, 0, 1000)).total, v.count, "a changed filter gives its own list");
  eq((await brain.titles("movies", {}, 0, 1000)).total, sum.movies, "and back to all movies");
  eq((await brain.titles("series", {}, 0, 1000)).total, sum.series, "series are their own list");
}
const m = movies.items[0];
ok(m.id === "m0" && m.kind === "movie", "first movie id");

const d = await brain.detail(m.id);
eq(d.kind, "movie", "movie detail");
eq(d.play, { key: m.id, label: "Play" }, "Play");
ok(d.kicker.startsWith("Movie"), "kicker");
ok(d.fromCategories.startsWith("Provider category: "), "categories line");
ok(d.fromListed.startsWith("Listed as: "), "listed line");
eq(d.seasons, [], "a movie has no seasons");

const series = await brain.titles("series", {}, 0, 1000);
const s = series.items[0];
let sd = await brain.detail(s.id);
eq(sd.kind, "series", "series detail");
eq(sd.play, { key: `${s.id}:1:1`, label: "Play S1 E1" }, "Play S1 E1");
eq(sd.seasons, [], "no seasons before the episode list");
const epReq = await brain.episodesRequest(s.id);
ok(epReq.includes("action=get_series_info&series_id="), "episode list address");
await fails(brain.episodeUrl(`${s.id}:1:1`), "invalid", "episode before its list");
await brain.readEpisodes(s.id, fixture("series_info.json"));
sd = await brain.detail(s.id);
ok(sd.seasons.length >= 1 && sd.season === 1 && sd.episodes.length >= 1, "seasons and episodes");
eq(sd.episodes[0].key, `${s.id}:1:1`, "episode key");
ok(sd.episodes.every((e) => e.title.length > 0), "episodes have names");
const epUrl = await brain.episodeUrl(`${s.id}:1:1`);
ok(epUrl.startsWith("http://line.example.test:8080/series/tester/made-up-pw/"), "episode address");
ok((await brain.movieUrl(m.id, 0)).startsWith("http://line.example.test:8080/movie/tester/made-up-pw/"), "movie address");
ok((await brain.liveUrl(ch.id, 0)).endsWith(".ts"), "live address");

// ---- watch state
const saved = saves.length;
await brain.savePosition(m.id, 600, 0, NOW);
eq(saves.length, saved, "no length, nothing saved");
await brain.savePosition(m.id, 600, 6000, NOW);
eq(saves.at(-1).what, "library", "a save event follows");
eq(await brain.progress(m.id), { pos: 600, len: 6000, pct: 10, finished: false }, "progress");
eq(await brain.startPosition(m.id), 595, "start 5 s earlier");
eq((await brain.detail(m.id)).play.label, "Resume from 9:55", "Resume from");
let h = await brain.home(20513);
eq(h.rows[0].kind, "continue", "Continue watching comes first");
eq(h.rows[0].tiles[0].sub, "1:30:00 left", "time left");
eq((await brain.history())[0], { id: m.id, key: m.id, at: NOW, finished: false }, "history");

const e1 = `${s.id}:1:1`;
await brain.savePosition(e1, 2900, 3000, NOW + 10);
eq((await brain.progress(e1)).finished, true, "episode finished");
const next = await brain.nextEpisode(e1);
if (sd.episodes.length > 1) {
  eq(next, `${s.id}:1:2`, "next episode");
  eq((await brain.detail(s.id)).play.label, "Play S1 E2", "finished: the next one");
}
eq((await brain.detail(s.id)).episodes[0].state, "Watched", "Watched");
await brain.removeFromContinue(m.id);
eq(await brain.progress(m.id), null, "forgotten");

// ---- My list, favourites, marks, skip
eq(await brain.setInMyList(m.id, true, NOW), true, "added to My list");
eq(await brain.isInMyList(m.id), true, "in My list");
eq((await brain.myList()).map((t) => t.id), [m.id], "My list");
eq((await brain.detail(m.id)).listLabel, "In my list", "In my list");
await fails(brain.setInMyList(ch.id, true, NOW), "invalid", "a channel is not a title");
eq(await brain.setFavourite(ch.id, true, NOW), true, "starred");
eq((await brain.favouriteChannels()).map((c) => c.id), [ch.id], "favourite channels");
eq((await brain.liveCategories({}))[0].count, 1, "Favourites counts it");
await fails(brain.setIntro(m.id, 90, 30), "invalid", "intro ending before it starts");
await brain.setIntro(m.id, 30, 90);
await brain.setOutro(m.id, 120);
eq(await brain.marks(m.id), { intro: { start: 30, end: 90 }, outro: 120 }, "marks");
eq(await brain.skipOffer(m.id, 40, 6000), { label: "Skip intro", to: 90 }, "Skip intro");
eq(await brain.skipOffer(m.id, 5950, 6000), { label: "Skip credits", next: null }, "Skip credits on a movie");
eq(await brain.skipOffer(m.id, 1000, 6000), null, "nothing mid-film");

// ---- posters
const noPoster = movies.items.find((t) => !t.poster);
if (noPoster) {
  const look = await brain.posterLookup(noPoster.id);
  ok(look.steps.length >= 1 && look.steps.every((x) => x.url.startsWith("https://")), "poster steps");
  eq(look.pictureHosts, ["https://static.tvmaze.com/", "https://upload.wikimedia.org/"], "picture hosts");
  eq(await brain.posterFromAnswer(noPoster.id, "wikipedia-en", "not json"), null, "unreadable answer");
}
const withPoster = movies.items.find((t) => t.poster);
if (withPoster) eq(await brain.posterLookup(withPoster.id), null, "the provider's poster is used");

// ---- missing details (made-up files)
{
  const at = NOW + 60;
  const all = await brain.titles("movies", {}, 0, 500);
  const it = all.items.find((t) => /^[A-Za-z ]+$/.test(t.title));
  const year = ((await brain.detail(it.id)).meta.match(/\b(19|20)\d\d\b/) || ["2001"])[0];
  const crc = (b) => { let c = ~0; for (const x of b) { c ^= x; for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (c & 1 ? 0xedb88320 : 0); } return (~c >>> 0).toString(16).padStart(8, "0"); };
  const wikidata = gzipSync(["IPTViewer details file 1", [it.title.toLowerCase().replace(/ /g, ""), "m", 7, 7, year, "Japan", "", ""].join("\t"), "end\t1", ""].join("\n"));
  const ratings = gzipSync("tconst\taverageRating\tnumVotes\ntt0000007\t8.8\t2100000\n");
  const list = JSON.stringify({ wikidata: { sum: crc(wikidata), made: "2001-01-01" } });
  const read = async (b, name, file) => {
    await b.detailsOpen(name);
    for (let i = 0; i < file.length; i += 20) await b.readPiece(new Uint8Array(file.subarray(i, i + 20)));
    await b.detailsClose();
  };
  const japan = async (b) => (await b.filterValues("movies", "Country", {})).filter((v) => v.label === "Japan").map((v) => v.count);
  const badges = async (b) => (await b.titles("movies", {}, 0, 500)).items.map((t) => t.imdb + " " + t.votes).filter((x) => x !== " ");
  eq(await brain.detailsDue(list, at, true), true, "new titles are looked up");
  eq(await brain.detailsLines("reading"), ["Looking up…", "Looking up…"], "Settings while it runs");
  await fails(brain.detailsBegin("<html>busy</html>", at, true), "parse", "an unreadable list");
  await fails(brain.readPiece(new Uint8Array(1)), "invalid", "no file being read");
  const plan = await brain.detailsBegin(list, at, true);
  eq(plan, { files: ["wikidata"], ratings: "https://datasets.imdbws.com/title.ratings.tsv.gz" }, "what to read");
  await fails(read(brain, "wikidata", wikidata.subarray(0, 40)), "parse", "a file cut short");
  await fails(brain.detailsEnd(at), "invalid", "nothing is taken in without the whole file");
  await brain.detailsBegin(list, at, true);
  await read(brain, "wikidata", wikidata);
  // the fixtures' titles that say when they were added are newer than this database
  let asked = 0;
  for (let q = await brain.detailsQuestion(); q; q = await brain.detailsQuestion()) {
    asked++;
    ok(q.url.startsWith("https://query.wikidata.org/") ? /VALUES \?name/.test(q.query) : q.query === null && /search\/shows\?q=/.test(q.url), "a question to one of the two services");
    await brain.detailsAnswer(q.query ? '{"results":{"bindings":[]}}' : "[]");
  }
  ok(asked > 0, "new titles are asked about");
  await read(brain, "ratings", ratings);
  eq(await brain.detailsEnd(at), true, "something new is known");
  eq(await japan(brain), [], "the open lists stay as they are");
  eq(await badges(brain), ["8.8 2.1M"], "the IMDb badge shows at once");
  eq(await brain.badges([it.id, "m99999", "st1"]), [["8.8", "2.1M"], ["", ""], ["", ""]], "the badge of a tile drawn before");
  await brain.detailsFill();
  eq(await japan(brain), [1], "then filled in");
  eq(await badges(brain), ["8.8 2.1M"], "with the badge");
  ok((await brain.detailsLines(""))[1].startsWith("1 of "), "Settings says how many are rated");
  eq(await brain.detailsDue(list, at + 86400, true), false, "nothing is looked up twice");
  eq(await brain.detailsDue(list, at + 8 * 86400, true), true, "the ratings are read again after a week");
  eq(await brain.detailsDue(list.replace(crc(wikidata), "00000001"), at + 86400, true), true, "and a new version's files at once");
  // the next start, or another provider with the same title
  const text = await brain.detailsText();
  const lists = await brain.saveCatalogue();
  const next = makeBrain().brain;
  await next.loadDetails(text);
  await next.loadCatalogue(lists);
  eq(await japan(next), [1], "filled in at the next start");
  eq(await badges(next), ["8.8 2.1M"], "and rated");
}

// ---- settings
const set = await brain.settings();
eq(set.map((x) => [x.key, x.title, x.value]), [
  ["autoskip", "Skip intro automatically", "Off"],
  ["audio", "Preferred audio", "Arabic"],
  ["subs", "Subtitles by default", "Off"],
  ["textsize", "Text size", "Medium"],
  ["matches", "Matches", "On"],
], "settings");
eq(await brain.cycleSetting("audio"), "English", "cycle");
eq(saves.at(-1).what, "settings", "settings save event");

// export, then import into a fresh brain
const libBytes = [...saves].reverse().find((x) => x.what === "library").bytes;
const file = await brain.exportSettings("Home", [{ name: "Away", library: null }]);
ok(!file.includes(LOGIN.password) && !file.includes("line.example.test"), "no login or address in the settings file");
const other = makeBrain();
await other.brain.setLogin(LOGIN);
await other.brain.loadCatalogue(bytes.slice());
const pre = await other.brain.previewImport(file, "Home", []);
eq(pre.changes, true, "something to import");
ok(pre.lines.some((l) => l.startsWith("Home: ") && l.includes("1 in My list")), "preview names Home");
ok(pre.lines.includes("Away: no provider with this name here"), "an unknown provider");
ok(pre.lines.includes("1 setting changed"), "a setting changes");
await fails(other.brain.previewImport("{}", "Home", []), "file", "not a settings file");
const res = await other.brain.mergeImport(file, "Home", []);
ok(res.settings instanceof Uint8Array, "settings bytes to save");
eq(await other.brain.isInMyList(m.id), true, "My list arrived");
eq((await other.brain.settings())[1].value, "English", "the setting arrived");
eq((await other.brain.previewImport(file, "Home", [])).changes, false, "nothing new a second time");
// a provider that is not open gets its library back to save
const third = makeBrain();
await third.brain.loadCatalogue(bytes.slice());
const res3 = await third.brain.mergeImport(file, "Elsewhere", [{ name: "Home", library: null }]);
eq(res3.libraries.map((l) => l.name), ["Home"], "the closed provider's library comes back");
await third.brain.loadLibrary(res3.libraries[0].library);
eq(await third.brain.isInMyList(m.id), true, "and holds My list");
await third.brain.loadLibrary(libBytes);
eq(await third.brain.isInMyList(m.id), true, "saved library loads");

// ---- search: a newer search overtakes an older one
const [first, second] = await Promise.all([brain.search("a"), brain.search(m.title)]);
eq(first, null, "the older search is overtaken");
ok(second && second.query === m.title && second.movies.some((t) => t.id === m.id), "the newer search answers");
eq((await brain.suggestions(2027))[1], "ramadan 2027 egypt", "suggestions carry the year");

// ---- Live TV › Matches: beIN's channel list, then the schedule, saved as an app-wide value
{
  const at = 1_797_620_400; // Fri 18 Dec 2026 19:00 UTC, inside the recorded schedule's days
  await brain.loadMatches(null);
  const due = await brain.matchesDue(at, 3, false);
  ok(due.channels && due.channels.includes("tv-channel") && due.userAgent, "the channel list is due first");
  eq((await brain.matchesFromAnswer("channels", fixture("bein_tv_channel.json"), at)).ok, true, "channel list read");
  ok(saves.some((x) => x.what === "matches"), "the channel list is saved");
  // the made-up lists have no beIN channel: no schedule to ask for, and Matches says so
  eq((await brain.matchesDue(at, 3, true)).schedule, null, "no beIN channel, no schedule");
  const v = await brain.matchesView("All", at, 3);
  ok(typeof v.state === "string" && v.filter === "All" && Array.isArray(v.groups), "the Matches view");
  eq(v.live, 0, "nothing live on the made-up channels");
  ok(Array.isArray(await brain.logoSteps("All", at, 3, 5)), "logo lookups");
  eq(await brain.logoFromAnswer({ service: "tsdb", key: "x", url: "https://example.test" }, null, at), 0, "a failed lookup finds nothing");
}

// ---- the IPTViewer account (made-up answers; nothing is sent here)
{
  await brain.accountEndpoints("http://127.0.0.1:9");
  eq(await brain.accountCheck("a@b.co", "short"), "Use a password of at least 8 characters.", "short password refused before sending");
  const req = await brain.accountRequest("create", "a@b.co", "long-enough-1");
  ok(req.method === "POST" && req.url.includes("accounts:signUp") && req.headers["Content-Type"] === "application/json", "the create request");
  const a = await brain.accountAnswer("create", 200, JSON.stringify({ localId: "u1", email: "a@b.co", idToken: "idt", refreshToken: "rt-1", expiresIn: "3600" }));
  eq(a.account, { uid: "u1", email: "a@b.co", refresh: "rt-1" }, "signed in: the account to save");
  ok(await brain.syncPending(), "My list and the history changed: something to sync");
  const mine = [{ name: "Home", server: "http://home.example", username: "viewer", at: 1 }];
  let s = await brain.syncStart(mine, "Home");
  ok(s.send && s.send.url.endsWith("/sync/providers"), "the providers first");
  const sent = [];
  for (let i = 0; i < 12 && s.send; i++) {
    sent.push(s.send);
    // nothing on the service yet: each document is missing, then saved
    s = await brain.syncAnswer(s.send.method === "GET" ? 404 : 200, s.send.method === "GET" ? "{}" : JSON.stringify({ updateTime: "T" + i }), "Home");
  }
  ok(s.done && s.done.ok, "the sync ended well");
  eq(sent.filter((r) => r.method === "PATCH").length, 3, "providers, settings and Home's lists saved");
  ok(!sent.some((r) => r.body.includes(LOGIN.password)), "no IPTV password sent");
  eq(await brain.syncPending(), false, "nothing left to sync");
}

await brain.clearHistory();
eq(await brain.history(), [], "history cleared");
await brain.clearLogin();
await fails(brain.movieUrl(m.id, 0), "no-login", "signed out");

console.log(`brain walkthrough: ${checks} checks passed`);
