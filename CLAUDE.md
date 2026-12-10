# Recolo: notes for Claude

Read `docs/development.md` first: layout, data model, building and the reasons behind it.

- Tauri 2 app (src-tauri) + TypeScript/Vite/7.css board (src) + Rust workspace
  (crates/recolo-core, recolo-cli → `recolo`, recolo-mcp, recolo-server).
- The look is fixed: Windows 7 (7.css) around a cork pinwall, light and dark. Every UI
  change needs both themes and should work at phone width (Android).
- Linux builds use Chromium (Tauri's CEF runtime, pinned in scripts/chromium.py). Build with
  `scripts/build-linux.sh` or `npm run chromium`; never commit the "applied" Cargo files.
- After changing src-tauri dependencies, refresh `src-tauri/chromium/Cargo.lock`
  (command in docs/development.md).
- All board changes go through `Store::update` in recolo-core (lock + atomic write), usually via
  `recolo_core::ops`. The app, `recolo`, the MCP server and the sync server share one data folder
  (`$RECOLO_DIR` overrides it; use a temporary one when testing, never real boards).
- AI access rules (board sharing, per-pin read-only / hidden) must hold in everything an AI can reach.
- Checks before pushing: `cargo test --workspace`, `cargo test --manifest-path src-tauri/Cargo.toml`,
  `npm run build`. CI builds: push a `build-check/<name>` branch or run "Release builds".
- Versions must match in package.json, src-tauri/tauri.conf.json, src-tauri/Cargo.toml and
  the workspace Cargo.toml. Bug fixes → x.y.Z+1, features → x.Y+1.0; note changes in CHANGELOG.md
  and tag vX.Y.Z to release (see docs/development.md, "Versions and releases").
