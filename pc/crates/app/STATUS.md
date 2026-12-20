# iptviewer (app) — status (2026-12-13)

One Cargo project producing `iptviewer.exe`. It joins `iptviewer-core`, `iptviewer-player` and
`iptviewer-ui` (path dependencies). Rust 1.97.0, Slint `=1.19.1`.

**In short:** it builds with no warnings. 19 headless tests pass (with batch 4's `backup.rs`) against made-up providers,
made-up poster services (TVmaze and Wikipedia stand-ins on 127.0.0.1) and a fake player, plus
one test of the real hidden frame grab. The app has **never** opened a visible window and
**never** talked to the real provider, TVmaze or Wikipedia; those are for your run (see the
end).

## Version 3, 2026-12-13

| # | Change | Checked by |
|---|---|---|
| 1 | **Any window shape** (ui crate): the stage fills the window from 1440 wide and 1080 tall (design pixels) up; columns come and go, lists use the height. The clock leaves the top bar below a 1560-wide stage; the Live TV preview below 1680. | ui `tests/shapes.rs`, pictures in `ui/compare/shapes/` |
| 2 | **Interface fixes** (ui crate): long notes wrap, empty Home rows are left out, category names stay on one line. | ui pictures 36–40 |
| 3 | **Posters with no key.** TMDB is gone: its Settings row and box, the code and its tests. Version 2's key ("IPTViewer/tmdb") is **deleted from the credential store at start**. Order now: (1) **TVmaze** for series; (2) **Wikipedia** for movies and series, Arabic Wikipedia first for Arabic titles, then English; (3) a frame of the stream. Settings › About: "Series posters from TVmaze.com (CC BY-SA)". | `keyless_posters_in_order`, `missing_posters_through_the_app`, `nothing_found_is_not_looked_up_again`, `lookups_wait_while_something_plays` |
| 4 | **Player top bar** and **5 keys follow the last click** (ui crate). | ui focus walk `player_key_modes`, pictures 18–23, 35 |
| 6 | **Sideways rows** (ui crate): Movies/Series filter rows end at the grid's edge; the grid sits 40 px under an open value row; Home rows scroll sideways (catalogue rows hold 60, the others all) with edge fades, chevrons on hover, wheel, Shift+wheel and drag. Posters are asked for only as tiles come into view. | ui `tests/rows.rs`, pictures in `ui/compare/rows/` |

## Batch 4, 2026-12-13: Export and Import settings

- **Export settings:** Windows' own Save dialog (comdlg32, `windows-sys` feature
  `Win32_UI_Controls_Dialogs`, no new crate), suggesting `IPTViewer-settings.json`, then one
  JSON file: `{"format":"IPTViewer settings","version":1,"settings":{...},"providers":[{"name",
  "library":{positions,last_episodes,marks,favourites}}]}`. Only the known settings with known
  values; per provider only its **name**, the catalogue's keys and numbers. Never a login,
  password, server address, user name or stream link (the test checks the file text for them).
  Toast: "Settings saved to <file name>". Cancelling writes nothing.
