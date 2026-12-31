# Developing Recolo

How the code is put together, how to build and test it, and why some things are the way they are.

## Why it's built this way

- **Look: Windows 7 ([7.css](https://khang-nd.github.io/7.css/)) around a cork pinwall, light and
  dark.** New UI uses 7.css parts (`.window`, `.title-bar`, buttons, `ul[role=menu]`) and has to
  work in both themes and at phone width.
- **Rust + Tauri 2**, so one app runs on Linux, Windows and Android.
- **Linux runs on Chromium (Tauri's unreleased CEF runtime), not WebKitGTK.** WebKitGTK turns off
  hardware acceleration on many systems (e.g. NVIDIA on X11), so big boards crawl there.
- **No WebGL or canvas board.** The board is plain DOM plus one SVG layer for strings, moved with a
  CSS transform. Only the cork behind it is a canvas (`cork.ts`).
- **No frontend framework** (TypeScript + Vite + 7.css).
- **Plain files as storage**, shared by the app, the `recolo` command, the MCP server and the sync
  server, with a file lock per board. Easy to back up, sync or keep in git.
- **AI pins land in a "From Claude" tray** (`inbox: true`) unless the AI gives a position or a
  folder, so it never rearranges your board.

## Layout

```
crates/recolo-core    model.rs (Board, Pin, Edge, merge, AI rules), store.rs (data folder, locks,
                        assets, search, sync_in), ops.rs (the board operations, run by name with dispatch)
crates/recolo-cli          the `recolo` command
crates/recolo-mcp     MCP tools (tools.rs, applies the AI sharing rules) + the `recolo-mcp` stdio server
crates/recolo-server  `recolo-server`: sync API, device tokens, serves the web page
crates/recolo-sync    syncing a data folder with the server (used by the app)
src-tauri/              the app: lib.rs (commands, pinasset:// and pinfile:// schemes), watch.rs (folder
                        watcher), video.rs (optional ffmpeg conversion)
  chromium/             Cargo.lock for the Chromium build + patches for Tauri's CEF runtime and winit-gtk4
src/                    main.ts (board, interactions, panels), api.ts (Tauri, server or browser mock),
                        mock.ts, ui.ts (dialogs, menus), viewer.ts, settings.ts, cork.ts, style.css, types.ts
scripts/                build-linux.sh, run-chromium.sh, chromium.py, fetch-cef.py
packaging/linux/        .desktop file, per-user install.sh for the tarball
packaging/server/       Containerfile + smoke-test.sh
.github/workflows/      ci.yml (tests), release.yml (Linux x86 + ARM, Windows, Android), server.yml (image)
```

## Data

`<data>/boards/<id>/board.json` + `<data>/boards/<id>/assets/<pictures>`, `<data>/config.json`
(default board), deleted boards in `<data>/trash/`. `<data>` is `$RECOLO_DIR`, else the folder
chosen in Settings (`~/.config/recolo/location`), else `~/.local/share/recolo` on Linux and
`%APPDATA%\recolo` on Windows.

- **Board:** `format, id, name, rev (+1 per save), created, updated, meta_updated, ai_share, pins[],
  edges[], deleted{id → ms}, trash[], next`.
- **Trash (deletion history):** every removal (app, `recolo rm`, Claude's `unpin`, the server page)
  goes through `Board::trash_pins` and becomes one `TrashEntry {id, at, by, pins, edges, kids}`,
  kept 30 days (max 500). `restore_trash` puts it back (folder contents too, if they haven't moved),
  `purge_trash` deletes for good; both tombstone the entry id so syncing agrees. Undo (`put_back`)
  takes the matching entry out. `ai_view` leaves the trash out.
- **Pin:** `id, kind (note|link|image|file|dir|folder), x, y, w, h, title, text, url, path, asset,
  color, parent, folded, inbox, ai (open|read_only|hidden), by, created, updated`.
  Pins inside folders keep board coordinates; moving a folder moves what's inside.
- **Edge:** `id, from, to, label, updated`. No duplicates in either direction.
- **Ids** get a random tail (`p15k3x`) and pictures a content fingerprint (`cat-1a2b3c4d.png`), so
  devices working offline never collide.
- **Every write** goes through `Store::update`: lock `<board>/.lock`, load, change, `rev + 1`,
  atomic write (temp file + rename).
- **Sync:** `Board::merge` merges two copies pin by pin and line by line; the newer `updated` wins,
  ties are settled by content so every device picks the same; removals are kept as tombstones in
  `deleted`. Merging is order-independent and idempotent. Device clocks decide "newer".
- **AI access:** `ai_share` per board (off by default) and `ai` per pin; folders pass their rule on
  and the strictest wins (`Board::ai_rule`, `Board::ai_view`). Only the app and `recolo` can change them.

## The app

- Tauri commands live in `src-tauri/src/lib.rs` and mostly call `recolo_core::ops`; each returns
  the whole board after the change.
- Pictures are served through `pinasset://`, pinned media files through `pinfile://` (with HTTP
  Range for seeking).
- The desktop app watches the data folder and redraws when `rev` changes, so changes from `recolo`
  and the MCP server show up live.
- Undo/redo: the app diffs the board before and after each change and sends the old or new
  versions of just those pins and lines back with `put_back`. Changes from other tools in between
  survive. History is per board, in memory, 100 steps.
- `api.ts` picks a backend: Tauri in the app, `recolo-server` when the page is served by it
  (`/api/ping`), otherwise `mock.ts` with sample data (`npm run dev`).

## The server

`crates/recolo-server` (tiny_http, a thread per request; guide in [server.md](server.md)):

- `GET /api/ping`, `POST /api/login` / `logout` (cookie), otherwise `Authorization: Bearer <token>`.
  Tokens are made with `recolo-server token add <name>`; only SHA-256 hashes are stored in
  `<data>/.server/tokens.json`.
- `GET /api/boards`, `GET /api/boards/:id`, `GET /api/boards/:id/assets` (picture names), `POST /api/boards/:id/sync` (send your copy, get the
  merged one back), `DELETE /api/boards/:id` (deleted boards answer 410 to old copies),
  `GET`/`PUT /api/boards/:id/assets/:file`.
- `POST /api/cmd/:name` runs an app command for the web page (`ops::dispatch`; local file paths
  are refused).
- `GET /api/changes?since=N`: long poll, answers when something changes or after 25 s.
- `GET /downloads/` (`downloads.rs`): a mirror of a GitHub release's files (default: the `dev`
  pre-release), refreshed every 30 minutes, served without login.
- **The claude.ai connector** (`oauth.rs`): `/.well-known/oauth-protected-resource` and
  `/.well-known/oauth-authorization-server`, `POST /oauth/register` (dynamic client
  registration), `GET`/`POST /oauth/authorize` (the approval page: a device token or the web
  page's login; the form carries a one-time request id), `POST /oauth/token` (code + PKCE S256,
  refresh tokens rotate), and `POST /mcp`: JSON-RPC handled by `recolo_mcp::handle_as` with
  `local_files: false` (no `image_path`). Access (`pba_…`) and refresh (`pbr_…`) tokens are
  stored as hashes in `<data>/.server/oauth.json`; `/mcp` also takes a device token. Token and
  grant files are re-read when they change on disk, so the CLI's `token rm` / `ai rm` act at once.

## Sync (the apps)

`crates/recolo-sync` (blocking HTTP with `ureq` + rustls, so it works the same on Linux, Windows
and Android) runs one round with `sync_all(store, remote, state)`:

- Each local board whose `rev` or the server's `updated` changed since the last round is sent to
  `POST /api/boards/:id/sync`; the merged answer is merged back with `Store::sync_in_changed`
  (writes only if something changed, so unchanged boards stay quiet on both sides).
- Boards only the server has are fetched; a board we had (in `State`) that's gone here is deleted
  on the server; one deleted on the server after our last change is moved to the local trash.
- Pictures a board uses are uploaded or downloaded by name (`GET /api/boards/:id/assets` lists
  them; names carry a content fingerprint).
- `State` (per device: server, data folder, per board the last synced `rev` / server `updated`) is
  how "deleted here" is told apart from "new on the server".

In the app, `src-tauri/src/sync.rs` runs rounds on a worker thread: at start, when the board files
change (checked every 3 s by size + time, which works on Android and for `recolo` / AI changes), when
`/api/changes` reports something, every 5 minutes, and with growing pauses while offline. Address
and token live in `sync.json` in the app's config folder (mode 600), state in `sync-state.json`.
Status goes to the window as `sync-status` events (Settings → Sync, the dot on ⚙).

## Building

Debian/Ubuntu:

```sh
sudo apt install -y build-essential pkg-config git python3 curl file rpm patchelf \
  libgtk-4-dev libgtk-3-dev libwebkit2gtk-4.1-dev librsvg2-dev libxdo-dev libssl-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
# Node.js 22+
npm install
```

- `npm run dev`: the board in a browser with sample data (nothing is saved).
- `npm run tauri dev`: the app on WebKitGTK (fine for quick work).
- `npm run chromium`: the app on Chromium, like the packages. The first run downloads CEF (~1 GB)
  and builds Tauri's CLI from the pinned commit into `.tools/`.
- `scripts/build-linux.sh deb|all|tarball|none` (`--webkit` for the WebKitGTK build). It runs
  `scripts/chromium.py apply`, which switches `src-tauri/Cargo.toml` and the lock to the pinned
  `feat/cef` Tauri with the patches, builds, then switches back. **Never commit the applied state.**
- After changing app dependencies, refresh the Chromium lockfile:
  `python3 scripts/chromium.py apply && (cd src-tauri && cargo metadata --features chromium >/dev/null) && cp src-tauri/Cargo.lock src-tauri/chromium/Cargo.lock && python3 scripts/chromium.py revert`
- Server image: `podman build -f packaging/server/Containerfile .`
- Android: Android Studio (SDK + NDK), JDK 17, the Android Rust targets, then
  `npx tauri android init`, `python3 scripts/android-patch.py` (our MainActivity for the share menu
  and the widgets, and their manifest entries, from `packaging/android/`), then `npx tauri android dev` or
  `npx tauri android build --debug --apk --target x86_64` (e.g. for Waydroid).
- Files: pictures and files copied into a board live in `<board>/assets/` as `<name>-<fingerprint>.<ext>`
  and sync like pictures; a file pin has either `path` (a file on one computer) or `asset`.
  The app sends picked files in base64 parts (`upload_part`, then `upload_done`): Android's IPC
  only carries JSON, so raw bodies don't work there. The server page uses `POST /api/boards/:id/upload`.
- Browser preview: add `?desktop` to the address to try the desktop-only parts (File → path dialog,
  "Folder on this computer…") with the mock data.

Use a throwaway data folder while testing, so your real boards stay untouched:
`RECOLO_DIR=/tmp/pb-test npm run chromium`.

## Checks

```sh
cargo test --workspace                              # core, CLI, MCP server, sync server, sync client
cargo test --manifest-path src-tauri/Cargo.toml     # the app
cargo clippy --workspace
npm run build
```

CI runs these on every push. Release builds run on tags `v*`, on branches named
`build-check/<anything>` and by hand (Actions → Release builds). A `v*` tag must match the version,
which lives in `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and the workspace
`Cargo.toml` (change them together).

Android signing: without the secrets `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`,
`ANDROID_KEY_ALIAS` (and `ANDROID_KEY_PASSWORD`), each APK gets a one-off key.

## Versions and releases

- Bug fixes only: raise the last number (0.2.0 → 0.2.1). New features or bigger changes: raise the
  middle one (0.2.x → 0.3.0). The version lives in `package.json`, `src-tauri/tauri.conf.json`,
  `src-tauri/Cargo.toml` and the workspace `Cargo.toml` (change all four; refresh the lock files and
  `src-tauri/chromium/Cargo.lock`). Android's version code follows from it.
- Write the changes into `CHANGELOG.md` under `## [x.y.z] - date`; that section becomes the text of
  the GitHub release.
- Tag `vx.y.z` on `main` and push the tag: "Release builds" builds everything and publishes the
  release. `recolo-server`'s `/downloads/` follows the newest release. The `dev` pre-release holds
  builds between releases.

## Known limits

- The Chromium (CEF) build has no H.264/AAC, so many `.mp4` files only play after conversion
  (Settings → Video, needs ffmpeg). WebM/VP9/AV1 play directly.
- Links dragged from other programs into the Linux app go through a patched winit-gtk4 drop handler
  (`src-tauri/chromium/patches/winit-gtk4/`); only the address arrives, not the title.
- YouTube's player in the Linux app: YouTube doesn't trust CEF and ends videos after about a minute (the same
  video goes on in ordinary Chromium, whatever page it's in). So links open in the browser there by default, and the
  player offers to go on in the browser when it's cut off. On Android the player has a WebView of its own
  (`packaging/android/Tube.kt`): frames in the app's page could call `window.RecoloAndroid`.
- Voice notes (`src/voice.ts`): CEF and WebView2 have `webkitSpeechRecognition` but no service behind it, so the
  computer apps record WebM/Opus instead. Recordings carry their length in the file name, because MediaRecorder's files
  don't say it. On Android `VoiceActivity.kt` starts the system's speech window (no microphone permission needed) and
  leaves the text in the share inbox with `voice: true`; texts not answered yet are kept in localStorage `pb.voice`.
- The 3D view (`src/scene.ts`) is made of copies and only for looking. It draws in a fixed order from the wall to the
  strings instead of using `preserve-3d`: Chromium's depth sorting mixed up pieces of the many tilted sheets. Above 150
  cards they lie flat, because every raised card, shadow and pushpin is a layer for the graphics chip.
- Homescreen widgets (`packaging/android/Widgets.kt`, `BoardPicture.kt`, `res/`): they call the app's own library through
  JNI (`Boards` ↔ `src-tauri/src/widgets.rs` ↔ `recolo-core/src/widget.rs`), so they read, tick and sync without the page.
  A board is drawn natively, twice (light and dark). Lists are part of the widget from Android 12 on; with a
  `RemoteViewsService` the homescreen loses touch when our process ends. The sync after a tick doesn't ask Android for a
  network: it would wait for a "validated" one, and a server at home counts without internet too.
- Graphics memory is tight on phones: Android's log says "tile memory limits exceeded, some content may not draw" and
  things go missing. All cards must share the one layer of `#world` (`#ground` and the tiny shift in `#baked`'s transform
  see to that): Chromium never draws a `will-change` layer smaller again.
- Smooth zooming (60 frames a second) needs both of these. The cork is one canvas a bit larger than the screen, moved by
  the graphics chip; as a CSS background Chromium drew it again, in hundreds of tiles, for every step. And nothing in
  `#world` may be millions of pixels large, not even something invisible like an SVG mask: it counts for the layer's
  size, which then changes by a pixel from rounding while zooming, and each time the whole board is drawn again.
- Notes and cards can't be resized yet.
