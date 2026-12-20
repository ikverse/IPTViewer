# iptviewer-ui — status

The big-screen screens of IPTViewer, rebuilt in Slint from the approved mockup
(`mockup/index.html`, `styles.css`, `src/big-screen-extra.css`, `src/big-screen.js`,
`src/shared.js`). Its own Cargo project. It does not depend on the core or player crates
and runs on made-up sample data (`src/sample.rs`). Nothing in it comes from `sample/` or
`mockup/src/data.js`.

## Versions and renderer

- **Slint 1.19.1**, pinned (`=1.19.1`), with these features:
  - `std`, `compat-1-2`
  - `backend-winit`
  - `renderer-femtovg`, the real app's renderer
  - `renderer-software`, for the headless pictures and tests
- `slint-build =1.19.1`, `png 0.17` (writes the pictures). Rust 1.97, edition 2024.
- **Renderers:**
  - **The real app uses winit + FemtoVG + OpenGL.** The player draws mpv's video into FemtoVG's GL context before Slint draws (`iptviewer_player::select_backend()`). `examples/gallery.rs` selects the same thing with Slint's `BackendSelector`, without depending on the player crate.
  - **The headless pictures and tests use the software renderer** (`MinimalSoftwareWindow`).
  - **Both renderers share the text path.** In Slint 1.19 they lay out and shape text with the same parley engine and the same font registry (checked in the 1.19.1 sources). FemtoVG then draws the glyphs with femtovg 0.28's `fill_glyph_run`, which takes the variable-font axis coordinates. So Manrope's weights and Arabic shaping go through the same layout in both. How FemtoVG actually draws them could not be checked (see "What is not done").
- **Fonts:** Manrope and Noto Sans Arabic, bundled in `fonts/`.
  - They are variable fonts, one file each, and `ui/theme.slint` imports them, so they are compiled into the program.
  - They come from `github.com/google/fonts` (`ofl/manrope`, `ofl/notosansarabic`) under the SIL Open Font License 1.1. The licence texts are `fonts/OFL-*.txt`.
- **Scaling:** the 1920x1080 stage is scaled to the window, keeping its proportions (`fit()` in the mockup). There are two methods, because the renderers differ.
  - **FemtoVG, the real app:** call `Screens::use_transform_scaling()` before `show()`.
    - The stage gets `transform-scale = min(width/1920, height/1080)` about its centre, and the window keeps the system DPI.
    - Overriding the scale factor is not safe under winit: the winit backend converts window sizes, minimum sizes and mouse positions with the system's factor.
    - Slint maps mouse input through the transform.
    - `absolute-position` then comes back in scaled window pixels, so Rust converts every reported rectangle back to stage pixels: `(p − stage origin) / scale`, with the origin and scale kept in `Nav`. Wheel deltas are divided by the scale.
  - **Software renderer, headless:** the window's scale factor is set to the same value. The software renderer ignores `transform-scale`.