- **Import settings:** the Open dialog; a file that is not such a file is refused with a toast.
  Providers are matched **by name**; one with no match here is listed ("no provider with this
  name here") and skipped. The first press shows what it would add, e.g. "Home: 1 in My list,
  1 favourite channel" and "1 setting changed"; nothing changes yet. The second press merges:
  favourites are added (none removed), a watch position or last episode replaces the stored
  one only if newer, skip marks go only to titles with none. A file with nothing new says so.
- The dialogs sit behind `files::FilePicker`; tests answer with a path (`FakeFiles`), so no
  dialog opens in tests. Code: `src/files.rs`, `src/backup.rs`, `App::export_settings`,
  `import_settings`, `import_confirmed`. Test: `tests/backup.rs` (round trip between two data
  folders, the no-secrets check, the second press, cancel, matching by name, a repeat import).

**Poster lookup details:**
- Only the title is sent (TVmaze `q=`, Wikipedia `gsrsearch=`); never the year, the provider or
  anything about you. The User-Agent is "IPTViewer/0.1 (private family player)".
- TVmaze: `/search/shows?q=<title>`; of the first five shows, the first whose name is the
  title (letters compared without case, Arabic letter forms folded) and, if the provider gives
  a year, that started within a year of it. Its `image.original` picture.
- Wikipedia: `/w/api.php?action=query&generator=search&gsrlimit=5&prop=pageimages|description
  &pithumbsize=500&pilicense=any`; the first article whose name is the title (a "(film)",
  "(TV series)", "(2026 film)" or "(مسلسل)" after it is fine), that is a film or a series by
  its short description or those brackets (an article with neither is taken on its name), and
  gives no other year. The picture at the top of that article, at most 500 px.
- Pictures are fetched only from `static.tvmaze.com` and `upload.wikimedia.org`.
- One call at a time, at least 0.5 s between calls to the same service, a new connection
  each call; "too many requests" (429) waits (Retry-After, 1–10 s) and asks again, 3 tries.
  TVmaze allows at least 20 calls per 10 s; Wikipedia asks for calls one after another.
- What the earlier versions found nothing for is tried once more: the old `art\misses.txt` is
  deleted and misses now go to `art\misses-v3.txt`. Pictures already found (including frames)
  are kept.
- Wikipedia's posters are usually non-free "fair use" files; they are only shown in this app.
- **How often real titles are found is not known.** The tests use made-up services and
  made-up titles, so they prove the order and the rules, not the match rate. For Arabic,
  Turkish and Ramadan series in particular, TVmaze and Wikipedia may have few of them, or
  under other names; the frame grab then fills in.

**The black band round the video (item 4): not fixed, cause found as far as it can be
without your streams.** The app draws nothing black over the video: with video playing, the
window, the stage and the player screen are transparent, and the only thing drawn over the
picture is the shading (now only while the controls show). The player crate's own proof
picture (`player/proof/composited.png`, 1440×810, a test video) reaches all four edges with
no dark border. mpv itself adds black only on the two sides where the stream's shape differs
from the window's. A band on all four sides is therefore most likely inside those channels'
own picture: SD broadcast feeds carry a black frame round the picture (for example 720-wide
video with about 702 used), which scaled to a 1920 screen is roughly 20–35 px. Removing it
means cropping the picture in mpv (automatic black-border detection, or a fixed small zoom),
which is a change in the player crate and needs its own approval.



## Version 2 (after your first run), 2026-12-13

| # | Change | Checked by |
|---|---|---|
| 1 | **Several providers.** Sign in asks for a **Name** first. The app opens on **Choose a provider** (Sign in when there are none). Each row shows the name, the account status and the last sync. The status is one of: Active until …, Active, no end date, Expired, Can't be reached, Login not accepted, Signed out, Checking…. It is checked in the background each time the list opens. Choosing a provider opens its Home (the first time: the sync; signed out: Sign in with its name and address filled in). **Add provider** opens Sign in, with Back to the list. **Remove** needs a second press and deletes that provider's login, catalogue, history, My list, posters and pictures. The profile menu has **Switch provider**. **Sign out** signs out of the open provider only and keeps its lists. Settings are shared by all providers. | `several_providers_each_with_their_own_lists`, `first_version_data_moves_to_provider_one`, `wrong_password`, `expired_account`, `favourites_and_my_list_are_kept` |
| 1 | **Your existing data** moves to provider "p1" at the first start, named after the host. The old login moves from "IPTViewer/provider" to "IPTViewer/provider/p1". The old settings are copied to the shared `settings.db`. This happens once. | `first_version_data_moves_to_provider_one` (old layout → p1, old setting and My list kept, a second start moves nothing) |
| 2 | **No Windows title bar.** The app draws its own minimise, maximise/restore and close (mouse only) after the profile circle; on bare screens they sit top right; in the player they show and hide with the controls. The top bar drags the window, a double-click maximises, the edges resize. F still toggles full screen. | Builds; the buttons are in the ui crate's pictures 34 and 35. **Not run in a real window** (see the end). |
| 4 | Click outside closes panels (ui crate). | ui tests |
| 5 | **Movie Quality**: the player's Quality list plays that copy of the movie. | `movie_quality_plays_that_copy` |
| 7 | **Missing posters** (movies and the series' main poster): (a) **TMDB**, with the key from Settings › TMDB key; (b) otherwise **a frame of the stream**, taken by a second, hidden libmpv (no window, no sound) about a tenth of the way in. Done one title at a time, only for titles on screen, never while something plays. Found pictures are kept per provider; titles with nothing found are remembered and not looked up again (a new TMDB key tries them again). A poster the provider names but that cannot be downloaded is looked up the same way. | `tmdb_key_then_frames_for_missing_posters`, `tmdb_token_goes_in_a_header_and_busy_answers_wait`, `nothing_found_is_not_looked_up_again`, `lookups_wait_while_something_plays`, `the_hidden_player_takes_a_frame` (real libmpv on a test picture mpv draws itself) |

**TMDB key details (version 2; TMDB was removed in version 3):**
- It is kept in Windows' credential store as "IPTViewer/tmdb" and is never shown, logged or written to a file. The tests check the log and every visible text.
- A long read-access token (it starts with "eyJ") is sent in an `Authorization: Bearer` header.
- A short API key goes in the address as `api_key`. Addresses are never logged.
- A "too many requests" answer (429) waits and asks again.
- The search is by title and year, falling back to title only; then the title's posters (English or no-language first).

## What works, and how it was checked

All checks are headless: no window on screen, no sound, made-up data only.

| Part | What it does | Checked by |
|---|---|---|
| Window shell (`main.rs`) | winit + FemtoVG + OpenGL (`select_backend`) → window → `Player::new` → `attach_video` → show; streams load on Play. Stage scaled by transform, video underlay on. No console in release. | Builds. **Not run** (it would open a window). |
| Real data (`convert.rs`, `store.rs`) | Core catalogue → the screens' structures. Ids "st12"/"m40"/"s3" map to the core's stable keys. Home uses the mockup's rows with the current year; empty rows are hidden. Live TV, Movies, Series, filters with counts, Detail, My list and favourites all come from core. | `sign_in_sync_and_home`, `favourites_and_my_list_are_kept` |
| Posters (`posters.rs`) | 4 background threads, newest request first, cached in `posters\`, shrunk to at most 480×720, handed to the screens in batches. Nothing blocks the UI thread. | `sign_in_sync_and_home`: the Home banner poster arrives from the fake server and is cached on disk |
| Sign in and sync (`account.rs`, `app.rs`) | Account check, then the six lists one by one with real progress, then one replace. The login is saved in Windows' credential store only after the provider accepts it (a new provider joins the list only then). Wrong login, unreachable provider and expired account each show their screen. A failed refresh keeps the old catalogue and shows "Couldn't refresh. Your saved catalogue is still here." plus the no-internet bar. Daily background refresh. Sign out removes that provider's login. | `sign_in_sync_and_home`, `wrong_password`, `expired_account`, `provider_not_reachable`, `failed_refresh_keeps_the_catalogue`, `first_version_data_moves_to_provider_one` |
| Search (`search.rs`) | Core `SearchIndex` on its own thread (rebuilt after each sync); only the latest text is searched; favourites and history come from `Library::search_context()`. | `search_uses_the_core_index` (including a typo) |
| Video (`playback.rs`, `app.rs`) | Play loads the stream: the best channel version, the best-quality movie copy (or the one chosen in Quality), or the episode. Wired: pause, seek, restart, volume, mute, full screen, audio and subtitle tracks (with the Playback settings applied), channel up/down and list, quality, next episode, close. Player events come back through `invoke_from_event_loop`. Stream errors show the error state; Try again and Try another version reload. | `positions_are_saved_and_resumed`, `channels_versions_tracks_and_errors`, `episodes_come_from_the_provider` (fake player) |
| Watch state | Saved every 5 s of playing, on pause and on leaving. Resumes 5 s earlier ("Resuming from 2:06"). Finished at 95%. Left-off picture: `save_frame` first, then stop (after the picture, or after 1 s at most), shown in Continue watching and on episode rows. Skip marks, My list, favourites and settings are kept in the core `Library`. | `positions_are_saved_and_resumed`, `favourites_and_my_list_are_kept` |
| Episodes | `get_series_info` on a background thread when a series page opens; seasons, episode names, lengths. | `episodes_come_from_the_provider` |
| Privacy | The log masks addresses to their host and replaces the password and username, plain or URL-encoded. Stream addresses are passed only to the player. | Every test ends with `assert_clean`: the made-up password, the username, `/live/`, `/movie/` and `/series/` appear in no log line, error line, toast or player text, while the fake player did receive the full address |

### Commands run and their output

In `pc/crates/app`:

Version 3, 2026-12-13:

```
cargo build --all-targets   → Finished, 0 warnings
cargo test                  → flow: 11 passed; providers: 7 passed (about 22 s); credential_store: 1 ignored (on purpose)
cargo build --release       → target\release\iptviewer.exe, 24,678,400 bytes (with item 6)
                            (since the shared build of 2026-12-13 the program is at pc\target\release\iptviewer.exe)
pc/crates/core:   cargo test → 3 + 1 + 1 + 6 + 7 + 1 passed
pc/crates/player: cargo test → 13 + 1 passed (unchanged crate)
```

Version 2, 2026-12-13:

```
cargo build --all-targets   → Finished, 0 warnings
cargo test                  → flow: 11 passed; providers: 7 passed; credential_store: 1 ignored (on purpose)
cargo test --test flow --test providers → run 3 times: 11 + 7 passed each time (flow 2.3–2.7 s, providers about 21 s)
cargo build --release       → target\release\iptviewer.exe, 24,439,808 bytes (44 s, incremental)
```

Version 1:

```
cargo test --test flow      → run 3 times: 11 passed each time (2.23–2.24 s)
```

The other parts, after their changes (below):

```
pc/crates/core: cargo test  → 3 + 1 + 1 + 6 + 7 + 1 passed, 0 failed
pc/crates/ui:   cargo test  → 5 + 1 + 1 (+ doc) passed, 0 failed; 0 warnings
pc/crates/ui:   cargo run --example shoot → all 31 pictures byte-identical to the ones made before the change
```

## Changes made in the other parts (approved)

- **core** (`src/library.rs`):
  - a settings table, with `setting` and `set_setting`;
  - `clear_positions()`;
  - `clear_all_marks()`;
  - `favourites_with_time()`, so My list shows movies and series together, newest first.
- **ui**:
  - `library.rs`: a `Store` trait; the in-memory `Library` is the sample's implementation.
  - `sample.rs`: `HomeRow` and `Catalogue::home_rows`, plus `Catalogue::episode_names`.
  - `controller.rs`, real-app hooks:
    - `Hook` (poster, left-off picture, sync screen opened), plus `Facts` and `Hits`;
    - `set_catalogue`, `set_posters`, `set_stills`, `set_episodes`;
    - `sync_progress`, `sync_finished`, `login_failed`, `account_expired`, `set_facts`, `set_now`;
    - `player_time`, `player_paused`, `player_ended`, `set_tracks`, `playing`, `playing_version`;
    - `set_search_hits`.
    - "Skip intro automatically" now works as in the mockup; the ui crate had left it out.
    - There is no guide (removed on 2026-12-15): channel rows show the number and name only.
  - `lib.rs`: `Screens::with_data` and `Screens::try_with`.
  - Sample mode is unchanged: same pictures, same tests.

## Not done, not checked, and known limits

**Not checked (needs you):**
1. **A visible window.** Not checked together:
   - FemtoVG drawing;
   - transform scaling and mouse clicks at your window size and DPI;
   - the video showing through the player overlay;
   - full screen.
2. **The real provider.** Untested on the real account:
   - its account answer (`auth`, `status`, `exp_date`);
   - the six lists through the app;
   - `get_series_info` (episode names, lengths, how seasons are numbered);
   - its poster addresses;
   - HTTPS, if your address uses it.
3. **Real playback.** Untested: live MPEG-TS, the movies' `m3u8`, seeking, track switching and `save_frame` through this app. (The player crate itself proved load, play and `save_frame` on a public test video.)
4. **Windows' credential store.** `tests/credential_store.rs` saves, reads and deletes made-up logins under "IPTViewer-test-only-made-up/…". It is switched off because it writes to your Windows account. Run it with `cargo test --test credential_store -- --ignored` if you want it checked.
6. **The frameless window** (version 2, item 2), in a real window:
   - dragging by the top bar;
   - double-click to maximise;
   - resizing from the edges (6 px);
   - the three buttons;
   - **Windows snap**: dragging to a screen edge, Win+arrow keys, and the snap layouts. The window has no Windows frame, so snap layouts shown when hovering maximise will **not** appear. Dragging to an edge and Win+arrows should work because the drag uses Windows' own move loop. Not tried.
7. **Ultrawide** (item 3) through FemtoVG at your real window size: checked only in the software renderer at 3440×1440.
8. **The seek bar's feel** (item 6) with a real mouse and real seeking.
9. **TVmaze and Wikipedia for real** (only made-up stand-ins were used; the match rate is unknown) and **frame grabs of real streams**. The hidden player was only tried on a test picture mpv draws itself. Real streams may be slow to open: a grab gives up after 40 s.
5. **Speed on the full lists.** Turning about 17,000 titles into the screens' structures runs on the UI thread after each sync and at start-up. Not measured, so a pause is possible.

**Known limits:**
- **Episode numbering:** episodes are numbered by their place in the provider's sorted list. If the provider later inserts an episode in the middle, saved positions after it shift by one.
- **Re-sync while playing:** if a sync finishes while something plays and the lists changed order, the player's title id may point to another title until it is reopened.
- **The no-internet bar** goes on after any network error during a refresh. It goes off only after a later successful sync.
- **Settings export and import** are out of scope. The ui crate still shows its sample messages, for example "Settings saved to IPTViewer-settings.json", but nothing is written. **This is misleading and should be fixed** (hide the two rows or wire them).
- **Wording not in the mockup** (mine, change freely):
  - the sign-in error lines for "unreachable", "unreadable" and "lists could not be downloaded";
  - Settings › Account "Active, with no end date" and Last synced "Never".
- **Poster cache:** each provider's `posters\` and `art\` folders are never trimmed (only removed with the provider).
- **Frame grabs use the network:** each one opens the stream for a few seconds. Most IPTV accounts allow one connection at a time, which is why grabs never run while something plays. A grab already started stops when you press Play. Because only on-screen titles are looked up, scrolling a long list of titles without posters queues many grabs, one after another.
- **Series frames** come from the first episode, which needs one extra `get_series_info` request per series.
- **A frame is 16:9**; poster tiles are 2:3, so the screens fit it as they fit any picture.
- **Status "Login not accepted"** is not in the list you were given. I added it for a provider that answers but refuses the saved login.
- **libmpv:** in development, `libmpv-2.dll` is found through the player crate's `third_party\mpv\` path. The release exe carries the DLL inside itself and unpacks it once at start (`src/mpv_unpack.rs`, 2026-12-20); `pc/build-release.ps1` builds it.

## Files

- `src/main.rs`: window start-up order.
- `src/lib.rs`: the app's parts.
- `src/app.rs`: the coordinator (message inbox, every event and result).
- `src/account.rs`: account check and sync jobs, plus date lines.
- `src/convert.rs`: core → screens, ids, Home rows, episodes.
- `src/store.rs`: the screens' `Store`, kept in the core `Library`.
- `src/posters.rs`: picture threads and the disk cache.
- `src/search.rs`: the search thread.
- `src/playback.rs`: the `Video` interface, the mpv implementation, stream choice and tracks.
- `src/secrets.rs`: Windows credential store (and an in-memory one).
- `src/log.rs`: the masked log.
- `src/paths.rs`: the data folder and each provider's folder.
- `src/providers.rs`: the saved providers (`providers.json`) and moving the first version's data.
- `src/art.rs`: posters from TVmaze, Wikipedia or a frame of the stream (the hidden second player).
- `tests/common/mod.rs`: fake provider, fake TVmaze and Wikipedia, fake player, fake frame taker, headless harness.
- `tests/flow.rs`: 11 tests (sign in, sync, playing, moving old data, …).
- `tests/providers.rs`: 7 tests (several providers, Quality, keyless posters, frames).
- `tests/credential_store.rs`: the switched-off real-store test.

The data folder is `%LOCALAPPDATA%\IPTViewer\`:
- `iptviewer.log`;
- `providers.json`: id, name, server address and last sync of each provider, with no username or password;
- `settings.db`: shared settings;
- `providers\<id>\`, one per provider: `catalogue.db`, `library.db`, `posters\`, `frames\` and `art\` (found posters, plus `misses-v3.txt`).
