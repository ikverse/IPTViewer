# iptviewer-player — status (2026-12-12)

## Summary

- **Video under Slint works.** libmpv draws the video into Slint's own OpenGL context
  (option (a)). Slint then draws its items on top. A read-back of the finished frame shows
  the video with a Slint label and button over it, upright, in the right colours.
- `cargo build`, `cargo build --all-targets` and `cargo test` pass. There are 7 unit tests and
  1 doc test.
- **Rule 5 was broken.** The proof runs put a window on the user's screen. The
  "hidden" window was not hidden (details under "How it was checked"). The proof has not been
  run since this was found. A truly hidden check is still open.
- **Reconnect on drop** is now configured to work for live channels: `curl-enabled=no`, so
  FFmpeg's HTTP client with `reconnect_streamed` is used. It is configured but not tested,
  because no connection drop has been simulated.
- mpv's built-in scripts are switched off.

## Decision: mpv render API into Slint's GL context (option a)

- Slint 1.19.1 offers `Window::set_rendering_notifier`. In `BeforeRendering` the window's GL
  context is current (`GraphicsAPI::NativeOpenGL { get_proc_address }`), and Slint then draws its
  scene into the same back buffer. This is the documented underlay path (Slint's
  `examples/opengl_underlay` does the same).
- libmpv's render API (`mpv_render_context`, API type `"opengl"`) draws into a given GL
  framebuffer with the caller's context, using a `get_proc_address` the caller supplies.
  This fits Slint's notifier exactly.
- Why not (b), mpv in a native child window under a transparent Slint window? It needs window
  transparency and z-order handling per platform, and it breaks full screen and resizing in
  subtle ways. It is only worth it if (a) fails, and (a) works.

## Versions pinned