- **Video under the window:** call `Screens::set_video_underlay(true)` once, when libmpv draws under the window. While the player is showing:
  - the window background and the stage's ground colour are transparent;
  - the screens, top bar, menu and offline bar behind the player are hidden but kept, so focus and scroll come back on close;
  - the player draws only its shading gradients, its controls and its panels. It draws no black base, colour field or stand-in title;
  - the error state keeps a translucent dark layer (the mockup's `brightness(0.45)`).

## Commands

```
cargo build                                  # library
cargo build --examples                       # gallery (window) and shoot (pictures)
cargo test                                   # focus-engine unit tests + the key walkthrough
cargo run --example shoot                    # every screen -> compare/app, compare/side
cargo run --example shoot -- --shapes        # main screens at 4 window shapes -> compare/shapes
cargo run --example shoot -- --rows          # sideways rows at start/middle/end -> compare/rows
cargo run --example gallery [screen] [--video-underlay]   # FemtoVG window, by hand (not run here)
```

To make the mockup pictures (`compare/mockup/`), serve the mockup folder on port 8765 and
run `node tools/mockup-shots.js`. It drives a hidden Edge (headless, its own profile in
`pc/target/edgeprofile`, the shared build folder) through the same steps.

`compare/` is gitignored. It holds the mockup's real titles and posters.

## How it was checked

All checking was headless. No window was opened on the screen.

1. **Mockup pictures.** `tools/mockup-shots.js` saved 31 states of the mockup at 1920x1080. They were reached as in `mockup/tests/steps-tv6.js` and `steps-tv7.js`.
   - There were no page errors.
   - The focus at each step matched the expected focus.
2. **App pictures.** `examples/shoot.rs` draws the same 31 states under the same names, through the same steps (keys and actions).
   - `compare/side/NN-*.png` puts each pair side by side: mockup on the left, app on the right, each at half size.
   - I compared every pair and fixed what differed. Positions were measured on the full-size pictures (pixel columns), not guessed.
3. **Focus engine.** `tests/focus.rs` sends key presses through the window, as a keyboard would. It walks:
   - Home: the hero row, the end of a row, the top bar, scrolling and the solid top bar, the My list toggle and the My list row.
   - Live TV:
     - the preview follows the focus;
     - the star is reached with Right, and toggling it fires the callback and shows the toast;
     - Left goes back to the categories;
     - the filter panel opens on the chosen value, and Back returns to its filter.
   - Movies:
     - the filter value row opens on All;
     - choosing a value returns to its filter, whose label changes;
     - Down reaches the grid;
     - Clear filters.
   - Detail: opening a poster, and Back returning to it.
   - Search: typing, Backspace, the on-screen keys, and Backspace with nothing typed going back.
   - Profile menu: opens on My list, Down, Back closes it onto the profile button, and it opens Settings.
   - Settings: changing a value, and the "press again" confirmation.
   - Player:
     - Enter on Pause, and panels closing back onto their button;
     - the controls hide after 5 s, and Right then seeks +10 s;
     - Back returns to the poster that started playback;
     - the stream error: Try again, Try another version, the arrows between them.
   - Sign in:
     - an error and the focus on the first empty field when nothing is typed;
     - typing goes into the field, and Left/Right move the caret while inside the text;
     - Up, Down and Enter move between fields;
     - Right at the end of the password goes to Show, and Left comes back;
     - Back does nothing;
     - the callback receives the address, username and password, and the password property is emptied straight after.
   - First sync: Back does nothing, and it ends on Home.

   `src/focus.rs` also has unit tests for the direction rules and for screens that have closed.
4. `cargo build`, `cargo build --all-targets` and `cargo test` pass with no warnings.

## What matches

Every approved screen and state is built:

- **Main screens:** Home, Live TV, Movies, Series, Detail (movie and series), Search with the on-screen keyboard (English and Arabic), and My list.
- **Settings:** the groups Provider, Playback, Library and About, plus the shortcut list. The mockup-only "preview a state" group is left out, as instructed.
- **Account screens:** Sign in, First sync and Account expired.
- **Overlays:** the profile menu, the Live TV filter panel, the no-internet bar and the toast.
- **Player overlay:**
  - Back, title block and Live badge;
  - time bar, controls and Skip button;
  - the Audio and subtitles, Channels and Shortcuts panels;
  - the stream error state;
  - controls hiding after 5 s, and the dimming while a panel is open.

What matches the mockup in each state:

- **Layout and colour:** at the half-size comparison the layout is the same in every state: positions, sizes, spacing, radii, colours, gradients, bars and the focus style. The focus style is:
  - white fill;
  - the coral 4px ring on main buttons;
  - poster tiles scaled 1.05 with a ring, channel cards scaled 1.04.
- **Wording:** the same as the mockup's, apart from the mockup-only sentences.
- **Focus behaviour:** a port of `move()`, including:
  - same-area preference for Up/Down;
  - the end of a row is the end;
  - the 6px overlap allowance;
  - the scoring weights;
  - `setFocus()` scrolling with each area's `data-m` margin, and sideways rows kept 60px from their edges;
  - the hero scrolling Home back to the top;
  - `focusAct()`/`focusDefault()` after every redraw, and the history used by Back.
- **Player keys:** the PC shortcuts, as in the mockup: Space/K, arrows when the controls are hidden, M, F, S/A, C, G, N, I, O, 0–9 and ?.
- **Watch state:** resume starts 5 s back, 95% counts as finished, and the skip marks are manual.

## Remaining visual differences (honest, per screen)

**Everywhere**

- **Font.** Manrope is in place. Since the switch, the 31 pictures line up with the mockup's text widths and weights at the half-size comparison. Three font-related differences remain; their fixes are proposed and waiting for approval:
  - **Arabic text is drawn at the regular weight.** Noto Sans Arabic is picked up as the fallback, but the asked weight is not applied, so Arabic titles look lighter than in the mockup. The clearest case is the series title on Detail.
  - **The sign-in sentence does not wrap,** so its end is cut off ("…provider gave yo"). The mockup wraps it onto a second line.
  - **The player's "Arrows work as shortcuts…" note** wraps but is given one line's height, so its two lines overlap the Close button's space.
- **No tabular numerals.** Slint has no `font-variant-numeric`, so times and counts do not line up digit for digit.
- **Line heights are approximated.** Slint has no CSS line-height. Text boxes are set to the CSS line height and the text is centred in them. In places that differs by about 1–2px from the browser's baseline.
- **Pictures.** The posters and stills are generated flat sample pictures (title on colour). They are not the provider's artwork, so the comparison pictures differ in content by design.

**Per screen**

- **Home.**
  - The hero picture is a generated poster.
  - The mockup's 01 shot shows Play without the focus ring because that page had no focus yet. The app follows the CSS (`.cta:focus`).
- **Live TV.** It matches.
- **Guide.** Removed on 2026-12-15: the provider sends no guide (the mockup still has it).
- **Movies / Series.** The header line box is 65px. That was measured from the mockup, where the small count text sits on the title's baseline.
- **Detail.** The mockup's caption under "More …" posters shows the genre in coral on some titles. The app shows the plain caption.
- **Search.**
  - The search is a simple stand-in (`src/search.rs`): word matching, a short list of filter words, and grouping into Channels / On now and next / Movies / Series.
  - It does not have the mockup's full ranking, typo tolerance or word lists. Those belong to the core crate.
- **Player.**
  - There is no video: a colour field and the faint title stand in for it.
  - The mockup shows no kicker for its first movie because that title has no year. The sample movie has one.
- **Sign in.**
  - The password bullets are the font's bullet, which is larger than Edge's.
  - The eye icon in the mockup picture is Edge's own password button. It is not part of the design, so it is not drawn.
- **First sync.** The counts move on a timer in the sample. The app will drive them with real progress.
- **Tiles while focused.** The focus "scale" is done by enlarging the tile's sizes. The rectangle the focus engine sees is the tile's own box, without the 1.05 growth. That is a small difference in how neighbours are scored compared with the browser, and in practice no move turned out different.

## Version 2 (2026-12-13, after the first real run; not in the mockup)

The new screens are built from the mockup's own pieces (fields, buttons, rows, panels). `mockup/` was not changed.

1. **Providers:**
   - Sign in has a required **Name** field first ("Give this provider a name, for example Home."). Back appears when providers exist, and Esc goes back to the list.
   - New **Choose a provider** screen (`auth.slint` › `ProvidersScreen`). Each row shows the name, a status dot and line, and the last sync. **Remove** asks again ("Press again to remove"). **Add provider** is below the rows.
   - The profile menu has **Switch provider**. Sign out goes to the list in the real app (Sign in in the sample).
   - Choosing a provider clears Back's history.
   - Controller: `set_providers`, `open_sign_in`, `Hook::ProvidersScreen`.
   - Events: `provider-chosen`, `provider-add`, `provider-removed`.
2. **Frameless window** (`components/window.slint`), used when `Vm.frameless` is true (the real app sets it):
   - `WinButtons`: minimise, maximise/restore, close, mouse only. They sit after the profile circle, top right on bare screens, and in the player they fade with its controls.
   - `DragArea`: the top bar drags the window; a double-click maximises.
   - `ResizeEdges`: 6 px edges, hidden when maximised.
   - The app does the moving: Events `window-action`, `window-drag`, `window-resize`.
3. **Ultrawide:** the stage is `max(1920, 1080 × width/height)` wide and the screens use `Nav.stage-w` (version 3 replaces this with the any-shape rule below).
   - Poster rows and grids show more columns: `poster_cols()` gives 10 at 3440×1440; `wide_cols()` gives 6.
   - At 16:9 nothing changes: the 31 pictures stayed byte-identical after this step.
   - The Live TV preview panel keeps its 1920 layout, so there is empty space at its right at 21:9.
   - Pictures: `--wide` was replaced by `--shapes` in version 3.
   - Test: `tests/wide.rs`.
4. **A click outside closes** the player's side panel, the profile menu, the Live TV filter panel, the Movies/Series value row and the sign-in edit menu (`Outside` in `base.slint`, `Api.pressed-outside`).
   - The player's side list scrolls by keys and by mouse wheel, and its last row is shown whole (checked with 20 versions).
5. **Player buttons:**
   - **Quality** is its own button and panel, shown only with more than one version (channel versions, or a movie's copies).
   - "Audio and subtitles" now holds only those two. Audio shows "Default" when the stream reports no tracks.
   - The Guide and Shortcuts buttons, the G and ? keys, and Settings' G line are gone.
6. **Seek bar** (movies and episodes):
   - click to jump; drag to scrub (the seek happens on release);
   - hover shows the time;
   - it takes focus with Up from the buttons, then Left/Right move 10 s;
   - 28 px hit area.
7. ~~Settings › Posters › TMDB key~~ (removed in version 3).
- Esc while typing in any text field now acts as Back (it leaves Sign in for the list).

**Checks (2026-12-13):**
- `cargo test` passes: lib 5, focus 1 (51 s), underlay 1, wide 1, doc 1.
- `cargo build --all-targets` has 0 warnings.

**Pictures:**
- Changed on purpose:
  - 18, 21, 22: player buttons;
  - 19: the tracks panel without Quality;
  - 20: now `20-player-quality`;
  - 24: Switch provider in the menu;
  - 26: Settings without the G line, with the TMDB row;
  - 28, 29: the Name field.
- All others are byte-identical to before.
- New pictures:
  - 32: providers;
  - 33: TMDB key;
  - 34: window buttons;
  - 35: the player's focused time bar.

## Version 3 (2026-12-13; not in the mockup)

1. **Any window shape.** The stage fills the window: scale k = min(window height / 1080,
   window width / 1440), stage = window size / k (`AppWindow.stage-w` and `stage-h`,
   `Nav.stage-h`). So the stage is never narrower than 1440 or lower than 1080 design pixels;
   16:9 is exactly 1920×1080 and 3440×1440 is 2580×1080 as before.
   - Every fixed `1080px` is now `Nav.stage-h`: the Home page, Live TV lists, the Movies/Series
     grid, the Guide grid (removed on 2026-12-15), Search results, Detail episodes, Settings and the side panels run to the
     bottom.
   - Rows and grids add or drop columns: 5 posters and 3 wide tiles at the narrowest (1440).
   - Detail: the right column keeps 80 from the right edge and narrows to 620 below a
     1920 stage; the information column gives way (at least 600 wide).
   - Settings: the shortcut list is 560 wide below a 1920 stage; the settings list gives way.
   - **Top bar, measured:** with the window buttons the bar's parts need 1553 design px, so
     **below a 1560-wide stage the clock is left out** (the buttons stay). In window terms:
     windows narrower than about 13:9 (1.444), e.g. 4:3, 5:4 or 1720×1440. At 1560 there is a
     43 px gap between Guide and the clock (more now that Guide is gone).
   - **Live TV preview, measured:** it fills what is right of the channel list, at most 640
     wide, and is **left out below a 1680-wide stage** (less than 400 left): windows narrower
     than about 14:9 (1.556), e.g. 3:2 or 4:3; 16:10 keeps it (448 wide).
   - Controls that report where they are report again once the app is wired (`Nav.epoch`):
     a control made before the callbacks existed was missing from the focus engine (it showed
     as the wrong first focus on My list).
   - At 16:9 every picture stayed byte-identical after this step (all 35 compared).
2. **Interface fixes:**
   - Notes that can be long now wrap and grow (one line keeps exactly its old height): Live TV
     empty lists ("No favourite channels yet. Open All and press the star beside a
     channel." was clipped to one line), My list empty and filters with no results, search
     with no results, the sign-in error line ("Could not reach the provider. Check the address
     and your internet connection." ran past the box), the player's error line, the expired
     screen, and the sign-in subtitle (the mockup shows it on two lines; the app clipped it).
   - Home leaves out a row with nothing in it ("On now on your channels" with no favourites,
     "Continue watching" with nothing started).
   - Live TV category names stay on one line and end in "…".
   - The shortcut names end in "…" if they do not fit (the preview's "Next" line went with
     the guide on 2026-12-15).
3. **Player top bar** (mouse and keys): while the controls show, a 72 px bar across the top:
   Back on the left (a 48 px Back, `PBtn.slim`), minimise, maximise/restore and close on the
   right (48 px), 12 px above and below. 56 was too low for the 60 px Back button, so it is
   72. It drags the frameless window and a double click maximises (`DragArea`). It shows
   and hides with the bottom controls. The kicker and title stay where they were, below it.
   The shading is the bottom's, mirrored: rgba(0,0,0,0.88) at the top edge to clear at 45%,
   clear to 55%, 0.88 at the bottom; it now fades with the controls.
4. **Keys follow what was clicked last** (`Player.video_mode`):
   - A click on the video plays or pauses it, hides the controls and gives the keys to the
     video: Left/Right seek 10 s (live: previous/next channel), Up/Down change the volume,
     Space/K play/pause, the other shortcuts work. On a live channel the click shows "Live
     channels cannot be paused", as Space does.
   - A second click within 500 ms (Windows' double-click time) is ignored: a double click
     plays or pauses once. The video has no double-click action.
   - A click on the top bar, on the bottom panel's free space or on a control, or Enter,
     gives the keys back to the controls (Enter also shows them and focuses Pause).
   - Moving the mouse shows the controls and leaves the keys where they were. The 5 s
     auto-hide stays.
   - Events: `Api.video-clicked`, `Api.controls-pressed`.
5. **TMDB removed:** the Settings row, the key box, `Api.tmdb-key`, `tmdb-key-saved`,
   `tmdb-key-removed`, `Vm.tmdb-open/-set` and their tests. Settings › About has the line
   "Series posters from TVmaze.com (CC BY-SA)".

6. **Sideways rows, one design** (`HZone` in `components/base.slint`), used by the Movies/Series
   filter names and value rows and by every Home row (the hero excepted):
   - No scroll bar. An edge with more beyond it fades into the ground: 80 design px, measured
     against the tiles as 0.40 of a poster (199) and 0.24 of a wide tile (332.8). No fade on
     a side with nothing more.
   - With the mouse over the row, a round chevron button sits in each fade that has more:
     56 px on Home, 48 px on the 56-high filter rows. A click scrolls one visible page (the
     row's width less its two fades) with a 300 ms ease-out.
   - A sideways wheel and Shift+wheel scroll the row. A plain wheel scrolls the filter rows
     sideways; on Home it still scrolls the page.
   - Press and drag scrolls the row. Once the press has moved more than 8 px, letting go
     opens nothing.
   - Keys as before: the focused item is kept 60 px from the row's edges.
   - **Alignment:** every row starts at the content's left edge and ends at the right edge of
     the last whole column below it (`Nav.poster-span` / `wide-span`) at every window shape.
     The Movies/Series rows used to run to 80 px from the stage edge, past the grid.
   - **Gap:** from the open value row's bottom to the posters is now **40 px** (the mockup
     and version 2: 20). With the value row closed nothing moves.
   - **Home rows:**
     - each catalogue row (Recently added movies, Ramadan 2026, …) holds its first **60**
       titles (`HOME_ROW_MAX`);
     - Continue watching, My list and On now on your channels hold all of theirs;
     - nothing loads more as you scroll;
     - posters are asked for only once a tile has come into view (the first screenful and
       one more at the start).
   - **Not changed:** Detail's "More like this" (always 4 posters, never wider than its
     column).

**Checks (2026-12-13):**
- `cargo test` passes: lib 5, focus 1 (about 85 s), rows 1 (about 70 s), shapes 1 (about 70 s), underlay 1, wide 1, doc 1; `cargo build --all-targets` 0 warnings.
- `tests/rows.rs` (made-up titles: 40 extra movies, one a year from 1980):
  - plain wheel, Shift+wheel and the sideways wheel on both kinds of row;
  - each chevron button;
  - a drag that scrolls 300 px and opens nothing (then a plain click still opens the tile);
  - keys keeping the focus in view;
  - both right edges and the 40 px gap;
  - Home asking for posters only as tiles come into view.
- `tests/shapes.rs` and `tests/wide.rs` now check the Home rows' right edges at every shape.
- Pictures: `cargo run --example shoot -- --rows` writes `compare/rows/<size>-1-movies-year-start`,
  `-2-…-middle`, `-3-…-end`, `-4-home-row-start` and `-5-home-row-middle`, at 1920×1080 and
  3440×1440. 16:9 pictures that changed for item 6: 01, 02, 24, 34, 37 (the right fade on
  "On now", which has a sixth channel) and 09 (the grid 20 px lower). All others identical. New: `tests/shapes.rs` (all of the above
  at 1720×1440, 1280×1024, 1440×900 and 3440×1440) and `player_key_modes` in the focus walk
  (both modes by mouse and keys; one click pauses, the next plays; a double click once).
- **Pictures:** `cargo run --example shoot -- --shapes` writes `compare/shapes/<size>-*.png`:
  1-home, 2-live, 3-movies, 4-detail, 5-detail-series, 6-settings, 6c-search,
  7-providers, 8-player, 9-player-panel, at 1720×1440, 1280×1024, 1440×900 and 3440×1440
  (40 pictures since the Guide went; this replaces `--wide`).
- 16:9 pictures changed on purpose: 18–23 and 35 (the player's top bar and shading), 28–29
  (the sign-in subtitle on two lines). 33 (TMDB key) is gone. New: 36 Live TV with no
  favourites, 37 Home with no favourites, 38 My list empty, 39 search with no results,
  40 a long sign-in error. All others byte-identical.
- **Not checked:** FemtoVG in a real window at these shapes; the real double-click timing
  with a real mouse; dragging by the player's bar.

## Batch 4 (2026-12-13; not in the mockup)

1. **"Other" in every filter.** Each facet's values end with "Other" and its count when titles
   in the set filtered by the other facets have nothing for that facet (e.g. no year). It
   combines with the other filters like any value ("Year: Other"). A facet is offered when it
   has two or more choices, Other counting as one; so the sample's Movies now offer "Actor".
   Movies, Series and the Live TV panel (picture 05 shows "Other 4"). Search filters come from
   the words typed (`search.rs`), so they have no Other. The rule lives here only: the core's
   `facet_values` and the parity test are unchanged. The stored value is `sample::OTHER`
   (a control character first, so no real value can equal it); `sample::shown` labels it.
2. **The whole list, no cap.** Movies/Series show every title; "· showing the first 160" is
   gone and the small text reads "n of total". Only the rows near the view are built (the view
   plus one screen above and below); spacers above and below keep the scroll length. The
   window moves when the view nears a built edge (`lib_scrolled`).
   **Measured** (`tests/catalogue.rs`, release, headless, 17,116 made-up movies, 2,140 rows):
   opening Movies 30 ms; Down to the last row 62.0 s = **28.96 ms a key**; the wheel to the
   end 832 turns of 1000 px = 23.6 s, **28.36 ms a turn**. On the small sample grid: 31.79 ms
   a key, 27.29 ms a turn. So the long list costs nothing measurable per key; that time is the
   hidden test window drawing six software frames per event, not the real window. Fewer than
   200 tiles exist at any time.
3. **Arabic at the asked weight.** Every text that can hold a title names Noto Sans Arabic when
   it contains Arabic letters (`Nav.is-arabic`: U+0600–06FF, 0750–077F, 08A0–08FF, FB50–FDFF,
   FE70–FEFF): tiles, rows, Home hero, Detail, Live TV, player, lists, provider names.
   Before, those fell back with no weight (regular, first letter clipped); now bold Arabic
   titles are bold as in the mockup (pictures 13, 24, 42–43).
4. **Export / Import settings** are real (the dialogs and the file are in the app crate).
   Export only raises an event; the app writes and toasts "Settings saved to <file>". Import's
   first press raises an event; the app calls `import_ready(summary)`, the Import row then reads
   "Press again to import" with one line per provider under it; the second press raises
   `import-confirmed`; anything else (another action, leaving Settings) drops it.
   `library_changed()` redraws after an import.

New pictures (16:9): 41 the import waiting for its second press, 42 Language Arabic with the
Year values open (Other 6), 43 "Year: Other", 44 the end of a 78-title grid.

## Copy and paste (added 2026-12-13, not in the mockup)

- **Sign-in fields, keys:** Ctrl+V and Shift+Insert paste, Ctrl+C copies, Ctrl+X cuts, Ctrl+A
  selects all. The field handles them itself (`Field` in `ui/screens/auth.slint`), matching the
  control codes, the Latin letters and the Arabic letters on the same keys, so they do not
  depend on the keyboard layout. Copy and cut do nothing in the password field.
- **Sign-in fields, right click:** a small menu at the mouse (Paste, Copy, Cut, Select all) in
  the look of the profile menu; Up, Down, Enter and Esc work in it, a press elsewhere closes
  it. Copy and Cut are greyed out for the password and for an empty field.
- **Search:** Ctrl+V and Shift+Insert add the first line of the clipboard to the query. The
  clipboard is read through Slint's platform (`WindowInner` from `private_unstable_api`; Slint
  is pinned to 1.19.1 and has no public call for this).
- **Checked:** `tests/focus.rs` (`paste_and_menu`, and one step in `search`) on the hidden
  window's stand-in clipboard (`Stage::clipboard`); the real clipboard is never touched.
  **Not checked:** the real Windows clipboard and the menu's look in a real window.

## What is not done

- **No video and no app part.** The `Events` callbacks fire, but nothing is behind them. Catalogue loading, the real search, real sync progress and real settings storage belong to the other crates. The sample controller (`src/controller.rs`) only stands in for them.
- **Nothing was run on FemtoVG or in a real window,** because that would put a window on your screen (project rule 5). The FemtoVG path builds (`cargo build --all-targets`), but these are unchecked:
  - how FemtoVG draws Manrope's weights and the Arabic text;
  - transform scaling and mouse clicks lining up in a real window, at different sizes and on a high-DPI screen;
  - the window really being transparent where the player leaves room for video. With FemtoVG's transparent window background, nothing should cover the underlay, which matches the player crate's proof.

  The check would be one command run from `pc/crates/ui`, on your go-ahead: `cargo run --example gallery -- player --video-underlay`. It opens one 1280x720 window. The player area should show a colour that keeps changing, standing in for mpv's picture, behind the controls.
- **What was checked headless:**
  - the window-to-stage conversion (unit test);
  - with the underlay on, the middle of the player area draws nothing at all (alpha 0), while the shading and the controls are still drawn;
  - the error layer is translucent;
  - the screen comes back, opaque, when the player closes (`tests/underlay.rs`).
- **The phone layout** (`mockup/phone.html`) is not part of this crate.
- **Toast and fade timings** follow the mockup's numbers but have not been watched live.

## Interface

The view models are plain Slint structs (`ui/models.slint`), and the screen state is the global `Vm` (`ui/state.slint`).

Rust:

```rust
let screens = iptviewer_ui::Screens::new()?;   // window + sample controller
screens.use_transform_scaling()                  // FemtoVG: scale the stage by transform (before show)
screens.set_video_underlay(true)                 // libmpv draws under the window
screens.window()                                 // AppWindow (Slint component)
screens.key(text) / screens.act("go:live")       // drive it
screens.with(|c: &mut Controller| ...)           // go(), render_screen(), stream_error(), set_offline(), ...
```

**Globals**

- **`Vm`** (in): everything the screens show:
  - `screen`, `nav-on`, `top-solid`, `clock`, `offline`, `toast`, `menu-open`/`menu-items`;
  - `hero`/`rows`;
  - `live-cats`/`live-rows`/`preview`, plus `fpanel-*`;
  - `lib-title`/`lib-small`/`lib-filters`/`lib-values`/`lib-rows`/`lib-empty`;
  - `detail`, `detail-seasons`/`detail-episodes`/`detail-more`;
  - `query`/`keys`/`keys-wide`/`results`;
  - `player` (PlayerVM), `player-buttons`, `error-buttons`, `panel-*`;
  - `settings-rows`/`settings-keys`;
  - `login-error`, `login-pass-shown`, `sync-rows`, `expired-meta`;
  - `video-underlay` (set with `Screens::set_video_underlay`).
- **Structs:**
  - `PosterVM`, `PosterRowVM`, `WideVM`, `ChanCardVM`, `RowVM`, `HeroVM`;
  - `TabVM`, `CatVM`, `ChanRowVM`, `PreviewVM`;
  - `EpisodeVM`, `DetailVM`;
  - `KeyVM`, `KeyRowVM`, `ResVM`;
  - `PBtnVM`, `KeyHelpVM`, `PlayerVM`;
  - `SRowVM`, `SyncRowVM`.
- **`Nav`:** the focus engine's link.
  - `focused`.
  - Controls report their rectangle when they are created and whenever they move, through `report`/`report-zone`.
  - `activate`, `hover` and `wheel` carry the mouse.
  - `scroll-of(zid, rev)` gives each scrolling area's offset.
  - Ids are `"scope/act#n"`, where `act` is the mockup's `data-act`.
- **`Api`:**
  - `login-address`, `login-username`, `login-password` (in-out, bound to the sign-in fields);
  - `key(text, ctrl, alt, shift, meta) -> bool`;
  - `field-key(fid, key, cursor, anchor) -> bool` (the sign-in field rules);
  - `pointer-moved()`.
- **`Events`:** what the viewer asked for, for the app part:
  - `open-title(id)`, `play(id, start-s)`;
  - `filter-chosen(list, facet, value)`, `filters-cleared(list)`;
  - `search-text-changed(q)`;
  - `favourite-toggled(channel, on)`, `list-toggled(title, on)`;
  - `sign-in-submitted(address, username, password)` (the screens empty the password straight after), `sign-out()`;
  - `refresh-catalogue()` (the top bar's refresh button and Settings › Refresh catalogue now; the app does the refresh on `Hook::Refresh` and answers with `refresh_started` and `refresh_ended`. It is no longer in the profile menu);
  - `setting-changed(key, value)`, `clear-history()`, `clear-marks()`, `export-settings()`, `import-settings()`;
  - `retry-stream(id)`, `try-other-version(channel, version)`;
  - `player-action(name, arg)`: toggle, seek-to, prev/next, channel, audio, subs, quality, restart, next-episode, mark-intro/outro/clear, skip, mute, volume, full-screen, close.

## Files

- `ui/`: Slint.
  - `app.slint`: the stage, the screens, the menu, fpanel, offbar, player and toast.
  - `theme.slint`: colours, `Nav`.
  - `state.slint`: `Vm`, `Api`, `Events`.
  - `models.slint`.
  - `components/`: base, controls, topbar, tiles, lists.
  - `screens/`: home, live, library, detail, search, settings, auth, player.
- `src/controller.rs`: the mockup's state machine.
- `src/focus.rs`: `move()` and the scrolling.
- `src/library.rs`: watch positions, My list, marks and settings, kept in memory.
- `src/search.rs`, `src/sample.rs`.
- `src/headless.rs`: in-memory window, its own clock, key simulation, PNG output.
- `examples/shoot.rs`, `examples/gallery.rs`, `tests/focus.rs`, `tests/underlay.rs`.
- `fonts/`: Manrope and Noto Sans Arabic (variable), with their OFL licence texts.
- `tools/mockup-shots.js`. It types the mockup's own first search suggestion so that it can shoot the result list.
