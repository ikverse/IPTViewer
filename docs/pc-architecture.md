# PC version — architecture and working rules

Read `CLAUDE.md` and `PLAN.md` first. This note says how the PC app is split, what each
part offers the others, and the rules every session building a part follows.

## Parts

Each part is its own Cargo project for now (own `Cargo.toml`, `Cargo.lock`, `target/`), so
parts can be built at the same time without blocking each other. They are joined into one
workspace and one `app` when all three work.

| Folder | Crate | Job | Must not depend on |
|---|---|---|---|
| `core` (shared; in the PC workspace as `../core`) | `iptviewer-core` | Xtream client, local catalogue, name and tag rules, search, watch positions, skip marks, favourites | Slint, mpv, any UI |
| `pc/crates/player` | `iptviewer-player` | libmpv wrapper and drawing video inside a Slint window | core, ui |
| `pc/crates/ui` | `iptviewer-ui` | The mockup's look in Slint: components, screens, focus navigation, on sample data | core, player |
| `pc/crates/app` (later) | `iptviewer` | Joins the three, adds player controls, login, settings, installer | — |

## What each part offers

### core
- `xtream`: login check and the list requests (`get_live_categories`, `get_live_streams`,
  `get_vod_categories`, `get_vod_streams`, `get_series_categories`, `get_series`,
  `get_series_info`), plus stream URL building (no guide request: there is no guide). Tested against recorded
  responses, never against the live provider. The password is passed in by the caller and
  is never written to disk or logs by this crate.
- `tags`: the name and tag rules for any Xtream provider (started as a port of the
  mockup's `readCategory`, `readTitle`, `readChannel`, `buildTitles`, `keyOf`; the Rust
  core is now the reference). Provider fields first (series genre and release date), then
  the category name read in parts, then the title. Words come from the word file
  (`shared/words.json`, below); per-provider habits are learned at sync time (`learn`).
- `learn`: bracket codes and channel-name prefixes learned from the provider's own lists.
- `catalogue`: SQLite store of channels (with versions), movies, series, categories, tags;
  full replace on sync; `last_synced`.
- `search`: the mockup's search (tag words from the word file, multi-word phrases, names in
  every script, Arabic normalising, typo tolerance, exact-name-wins fallback), plus a
  title's cast (weighted ×0.5). Plots are kept on titles but not searched.
  In memory, must answer in a few milliseconds on the full lists.
- `library`: watch positions (resume = saved − 5 s, finished at 95%), continue-watching
  order, skip marks (intro from the start, outro from the end), favourites.
- Results are plain Rust structs with `serde`; no UI types.

### player
- `Player`: `load(url, start_seconds)`, `play`, `pause`, `seek`, `stop`, `set_volume`,
  `set_mute`, audio and subtitle track lists and selection, `position`, `duration`,
  `save_frame(path)` for the left-off picture, and events (position, ended, error, tracks).
- A way to show the video as the background of a Slint window, with Slint items drawn on top.
- An `examples/` program proving it on a public test video.

### ui
- Slint components matching the mockup one for one: top bar, poster tile, wide tile, row,
  tab row, filter row with sliding value row, channel row, episode row with left-off
  picture, buttons, toast, player overlay parts.
- Screens: Home, Live TV, Movies, Series, Detail, Search (with on-screen keyboard),
  and (added to the mockup 2026-12-13) Sign in, First sync, Account expired, Settings,
  My list, the profile menu, the favourite star, the stream-error message and the
  no-internet bar. The mockup's "Mockup only" settings group is not built.
- Focus navigation with the mockup's rules: arrows + Enter + Esc/Backspace only; Left and
  Right never jump rows; Up and Down go to the nearest row; rows scroll to keep focus in view.
- View models are plain Slint structs filled from a sample-data file, so the screens run
  without core. Callbacks (open, play, filter chosen, search text) are exposed for `app`.

## The word file (`shared/words.json`)

Which words mean what, shared by every version (the PC core builds it in; Android and
Samsung read the same file). Every word is compared after `norm` (lower case, accents and
Arabic letter variants folded, punctuation as spaces), so write words plainly; several words
make a phrase ("box office", "رسوم متحركة"), matched longest first.

| Section | Entry | Meaning |
|---|---|---|
| `languages` | `name`, `words`, `short`, `country` | A Language tag. `country` is what the word means in a live category ("TURKISH CHANNELS" → Turkey). |
| `countries` | `name`, `iso2`, `words`, `short`, `codes` | A Country tag. `codes` are channel-name prefixes ("US", "USA") read as this country. |
| `genres` | `name`, `for`, `words` | A Genre tag; `for` is `all`, `titles` or `channels`. |
| `collections` | `name`, `words`, `short` | A Collection tag. "Ramadan" with a year becomes "Ramadan 2026" and implies Arabic. |
| `audio` | `name`, `words`, `short` | Dubbed / Subtitled. |
| `qualities` | `name`, `words` | 4K, FHD, HD, SD, CAM. |
| `types` | `name`, `words` | Movies, Series, Channels (search words that pick a kind). |
| `notActor` | list of words | Words that stop a category being read as a person's name. |
| `scripts` | `language`, `ranges` | Unicode ranges (hex) giving a title's language when nothing else does. |

- `words` are read in category names and understood in search. `short` forms (EN, TR, AR,
  RM, EG, DB, SUB) are read in category names only: too short to be safe in search.
- One phrase may mean several things ("حركة ومغامرة" is Action and Adventure).
- A category is read as an actor shelf only when no part of it is a word from this file.
- To support a new provider's spelling, add the word here; no code changes.

## The reference

- `mockup/index.html` is the exact reference for the PC app: 1920×1080 design, scaled to
  the window keeping its proportions. Sizes, colours, spacing, wording and focus style come
  from `mockup/styles.css` and `mockup/src/big-screen-extra.css`; behaviour from
  `mockup/src/big-screen.js`.
- Colours: ground `#0B0B0F`, text `#F4F2EE`, coral `#FF5A3C`. Font: Manrope 400/600/800,
  Noto Sans Arabic for Arabic. Logo and icon: `brand/`.

## Rules for every session

1. **Stay in your folder.** Write only inside your own `pc/crates/<part>/` (and
   `shared/` if your brief says so). Do not edit `PLAN.md`, `CLAUDE.md`, `docs/`, `mockup/`
   or another part.
2. **Do not commit, switch branches, or push.** The supervising session handles git.
3. **Never ask for, read, type or store the IPTV login.** Nothing is tested against the
   live provider. Real data for tests is in `sample/` (lists only, no login).
4. **Private data:** nothing from `sample/` or `mockup/src/data.js` is copied into a crate's
   source or test fixtures. Tests read `sample/` from disk and are skipped if it is absent.
   Fixtures you write yourself use made-up titles.
5. **Nothing appears on the user's screen.** No window is opened in front of the user's
   work. Check UI by rendering to image files without a visible window. If a step truly
   needs a visible window, stop and say so.
6. **Downloads need the user's yes.** Crates from crates.io through `cargo` are fine.
   Any other file (libmpv, fonts, tools) is not fetched until the exact file name, source
   and size have been stated and the user has agreed.
7. **Check current documentation** for Slint and libmpv instead of working from memory;
   pin the versions you used in `Cargo.toml`.
8. **No guessed numbers.** Report what was run and what it printed.
9. **Finish with a report:** what works, how it was checked, what is not done, and
   anything another part needs to know. Put it in `pc/crates/<part>/STATUS.md`.