| What | Version |
|---|---|
| Rust | rustc 1.97.0, cargo 1.97.0 (x86_64-pc-windows-msvc) |
| `slint` | `=1.19.1` (feature `unstable-winit-030`, used only by the example's window hook) |
| `glow` | `=0.18.0` |
| `libloading` | `=0.9.1` |
| `png` (dev only) | `=0.18.1` |
| libmpv | shinchiro build `20261210`: mpv v0.42.0-269-gafd386480, client API 2.7, FFmpeg N-129782-ga08586ab6, libplacebo v7.414.0, libcurl 8.22.0-DEV |

libmpv download, made with the user's yes. The size and sha256 were checked after download
and match the GitHub release record.

- File: `mpv-dev-x86_64-20261210-git-afd386480c.7z`, 32,156,873 bytes,
  sha256 `9f7cb0c52e4e1297aa5ab2e33fe59273b81646a8d93b9361042d8d4c875d3af5`
- From: https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/mpv-dev-x86_64-20261210-git-afd386480c.7z
  (linked from mpv.io/installation)
- Unpacked with Windows' own `tar.exe` (bsdtar 3.8.9) into `third_party/mpv/`:
  `libmpv-2.dll` (123,267,584 bytes), `libmpv.dll.a`, `include/mpv/{client,render,render_gl,stream_cb}.h`.
  The archive itself is in `third_party/dl/`. `third_party/` and `proof/` are git-ignored
  (`.gitignore` in this folder).
- The constants and struct layouts in `src/ffi.rs` were checked by hand against these headers.

## What the crate offers

```rust
use iptviewer_player::*;
select_backend()?;                                   // winit + FemtoVG + OpenGL, before any Slint component
let ui = MyWindow::new()?;
let player = Player::new(PlayerConfig::default(), |ev: PlayerEvent| { /* event thread */ })?;
// or: let (player, rx) = Player::with_channel(PlayerConfig::default())?;
attach_video(&ui, &player)?;                         // before ui.show()
ui.show()?;
player.load(url, resume_seconds)?;                   // after the window is shown
```

- `Player` methods:
  - `load(url, start_seconds)`, `play`, `pause`, `seek_to(secs)`, `seek_by(delta)`, `stop`
  - `set_volume(0..=100)`, `set_mute`
  - `audio_tracks()`, `subtitle_tracks()`, `select_audio(Option<id>)`, `select_subtitle(Option<id>)` (`None` = off)
  - `position()`, `duration()`, `is_paused()`, `volume()`, `is_muted()`
  - `save_frame(path)`, `library_path()`, `api_version()`
- `PlayerEvent`: `Loaded`, `Position(f64)` (at most about every 250 ms, and right after a
  seek), `Duration(f64)`, `Paused(bool)`, `Buffering(bool)`, `TracksChanged(Vec<Track>)`,
  `Ended(Finished | Stopped | Error(text))`, `FrameSaved(Result<PathBuf, String>)`, `Error(text)`.
- Error text is plain words plus mpv's last error log line, for example
  "The stream could not be opened (ffmpeg: HTTP error 403 Forbidden)".
- `attach_video_with_hook` gives a callback after each rendering step, with the GL context
  (used by the example's proof).
- `PlayerConfig` holds the user agent, hwdec (default `auto-copy`), cache sizes, read-ahead,
  network timeout, start volume and extra mpv options.

## How it was checked

All commands below were run in `pc/crates/player`.

**Build and unit tests (no display needed)**

```
cargo build                → Finished `dev` profile ... (no warnings)
cargo build --all-targets  → Finished `dev` profile ... (no warnings)
cargo test                 → 13 passed; 0 failed   (+ doc test: 1 passed)   [2026-12-13, after the privacy change]
```

Tests:
- `ffi::node_layout_matches_c`: struct sizes 16/24/16 bytes, matching the C headers.
- `ffi::dll_search_order`
- `player::options_for_iptv`
- `player::command_values`: start, seek and track arguments.
- `player::tracks_from_node`: track-list parsing, including bad entries.
- `events::readable_error_texts`
- `events::track_labels`
- `redact::*`: 6 tests using a made-up address
  `http://example.test:8080/live/demo_user/S3cretPass/12345.ts`. They cover the plain address,
  `user:pass@`, URL-encoded forms (upper and lower case), scheme-less path fragments, and
  text without addresses. Each asserts that `S3cretPass`, `demo_user` and `12345` appear
  nowhere in the output.

**Layering proof** (`pc/target/debug/examples/overlay.exe --proof <url>`, in the shared build folder since 2026-12-13; `ao=null`, so no sound)

The example reads back the finished frame in `AfterRendering`, after Slint has drawn over the
video and before the buffer is shown. It writes `proof/composited.png`, then asks the player
for `save_frame("proof/frame.png")` and exits. Three runs on the single-variant playlist
`https://test-streams.mux.dev/x36xhzz/url_0/193039199_mp4_h264_aac_hd_7.m3u8` printed:

```
run 1 exit 0   [1.97s] Loaded   Slint frames rendered: 192
run 2 exit 0   [1.69s] Loaded   Slint frames rendered: 197
run 3 exit 0   [1.03s] Loaded   Slint frames rendered: 201
PROOF: framebuffer 1440x810, Slint target fbo 0
PROOF: video area: mean brightness 188.8 of 255, 381 distinct colours (black/blank would be ~0 and 1)
PROOF: pixel inside Slint label at (45,45) = #FF5A3C (expected near #FF5A3C)
PROOF RESULT: captured
```

The framebuffer is 1440×810 for a 960×540 window at 150% display scale.

- I looked at `proof/composited.png`: the Big Buck Bunny title card fills the window, the
  coral "Slint text over mpv video" label sits on top at the top left, and the Slint
  button is at the bottom right.
- Colour check: pixels of `composited.png` were compared with mpv's own still
  `frame.png`. Background (253,253,253) = (253,253,253); logo blue (0,170,255) = (0,170,255).
  Only a sample on the moving butterfly differed. So the image is not flipped and its
  colours are not altered.
- `save_frame` works: `FrameSaved(Ok(...\proof\frame.png))`, a 1920×1080 16-bit PNG.
  JPEG also worked in an earlier run.
- Events seen in the logs: `Paused(false)`, `TracksChanged` (aac audio + h264 video, ids
  and `selected` flags), `Loaded`, `Duration(634.584)`, `Buffering(false)`, `Position` ticks.

**What went wrong during checking**

1. **A visible window.** The proof asks winit for an invisible window
   (`with_visible(false)`, `with_active(false)`, `with_skip_taskbar(true)`). Slint's `show()`
   makes it visible anyway. A Win32 check during one run (`EnumWindows` + `IsWindowVisible`)
   reported `title='IPTViewer player overlay test' visible=True` each second for 4 s.
   13 proof runs each showed a 960×540 window for roughly 5–60 s. They took no focus
   (as far as winit's `with_active(false)` is honoured) and made no sound. I stopped as soon
   as this was found. The example's comment now says so.
2. **Slow opening on the multi-variant master playlist** (`x36xhzz.m3u8`).
   - Two of five runs timed out after 60 s; the passing runs needed 8–17 s to open.
   - The mpv log shows why: FFmpeg's HLS demuxer downloads two segments of *every* one of
     the 5 variants before playing. A plain `curl` of one 4 MB segment took 15.3 s
     (273,531 B/s), so the CDN was slow that evening.
   - With the single-variant playlist it opened in 1–2 s, 3 of 3 times. The provider's movies
     are single-variant playlists in the saved lists; this was not checked per title.

## Not done / open

1. **A truly hidden visual check.** Two candidates, both untested:
   - The example's `--offscreen` mode: a visible-flagged window at (-30000,-30000), with no
     taskbar button and not activated. It is outside every monitor, but still a window.
   - Hiding the winit window right after `show()` (through `slint::winit_030::WinitWindowAccessor`)
     and checking that Slint still renders. If Windows sends no paint messages to hidden
     windows, this fails.

   Both need a decision before anything is run again (rule 5).
2. **Reconnect for live MPEG-TS: fixed in the options, not tested with a real drop.**
   - The problem: this build reads HTTP through mpv's own libcurl stream by default. That
     stream retries only *seekable* streams (`stream/stream_curl.c` at afd386480c), and endless
     live channels are not seekable. The FFmpeg reconnect options were ignored: the log said
     `Could not set AVOption reconnect='1'`.
   - Now `curl-enabled=no` is set (approved 2026-12-12).
   - Checked headless with `vo=null`, `ao=null`, so no window and no sound: a Python
     `ctypes` script set the crate's full option list (35 options, none rejected), loaded the
     single-variant test playlist, and got `FILE_LOADED after 2.4s`.
   - The mpv log of that run shows the stream opened by `[ffmpeg] Opening https://...`, and
     there are no more `Could not set AVOption reconnect` lines. mpv still logs
     `[curl] Opening` once before handing the URL to FFmpeg.
   - Not yet seen: an actual reconnect after the connection drops.
3. **Built-in scripts: switched off** (approved 2026-12-12).
   - Options set: `ytdl=no`, `load-stats-overlay=no`, `load-console=no`,
     `load-osd-console=no`, `load-select=no`, `load-positioning=no`, `load-commands=no`,
     `load-context-menu=no`, `load-auto-profiles=no`, `media-controls=no`.
   - libmpv accepted all of them (`mpv_set_option_string` returned 0 for each).
   - In the headless run's log, only two built-in clients remain, `dnd` and
     `SystemMediaTransportControls`; each appears just as "Destroying client handle" at exit.
     `dnd` would need `drag-and-drop=no`, which was not on the approved list. It only matters
     for mpv's own window, which `vo=libmpv` never creates.
4. **Not exercised against a real player yet:** `seek_to`, `seek_by`, `stop` → `Ended(Stopped)`,
   `set_volume`, `set_mute`, track selection, `Ended(Finished)`, `Ended(Error)` text, and
   MPEG-TS live streams. Only load, play, tracks, duration, position and `save_frame` were seen working.
5. **Resizing and full screen:** the size is re-read every frame, so it should follow, but
   this was not tested.
6. **Hardware decoding:** `hwdec=auto-copy` is set. Whether it picked d3d11va-copy was not
   checked in the log. Zero-copy hwdec with the OpenGL render API on Windows needs ANGLE,
   which Slint's WGL context is not.
7. **`get_proc_address` lifetime:** mpv gets Slint's loader only for the duration of
   `mpv_render_context_create`, and a null context pointer afterwards would return null.
   The playing frames show mpv resolved everything during create; no late lookups were
   logged, but none were specifically traced either.

## Privacy: stream addresses never leave the crate in text

Xtream stream addresses carry the username and password in their path. Added 2026-12-13
at the supervising session's request.

- **What is masked.** `redact::mask_urls` is applied to every text built from mpv output
  before it leaves the crate: the kept error-log line, `Ended(Error)` text, `Error` text,
  `FrameSaved(Err)` text, option errors and the `eprintln!` lines in `video.rs`.
- **How addresses are masked.** Every `scheme://…` address becomes `scheme://host[:port]/…`;
  user info, path, query and fragment are removed. URL-encoded addresses (`http%3A%2F%2F…`) are
  masked the same way.
- **Pieces printed without a scheme.** On each `load()` the player remembers, in memory only,
  the parts of the address 3 or more characters long: user info, path segments as written and
  decoded, and the stream id without extension. Any occurrence of them in mpv text becomes `…`.
  The route names `live`, `movie` and `series` are exempt, since they are not secret and
  masking them would garble messages.
- **Other text.** The "NUL byte" argument error no longer quotes the argument.
- **The example.** `IPTV_MPV_LOG` was removed; it wrote a full mpv log, including
  "Opening <url>". The example now prints the address masked.
- **For the app part:** never set mpv's `log-file` (or `--log-file`) through
  `PlayerConfig::extra_options`. That file would contain the full address with the password
  and must not be shared. `mask_urls` is public, so use it for any text of your own that may
  hold an address.
- **Checked by unit tests only**, as the supervising session asked; nothing was run that
  opens a window.

## What the app and screens parts need to know

- **Renderer and backend:** call `iptviewer_player::select_backend()` (winit + FemtoVG +
  `require_opengl()`) before creating any Slint component. Don't set `SLINT_BACKEND` to
  something else, and don't use the Skia or software renderers: the underlay needs FemtoVG's
  OpenGL context.
- **One rendering notifier per window:** `attach_video` uses it. If the app needs its own,
  use `attach_video_with_hook` instead of calling `set_rendering_notifier` again.
- **Window background:** the default window background did not hide the video in the
  proof. Screens drawn over the video must leave the video area transparent, or it will be
  covered. Use opaque Rectangles only where they should hide it.
- **Order:** `select_backend` → create window → `Player::new` → `attach_video` → `show()` →
  `load`. A stream loaded before the window's GL setup plays with no picture (mpv's
  `vo=libmpv` has no render context yet). The example loads from the hook's `RenderingSetup`.
- **Threading:**
  - Every `Player` method can be called from any thread. They use `mpv_command_async`, the
    call libmpv documents as safe on the render (UI) thread.
  - The getters (`position`, `duration`, tracks…) read a cache and never block.
  - Events arrive on the player's own thread named `mpv-events`. To touch Slint, use
    `slint::invoke_from_event_loop` or `Weak::upgrade_in_event_loop`, or `Player::with_channel`
    plus a `slint::Timer`, as the example does.
  - Don't make blocking libmpv calls on the UI thread.
- **Saving the left-off picture:** call `save_frame(path)` *before* `stop()`, and wait for
  `FrameSaved` before stopping. The async commands are not guaranteed to finish in order.
- **Teardown:** drop the Slint window and the `Player` in any order. The render context is
  freed in `RenderingTeardown`, and the mpv core is destroyed only when both have let go of it.
- **Finding the DLL at run time,** in order:
  1. `MPV_DLL_PATH` (a file or a folder);
  2. the copy the app unpacked from inside its exe (`set_unpacked_dll`, 2026-12-20);
  3. the folder of the running exe;
  4. this crate's `third_party/mpv/` (development only; it is a compile-time path);
  5. Windows' normal DLL search.
- **Shipping** (2026-12-20: one exe, at the user's request):
  - `crates/app/build.rs` packs `libmpv-2.dll`, compressed (123 MB → 46 MB), inside
    `iptviewer.exe`; the app unpacks it once to `%LOCALAPPDATA%\IPTViewer\mpv\<fingerprint>\`
    (`crates/app/src/mpv_unpack.rs`). No import library is needed because the DLL is
    loaded at run time. `pc/build-release.ps1` makes the release exe and checks the DLL is in.
  - Its imports are Windows system DLLs, `OPENGL32.dll` and **`vulkan-1.dll`**. GPU drivers
    install the latter; on a PC without it, loading fails with a clear "Could not load
    libmpv-2.dll" message listing the paths tried.
  - The build includes GPL components, and the app is now shared publicly:
    `THIRD-PARTY.md` gives the licence and where the source is.
- **Network options** set in `PlayerConfig::default()`:
  - `cache=yes`, `demuxer-max-bytes=150MiB`, `demuxer-max-back-bytes=50MiB`,
    `demuxer-readahead-secs=30`, `network-timeout=15`
  - `curl-enabled=no` and `stream-lavf-o` with
    `reconnect=1,reconnect_streamed=1,reconnect_on_network_error=1,reconnect_delay_max=5`
  - mpv's built-in scripts off (`ytdl=no`, `load-*=no`, `media-controls=no`)
  - `alang`/`slang` = Arabic, then English
  - optional `user-agent`
  - `vo=libmpv`, `config=no`, `osc=no`, `osd-level=0`, no input bindings: the app owns all
    input and on-screen text.

## Files

- `Cargo.toml`, `.gitignore`
- `src/lib.rs`: public API
- `src/ffi.rs`: run-time-loaded libmpv binding
- `src/player.rs`: `Player`, options, event thread, track parsing
- `src/events.rs`: event and track types, readable errors
- `src/video.rs`: Slint underlay, GL state save and restore
- `examples/overlay.rs`: the layering example. The Slint markup is inline in `slint!`
  rather than a separate `.slint` file, so no build script is needed.
- `src/redact.rs`: masks stream addresses and their parts
