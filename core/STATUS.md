# iptviewer-core: status

Crate `iptviewer-core` in `core/` (moved from `pc/crates/core` on 2026-12-15): its own Cargo project, with no UI or video
dependencies. Built and tested with Rust 1.97.0 (msvc) and Node v24.18.0 on 2026-12-12.

**Generic name and tag rules (2026-12-13):** the rules now read any Xtream provider, checked
on both providers in `sample/` and `sample/provider2/`. The Rust core is now the reference;
the JavaScript parity test is retired (`tests/parity.rs`, `tests/js/dump.js` removed; the
mockup is unchanged). See "Generic rules" below for the before/after table and every
deliberate change to provider 1.


**Batch 4 (2026-12-13):** `Library::export_data()` (positions, last episodes, skip marks,
favourites as `LibraryData`, serde), `merge_data()` (favourites added; a position or last
episode only if newer; marks only where none), `merge_preview()` (the same count, nothing
changed: a rolled-back savepoint) and `settings_all()`. Tested in `tests/store_library.rs`
`export_and_merge`. The "Other" filter value lives in the ui crate: `facet_values` and the
parity test are unchanged.

**Version 3 (2026-12-13):** no change to core (window shapes, interface fixes, the player's top bar and key modes are in the ui crate; the keyless posters are in the app crate). `cargo test` passed again unchanged: 3 + 1 + 1 + 6 + 7 + 1.

**Version 2 (2026-12-13):** no change to core. Several providers, settings shared between them, and the poster lookup all live in the app crate. They use only the existing API: `Library::open` per provider folder, its `setting`/`set_setting` on a shared `settings.db`, and `Client::account`. `cargo test` passed again unchanged: 3 + 1 + 1 + 6 + 7 + 1.

## What works

| Module | What it does | How it was checked |
|---|---|---|
| `tags` | Name and tag rules for any provider: provider fields first, category names read in parts, titles; season words removed from series names; remakes kept apart; the channel merge; `facetValues`, `usableFacets`, `caption`, `metaLine`, `tagLine` | `tests/providers.rs` on both providers' full lists, unit tests with made-up names. (Batch 1: 0 mismatches against the JavaScript.) |
| `words` | Loads `shared/words.json` (built in): what each word means, channel codes, scripts | Unit test |
| `learn` | Learns a provider's bracket codes and channel-name prefixes at sync time | Unit test; provider 1's 27 fixed codes are learned (`tests/providers.rs`) |
| `search` | `WORDS` (from the word file), `PHRASES`, `score`, `tokenScore`, `lev`, `plainSearch` and `search`, the exact-name-wins fallback; every script; cast (×0.5); plots are not searched | `shared/search-cases.json` (25 cases) unchanged and passing. Worst query 5–7 ms on provider 1, 12.8 ms on provider 2 (release build; searching provider 2's series cast is most of the extra time: without it, 6 ms). |
| `xtream` | Account check, the six lists, `get_series_info`, stream addresses (live, movie, episode), lenient parsing | Hand-written responses with made-up titles, and the saved lists in `sample/`. Never run against a live server. |
| `catalogue` | SQLite store (bundled) of the provider lists, merged channels with their versions, movies, series and tags. Full replace in one transaction, `last_synced`, `load()` | Round trip: loaded result equals built result, both on test files and on the full lists. Loading the full lists takes 82 ms. |
| `library` | Watch positions, resume and finished rules, continue watching (with the next episode), skip marks, favourites | Unit tests on an in-memory database |

### Matching the JavaScript exactly (batch 1; `norm` now keeps every script, see above)

- **Arabic ranges** are copied by exact code point from `shared.js`:
  - `norm` removes U+0300–036F, U+0610–061A, U+064B–065F, U+0670 and U+0640.
  - It keeps a–z, 0–9 and U+0621–064A.
  - It folds أ إ آ ٱ to ا, ى to ي, ة to ه, ؤ to و and ئ to ي.
- **JavaScript quirks** are reproduced where Rust differs:
  - JavaScript's own whitespace set is used (it differs from Rust's at U+0085 and U+FEFF).
  - Digits are ASCII only (Rust's `\d` matches every script's digits).
  - Case-insensitive matching is ASCII only (Rust's `(?i)` would let `ſ` match `s`).
  - String lengths and edit distances are counted in UTF-16 units.
  - Sorts are stable, and the score arithmetic runs in the same order.
- **Copies:** each merged title also keeps its provider copies (`Title::copies`: stream id, raw name, category, extension, qualities), so the app knows what to play. Each channel version keeps its `stream_id` and `epg_channel_id`.
- **Search speed:** the typo-distance check stops as soon as the distance must be above the limit, and each distinct word is scored once per query. Results are unchanged; the parity test confirms this.

## Generic rules (2026-12-13)

From `cargo run -p iptviewer-core --release --example provider-report -- <folder>`, before
(batch 1 rules) and after. Coverage is the share of entries with at least one value.

| | Provider 1 before | Provider 1 after | Provider 2 before | Provider 2 after |
|---|---|---|---|---|
| Entries: channels / movies / series | 1,341 / 17,116 / 6,487 | 1,341 / 17,115 / 6,451 | 11,210 / 18,314 / 8,245 | 11,075 / 18,290 / 8,107 |
| Titles with no tag | 63 of 23,603 | 30 of 23,566 | 6,624 of 26,559 | 915 of 26,397 |
| Movies: language / genre / year | 90% / 45% / 26% | 92% / 45% / 26% | 22% / 22% / 21% | 50% / 34% / 29% |
| Movies: collection / actor | 24% / 4% | 24% / 4% | 10% / 2% | 17% / 10% |
| Series: language / genre / year | 89% / 23% / 57% | 89% / 24% / 57% | 52% / 12% / 27% | 75% / 88% / 89% |
| Channels: country / genre | 63% / 23% | 63% / 24% | 32% / 4% | 81% / 5% |
| Channels with no tag | 113 | 110 | 4,539 | 1,091 |
| Movies merged across different years | 0 | 0 | 5 | 0 |
| Series split by season or part | 31 in 68 entries* | 1 in 2 | 64 in 171* | 2 in 5 |
| Names search cannot read | 160 | 0 | 78 | 0 |
| Channel names still starting with "CODE:" | 2 | 2 | 8,750 | 44 |
| Wrong actors (generic shelves) | 0 | 0 | Romantic, Scifi, Fantsay, Historical, 3d | 0 |
| Search, worst of 36 queries (release, best of 3 runs) | 4.5 ms | 4.9–6.8 ms | 6.2 ms | 12.8 ms |

\* counted by the report's own season check, which is looser than the 7 / 88 counted by hand
(it also catches names like "… 2", the second film of a series, and yearly shows).

Provider fields kept on provider 2's merged titles: rating on 20,588, cast on 6,217 series,
plot on 3,867 series. Cast is searched; plot is not (dropped from search on 2026-12-14 for
speed: worst query 14–17 ms → 12.8 ms, index build 255 → 123 ms). Logos are kept on channels (5,285 after merging).

### Deliberate changes to provider 1 (all checked title by title against batch 1)

- **No count went down for movies or channels.** Movies gained 315 languages: Arabic from
  the title's script on 326 titles that had no language (and a few Chinese, Korean, Thai,
  Russian, Japanese, Hebrew), plus Documentary (+133: the "DISCOVERY MOVIES" shelf) and History
  (+393: the "DOCUMENTARY HISTORE" shelf) genres. Channels gained Theatre (+12), country (+3), quality.
- **36 series joined**: seasons and parts ("… ج2", "… الموسم 2", "… S2") and yearly shows
  ("… 2025", "… 2026") are one series now. Their merge keys changed, so a watch position
  saved on one of those 36 season entries no longer matches (the series key is the joined
  name). Series counts fall by at most the 36 joined entries (e.g. language 5,796 → 5,760).
- **Titles cleaned**: dots used as spaces become spaces ("Avatar Fire and.Ash", "Story.2.Goes"),
  dots used as apostrophes become apostrophes ("Popper's", "Don't"), a trailing dot is removed
  ("Mad Max."), abbreviations keep theirs ("C.O.G.", "K.G.F:", "Mr.", "Ltd.", "No.237").
  60 movie names changed this way; keys are unchanged for all but 6 (".2026" now read as the
  year: those 6 join their yearless copy or lose the year from the name).
- **Two titles appear** that batch 1 dropped because the whole name looked like a year:
  the film "2012" and the series "1983". One copy named only "Cam FR" is still dropped.
- **Bracket codes are learned**, not fixed: the same 25 letter codes plus HEVC; H265 and DB
  are read as codec and audio words as before.
- **Search** understands more words (from the word file: e.g. "netflix", "history",
  "mystery", "kurdish", country names) and every script; the 25 shared cases are unchanged.

## Commands run and their output

All commands were run in the crate's folder (then `pc/crates/core`, now `core/`).

### `cargo test --workspace` (from `pc`, 2026-12-13, after the generic rules)

Debug build, every crate. Core:

```
test result: ok. 8 passed   (unit tests in src/: tags, words, learn, search)
test result: ok. 1 passed   (tests/old_catalogue.rs: a batch 1 database still loads)
test result: ok. 2 passed   (tests/providers.rs: provider 1 no worse, provider 2 minimum coverage)
test result: ok. 1 passed   (tests/search_cases.rs: 25 shared cases)
test result: ok. 7 passed   (tests/store_library.rs)
test result: ok. 7 passed   (tests/xtream.rs)
```

The app, player and ui crates compile and their tests pass unchanged. `cargo check -p
iptviewer-core --no-default-features` builds the library, the report and the new tests
(without `storage` and `network`); `tests/store_library.rs` and `tests/xtream.rs` need those
features, as before.

### `cargo run -p iptviewer-core --release --example provider-report -- <folder>`

Prints, for any folder of the six lists: counts, coverage per facet, titles with no tag,
merges across different years, series split by season, names search cannot read, channel
prefixes left, which provider fields are filled and kept, search timings, top values per
facet, and the categories holding the most untagged titles. It prints no titles, so its
output can be shared. The table above comes from it.

### Batch 1 (2026-12-12): the parity test, now retired

Until the generic rules, `tests/parity.rs` ran the mockup's JavaScript (`node`) on the same
lists and compared every category, title, channel, phrase, facet value and 27 search
queries: 0 mismatches, worst query 3.61 ms. Since the rules now go further than the
mockup's, the Rust core is the reference and the test was removed.

## Differences from the JavaScript (batch 1), on purpose

- **No guide programmes in search.** The mockup also searched made-up guide programmes. They never affect the channel, movie or series results, so they're left out. The app has no guide (removed on 2026-12-15).
- **Favourites and watch history are passed in.** In the mockup they're hard-coded: `FAVS`, and a seeded `localStorage`. Here they come in through `SearchContext`. `Library::search_context()` builds it. The parity test uses the mockup's FAVS keys and no history.
- **Rows with an unknown category.** The JavaScript would crash on a row whose category id isn't in the category list. Rust reads it as no category. This never happens in the real lists.
- **The word "constructor".** In JavaScript, a title or search word "constructor" hits a built-in object property: it crashes the merge or adds an empty tag. Rust doesn't have this bug. It doesn't occur in the real lists.
- **`localeCompare`** (used to break ties when filter values have equal counts) is approximated, not full ICU collation. All filter value lists match on the real data.

## Private data

- No titles from `sample/` or `mockup/src/data.js` are in the source or the test files.
- `tests/fixtures/` holds only made-up names and servers, written by hand.
- The test queries and `shared/search-cases.json` contain only public names: channel brands (beIN, MBC, Al Jazeera) and well-known film titles (Knight and Day, Mission Impossible, Top Gun Maverick).
- Test output files go to `pc/target/`, which `.gitignore` excludes.
- **The password:**
  - It lives only in memory, in `Credentials`. Its `Debug` output prints `***`.
  - Network errors are masked, both plain and URL-encoded. A test checks this against a closed local port.
  - The account check ignores the password the provider echoes back.
  - **Stream addresses must contain it** (that's the Xtream format). The app and player must never log a stream address.

## Not done

- **Not tried against a real provider** (by design). `Client` has only been exercised against a closed local port.
- **HTTPS** uses Windows' own TLS (`native-tls`) with the Windows certificate store. It compiles, but no HTTPS request has been made.
- **No resume on sync failure.** A sync fetches all six lists and then replaces the catalogue. If any request fails, the old catalogue stays. There is no partial or incremental sync.
- **No recent-searches list.** `PLAN.md` mentions one; it isn't in this crate yet.
- **There is no guide.** The provider sends none, so `get_short_epg` is not read at all (the guide was removed on 15 December 2026). Channels still keep their `epg_channel_id`, so the saved catalogue's format is unchanged.
- **Episode lengths come from the player.** `library` stores whatever length the caller passes.

## Public API (for `app`)

```rust
use iptviewer_core::*;

// login and sync
let creds  = Credentials::new(server, username, password);   // password typed on the login screen
let client = Client::new(creds);
let acct: Account = client.account()?;                        // acct.auth, status, expires, max_connections
let mut store = CatalogueStore::open(path)?;                  // or open_in_memory()
let catalog: Catalog = sync(&client, &mut store, unix_now)?;  // fetch six lists + full replace
let catalog: Option<Catalog> = store.load()?;                 // at start-up; None before first sync
store.last_synced()?;                                         // Option<i64> unix seconds

// what the screens show
catalog.channels: Vec<Channel>   // number, key, name, shelf, color, logo, versions (best first), tags
catalog.movies / catalog.series: Vec<Title>   // key, title, poster, color, categories, raws, tags, copies,
                                               // rating (Option<f64>, out of 10), cast, plot (not shown yet)
catalog.habits: learn::Habits    // bracket codes and prefixed live categories learned at sync
catalog.shelves: Vec<String>     // Live TV shelves in order
tags::facet_values(&catalog.movies, Facet::Genre, &filters) -> Vec<FacetValue>  // filter rows
tags::usable_facets(&catalog.movies) -> Vec<Facet>
tags::caption(&t.tags), tags::meta_line(&t.tags), tags::tag_line(&t.tags)

// search
let index = SearchIndex::new(&catalog);                       // ~40 ms (provider 2: ~120 ms); rebuild after each sync
let ctx = library.search_context()?;                          // favourites + started titles
let r: SearchResult = index.search(&catalog, text, &ctx);     // r.tags, r.filters, r.kind,
                                                              // r.channels / r.movies / r.series (indexes)

// playing
client.live_url(version.stream_id, "ts");                     // contains the password: never log
client.movie_url(copy.stream_id, &copy.extension);
let info: SeriesInfo = client.series_info(series_copy.stream_id)?;   // seasons, episodes (sorted)
client.episode_url(&episode.id, &episode.extension);
info.next_episode(season, episode_num);

// library
let library = Library::open(path)?;
library.save_position(&WatchItem::movie(&title.key), pos, len, unix_ms, None)?;
library.save_position(&WatchItem::episode(&series.key, se, ep), pos, len, unix_ms,
                      Some(NextEpisode { season, episode }))?;
library.start_position(&item)?;          // 0 if new or finished (>=95%), else saved - 5 s
library.percent(&item)?;
library.continue_watching()?;            // Vec<ContinueEntry>, newest first, up_next for next episodes
library.marks(FavouriteKind::Series, &key)?;                  // Marks { intro, outro }
library.set_intro(kind, &key, start, end)?; library.set_outro(kind, &key, pos, len)?; library.clear_marks(kind, &key)?;
skip_offer(&marks, pos, len, is_last) -> Option<SkipOffer>    // .label(): "Skip intro" / "Next episode" / "Skip credits"
library.set_favourite(FavouriteKind::Channel, &channel.key, true, unix_ms)?;
library.favourites(kind)?; library.is_favourite(kind, &key)?;
```

- Everything returns `Result<_, Error>`, and error messages never contain the password.
- All result types are plain structs with `serde` and carry no UI types.
- **Keys:** `Title::key` and `Channel::key` (the merge key) stay the same across syncs. Use them for positions, favourites and marks, not the list indexes.

## Dependencies (pinned in Cargo.toml)

| Crate | Version | Notes |
|---|---|---|
| serde | 1.0.230 | |
| serde_json | 1.0.157 | |
| fancy-regex | 0.21.0 | for the lookbehind the JavaScript rules use |
| unicode-normalization | 0.1.26 | |
| rusqlite | 0.44.0 | `bundled` |
| ureq | 3.6.0 | default features off; `native-tls-no-default` and `gzip` |
| base64 | 0.23.1 | |

`ureq`'s default TLS backend (aws-lc-rs) was avoided, because it needs extra build tools on Windows.
