# IPTViewer

A personal/family IPTV player (Xtream Codes login; Live TV, Movies, Series) for PC,
Android phone, Google TV and Samsung TVs from 2020 on. Installed directly, no app stores.

**Read `PLAN.md` first.** The PC version (Rust + Slint + libmpv) was built first and is
final. The Samsung TV version is next (`docs/samsung-tv.md`), then Android / Google TV
(`docs/android-google-tv.md`). `docs/features.md` lists what each app has.

## Rules for this project

- **The mockup is the exact reference.** `mockup/index.html` (big screen) and
  `mockup/phone.html` (phone) were approved on 2026-12-13. Every app must look and behave
  exactly like them, at the same quality: same layout, colours, font, wording, focus style.
  Settings was redesigned in both pages and every app on 2026-12-22, at the user's request.
- **Where the PC app differs from the mockup, the PC app is the reference.** The user
  changed Home, removed the guide and added tile buttons and player buttons and panels
  during the PC build and left the mockup as it is. `docs/features.md` marks these "Not in
  the mockup"; the PC's screen pictures are in `pc/crates/ui/compare/app`.
- **Never take, type or handle the IPTV password.** Any command that needs the login is
  given to the user to run. The app's own login screen is where the user types it.
- **Private data stays private.** `sample/` holds the user's real provider lists, and the
  mockup pages and `mockup/src/data.js` contain real titles and the provider's poster
  address. None of it goes to a public repo.
- **Skip intro / outro is manual marks only.** Automatic detection was offered and declined.
- **There is no guide.** The provider sends no guide, so the TV Guide screen, programme
  lines, now/next and Start over were removed on 2026-12-15 at the user's request (the
  mockup still shows them). Channels keep their `epg_channel_id` in the saved catalogue.
- Tests and test windows run hidden, never in front of the user's work.
- **Never run the full test suite per change.** Test only what the change touches, as fast
  as possible: one crate or test (`cargo test -p <crate> <name>`, `--test <file>`),
  `cargo check` for compile-only changes, `rules-test.js` without `full`, or a single
  mockup step file. Text, icon, docs and asset changes need a build or check only. Use
  incremental builds, and run slow checks in the background. Run the wider suite only
  when the user asks, or once before a commit that bundles a large batch across several
  crates, and say so first. Closing messages state which checks ran and what they did
  not cover.

## Folders

- `mockup/` — the approved pages. They are built from `mockup/src/` with
  `python mockup/src/build.py` (scripts are inlined because the app's file preview does not
  run linked .js files). Edit the pieces in `src/`, not the script inside the pages.
- `mockup/tests/` — hidden-browser walkthroughs (`node shoot.js ./steps-tv5.js`, with the
  mockup folder served on port 8765) and `node rules-test.js [full]` for the extraction rules.
- `brand/` — logo, icon, colours, font.
- `docs/provider-findings.md` — what the real provider sends and how its names are written.
- `sample/` — the provider's lists, saved by the user.
