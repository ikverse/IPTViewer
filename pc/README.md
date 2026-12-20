# IPTViewer for PC

Rust + Slint + libmpv. See `../docs/pc-architecture.md` for the parts and the rules.

- `../core` — data, tags, search, library (shared with the Samsung and Android apps)
- `crates/player` — libmpv inside a Slint window
- `crates/ui` — the mockup's screens in Slint
