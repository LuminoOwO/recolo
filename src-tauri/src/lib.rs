//! The Recolo app: the board window on top of `recolo-core`.
//!
//! On desktop it uses the same data folder as the `recolo` command and the MCP
//! server, and watches it, so whatever they change shows up right away.

#[cfg(all(target_os = "linux", feature = "chromium"))]
mod glibpoll;
#[cfg(all(target_os = "linux", feature = "chromium", pb_gtk4_no_wayland))]
mod gdk4_stubs;
#[cfg(all(target_os = "linux", pb_gdk_no_wayland))]
mod gdk_stubs;
mod sync;
#[cfg(target_os = "android")]
mod widgets;
mod video;
#[cfg(desktop)]
mod watch;

use recolo_core::{Board, BoardSummary, Edge, Kind, NewPin, Pin, PinPatch, Store};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

struct App {
    store: Store,
    video: video::Video,
    sync: sync::Sync,
}

type Res<T> = Result<T, String>;

fn e(err: recolo_core::Error) -> String {
    err.to_string()
}

// Board operations live in recolo_core::ops (shared with recolo-server); these are the Tauri doors to them.
use recolo_core::ops::{self, Change, Move, RemoveResult, Removed};

#[tauri::command]
fn sync_status(app: State<App>) -> sync::Status {
    app.sync.status()
}

/// Checks the address and token with the server (network: runs off the main thread).
#[tauri::command(async)]
fn sync_connect(app: State<'_, App>, server: String, token: String) -> Res<sync::Status> {
    app.sync.connect(&server, &token)
}

/// Settings → Server: what there is to see, or (`action`) a change (network: off the main thread).
#[tauri::command(async)]
fn server_admin(app: State<'_, App>, action: Option<String>, args: serde_json::Value) -> Res<serde_json::Value> {
    app.sync.admin(action.as_deref(), &args)
}

#[tauri::command]
fn sync_disconnect(app: State<App>) -> Res<sync::Status> {
    app.sync.disconnect()
}

#[tauri::command]
fn sync_now(app: State<App>) {
    app.sync.now()
}

#[tauri::command]
fn list_boards(app: State<App>) -> Res<Vec<BoardSummary>> {
    app.store.list().map_err(e)
}

/// Opens a board by id or name; none: the default (made on first start).
#[tauri::command]
fn open_board(app: State<App>, board: Option<String>) -> Res<Board> {
    ops::open_board(&app.store, board.as_deref()).map_err(e)
}

#[tauri::command]
fn create_board(app: State<App>, name: String) -> Res<Board> {
    app.store.create(&name).map_err(e)
}

#[tauri::command]
fn rename_board(app: State<App>, board: String, name: String) -> Res<Board> {
    app.store.rename(&board, &name).map_err(e)
}

#[tauri::command]
fn delete_board(app: State<App>, board: String) -> Res<()> {
    app.store.delete(&board).map_err(e)
}

#[tauri::command]
fn set_default_board(app: State<App>, board: String) -> Res<()> {
    app.store.set_default(&board).map_err(e)
}

#[tauri::command]
fn add_pin(app: State<App>, board: String, pin: NewPin) -> Res<Change> {
    ops::add_pin(&app.store, &board, pin, "app").map_err(e)
}

/// A new board as a part of this one, with the pin that shows it.
#[tauri::command]
fn make_sub_board(app: State<App>, board: String, name: String, x: Option<f64>, y: Option<f64>, parent: Option<String>) -> Res<Change> {
    ops::make_sub_board(&app.store, &board, &name, x, y, parent, "app").map_err(e)
}

#[tauri::command]
fn peek_boards(app: State<App>, ids: Vec<String>) -> Vec<recolo_core::Peek> {
    ops::peek_boards(&app.store, &ids)
}

#[tauri::command]
fn set_sub_of(app: State<App>, board: String, parent: Option<String>) -> Res<Board> {
    app.store.set_sub_of(&board, parent.as_deref()).map_err(e)
}

#[tauri::command]
fn update_pin(app: State<App>, board: String, id: String, patch: PinPatch) -> Res<Change> {
    ops::update_pin(&app.store, &board, &id, patch).map_err(e)
}

/// Moves several pins at once (a drag). Folders take their pins along.
#[tauri::command]
fn move_pins(app: State<App>, board: String, moves: Vec<Move>) -> Res<Change> {
    ops::move_pins(&app.store, &board, &moves).map_err(e)
}

#[tauri::command]
fn set_on(app: State<App>, board: String, id: String, host: Option<String>) -> Res<Change> {
    ops::set_on(&app.store, &board, &id, host.as_deref()).map_err(e)
}

#[tauri::command]
fn set_parent(app: State<App>, board: String, id: String, folder: Option<String>) -> Res<Change> {
    ops::set_parent(&app.store, &board, &id, folder.as_deref()).map_err(e)
}

#[tauri::command]
fn remove_pins(app: State<App>, board: String, ids: Vec<String>) -> Res<RemoveResult> {
    ops::remove_pins(&app.store, &board, &ids, "app").map_err(e)
}

/// Puts a removal from the trash back on the board.
#[tauri::command]
fn trash_restore(app: State<App>, board: String, entry: String) -> Res<Change> {
    ops::trash_restore(&app.store, &board, &entry).map_err(e)
}

/// Deletes trash entries for good (none given: empties the trash).
#[tauri::command]
fn trash_purge(app: State<App>, board: String, entries: Option<Vec<String>>) -> Res<Change> {
    ops::trash_purge(&app.store, &board, entries.as_deref()).map_err(e)
}

/// Undo / redo: puts the pins and lines back as they were.
#[tauri::command]
fn put_back(app: State<App>, board: String, pins: Vec<Pin>, drop_pins: Vec<String>, edges: Vec<Edge>, drop_edges: Vec<String>) -> Res<Change> {
    ops::put_back(&app.store, &board, pins, &drop_pins, edges, &drop_edges).map_err(e)
}

#[tauri::command]
fn restore(app: State<App>, board: String, removed: Removed) -> Res<Change> {
    ops::restore(&app.store, &board, removed).map_err(e)
}

#[tauri::command]
fn connect(app: State<App>, board: String, from: String, to: String, label: Option<String>, arrow: Option<String>) -> Res<Change> {
    ops::connect(&app.store, &board, &from, &to, label, arrow.as_deref()).map_err(e)
}

#[tauri::command]
fn disconnect(app: State<App>, board: String, edge: String) -> Res<Change> {
    ops::disconnect(&app.store, &board, &edge).map_err(e)
}

#[tauri::command]
fn fold(app: State<App>, board: String, id: String, folded: bool) -> Res<Change> {
    ops::fold(&app.store, &board, &id, folded).map_err(e)
}

#[tauri::command]
fn make_folder(app: State<App>, board: String, name: String, ids: Vec<String>, x: Option<f64>, y: Option<f64>) -> Res<Change> {
    ops::make_folder(&app.store, &board, &name, &ids, x, y, "app").map_err(e)
}

/// A pasted or picked picture (base64) becomes an image pin.
#[tauri::command]
fn import_image(app: State<App>, board: String, name: String, data: String, x: Option<f64>, y: Option<f64>, parent: Option<String>) -> Res<Change> {
    ops::import_image(&app.store, &board, &name, &data, x, y, parent, "app").map_err(e)
}

/// Loads a link's preview from its page (title, description, picture). `again`: replaces what's there.
#[tauri::command]
async fn link_preview(handle: tauri::AppHandle, board: String, id: String, again: bool) -> Res<Change> {
    tauri::async_runtime::spawn_blocking(move || recolo_sync::preview::link_preview(&handle.state::<App>().store, &board, &id, again, false).map_err(e))
        .await
        .map_err(|x| x.to_string())?
}

/// A picture someone picked for a link.
#[tauri::command]
fn link_picture(app: State<App>, board: String, id: String, name: String, data: String) -> Res<Change> {
    ops::link_picture(&app.store, &board, &id, &name, &data).map_err(e)
}

/// Files and folders dropped on the window (or typed in): pictures are copied in, the rest pinned by path.
#[tauri::command]
fn add_paths(app: State<App>, board: String, paths: Vec<String>, x: f64, y: f64, parent: Option<String>) -> Res<Change> {
    ops::add_paths(&app.store, &board, &paths, x, y, parent, "app").map_err(e)
}

/// Opens a link in the browser, a file in its app, a folder in the file manager, a picture in the viewer.
#[tauri::command]
fn open_pin(handle: tauri::AppHandle, app: State<App>, board: String, id: String) -> Res<()> {
    let b = app.store.load(&board).map_err(e)?;
    let p = b.pin(&id).ok_or("no such pin")?;
    let opener = handle.opener();
    match p.kind {
        Kind::Link => opener.open_url(p.url.as_deref().unwrap_or(""), None::<&str>).map_err(|x| x.to_string()),
        Kind::Image if p.asset.is_none() => opener.open_url(p.url.as_deref().unwrap_or(""), None::<&str>).map_err(|x| x.to_string()),
        Kind::Image => {
            let f = app.store.assets_dir(&board).join(p.asset.as_deref().unwrap_or(""));
            opener.open_path(f.to_string_lossy(), None::<&str>).map_err(|x| x.to_string())
        }
        // A file the board carries: open the copy in its assets.
        Kind::File if p.asset.is_some() => {
            let f = app.store.asset_path(&board, p.asset.as_deref().unwrap_or("")).ok_or("the file isn't on this device yet (it comes with the next sync)")?;
            opener.open_path(f.to_string_lossy(), None::<&str>).map_err(|x| x.to_string())
        }
        Kind::File | Kind::Dir => {
            let path = p.path.clone().unwrap_or_default();
            if !Path::new(&path).exists() {
                return Err(format!("{path} isn't there any more"));
            }
            opener.open_path(path, None::<&str>).map_err(|x| x.to_string())
        }
        _ => Ok(()),
    }
}

/// Native "open" dialog (desktop): the chosen files or folders; nothing when cancelled.
#[tauri::command]
async fn pick_paths(title: String, folders: bool) -> Res<Vec<String>> {
    #[cfg(desktop)]
    {
        let d = rfd::AsyncFileDialog::new().set_title(&title);
        let picked = if folders { d.pick_folders().await } else { d.pick_files().await };
        Ok(picked.unwrap_or_default().into_iter().map(|f| f.path().to_string_lossy().to_string()).collect())
    }
    #[cfg(mobile)]
    {
        let _ = (title, folders);
        Err("not on phones".into())
    }
}

/// Copies files on this device into the board (desktop: chosen in a dialog; phones: shared from
/// other apps). Pictures become picture pins, everything else file pins that carry the file.
#[tauri::command]
fn import_local(app: State<App>, board: String, paths: Vec<String>, x: f64, y: f64, parent: Option<String>) -> Res<Change> {
    let mut last = None;
    for (i, path) in paths.iter().enumerate() {
        let off = i as f64 * 30.0;
        last = Some(ops::import_local(&app.store, &board, Path::new(path), Some(x + off), Some(y + off), parent.clone(), "app").map_err(e)?);
    }
    last.ok_or_else(|| "no files".into())
}

/// Where files picked in the page wait while their parts come in.
fn upload_file(handle: &tauri::AppHandle, id: &str) -> Res<std::path::PathBuf> {
    if id.is_empty() || id.len() > 40 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("bad upload id".into());
    }
    let dir = handle.path().app_cache_dir().map_err(|x| x.to_string())?.join("uploads");
    std::fs::create_dir_all(&dir).map_err(|x| x.to_string())?;
    Ok(dir.join(id))
}

/// One part of a file picked in the page (phones: with the file chooser), base64. Android's IPC
/// only carries JSON, so files come in parts instead of one raw body. Returns the size so far.
#[tauri::command]
async fn upload_part(handle: tauri::AppHandle, id: String, offset: u64, data: String) -> Res<u64> {
    use base64::Engine;
    use std::io::Write;
    let f = upload_file(&handle, &id)?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.as_bytes()).map_err(|x| x.to_string())?;
    if offset == 0 {
        // Leftovers of uploads that never finished.
        if let Ok(list) = std::fs::read_dir(f.parent().unwrap_or(Path::new("."))) {
            for old in list.flatten() {
                let stale = old.metadata().and_then(|m| m.modified()).map(|t| t.elapsed().map(|d| d.as_secs() > 3600).unwrap_or(false)).unwrap_or(false);
                if stale {
                    let _ = std::fs::remove_file(old.path());
                }
            }
        }
    }
    let have = if offset == 0 { 0 } else { std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0) };
    if have != offset {
        return Err("a part of the file went missing; try again".into());
    }
    let mut out = std::fs::OpenOptions::new().create(true).append(offset != 0).write(true).truncate(offset == 0).open(&f).map_err(|x| x.to_string())?;
    out.write_all(&bytes).map_err(|x| x.to_string())?;
    Ok(offset + bytes.len() as u64)
}

/// The last step of an upload: the file goes into the board (a picture card or a file card).
#[tauri::command]
async fn upload_done(handle: tauri::AppHandle, id: String, board: String, name: String, x: f64, y: f64, parent: Option<String>) -> Res<Change> {
    let f = upload_file(&handle, &id)?;
    let app = handle.state::<App>();
    let done = ops::import_path(&app.store, &board, &name, &f, true, Some(x), Some(y), parent.filter(|p| !p.is_empty()), "app").map_err(e);
    let _ = std::fs::remove_file(&f);
    done
}

/// Saves a copy of a pin's picture or file. Desktop: asks where (a save dialog); phones: into
/// Download/Recolo. Returns where it went ("" when the dialog was cancelled).
#[tauri::command]
async fn save_copy(handle: tauri::AppHandle, board: String, id: String) -> Res<String> {
    let app = handle.state::<App>();
    let b = app.store.load(&board).map_err(e)?;
    let p = b.pin(&id).ok_or("no such pin")?.clone();
    // What to save: the board's copy, or (pictures from the web) the address.
    enum From {
        File(PathBuf),
        Bytes(Vec<u8>),
    }
    let (from, name) = match (&p.asset, &p.url) {
        (Some(a), _) => {
            let f = app.store.asset_path(&board, a).ok_or("the file isn't on this device yet (it comes with the next sync)")?;
            let name = nice_name(&p, a);
            (From::File(f), name)
        }
        (None, Some(url)) if p.kind == Kind::Image => {
            let url = url.clone();
            let bytes = tauri::async_runtime::spawn_blocking(move || -> Result<Vec<u8>, String> {
                let mut r = ureq::get(&url).call().map_err(|x| x.to_string())?;
                r.body_mut().with_config().limit(256 << 20).read_to_vec().map_err(|x| x.to_string())
            })
            .await
            .map_err(|x| x.to_string())??;
            let from_url = url_file_name(p.url.as_deref().unwrap_or(""));
            let name = nice_name(&p, &from_url);
            (From::Bytes(bytes), name)
        }
        _ => return Err("only pictures and files the board carries can be saved".into()),
    };
    #[cfg(desktop)]
    let dest = {
        let mut d = rfd::AsyncFileDialog::new().set_title("Save a copy").set_file_name(&name);
        if let Ok(dir) = handle.path().download_dir() {
            d = d.set_directory(dir);
        }
        let Some(f) = d.save_file().await else { return Ok(String::new()) };
        f.path().to_path_buf()
    };
    #[cfg(mobile)]
    let dest = {
        let dir = PathBuf::from("/storage/emulated/0/Download/Recolo");
        std::fs::create_dir_all(&dir).map_err(|x| format!("{}: {x}", dir.display()))?;
        free_name(&dir, &name)
    };
    match from {
        From::File(f) => std::fs::copy(&f, &dest).map(|_| ()),
        From::Bytes(b) => std::fs::write(&dest, b),
    }
    .map_err(|x| format!("{}: {x}", dest.display()))?;
    Ok(dest.display().to_string())
}

#[derive(Serialize)]
struct Saved {
    /// Where it went ("" when the dialog was cancelled).
    path: String,
    /// Pictures and files that aren't on this device and were left out.
    missing: usize,
}

/// Saves a board as one file. Desktop: asks where; phones: into Download/Recolo.
#[tauri::command]
async fn export_board(handle: tauri::AppHandle, board: String) -> Res<Saved> {
    let name = recolo_core::bundle_name(&handle.state::<App>().store.load(&board).map_err(e)?.name);
    #[cfg(desktop)]
    let dest = {
        let mut d = rfd::AsyncFileDialog::new().set_title("Export board").set_file_name(&name).add_filter("Recolo board", &[recolo_core::BUNDLE_EXT]);
        if let Ok(dir) = handle.path().document_dir() {
            d = d.set_directory(dir);
        }
        let Some(f) = d.save_file().await else { return Ok(Saved { path: String::new(), missing: 0 }) };
        f.path().to_path_buf()
    };
    #[cfg(mobile)]
    let dest = {
        let dir = PathBuf::from("/storage/emulated/0/Download/Recolo");
        std::fs::create_dir_all(&dir).map_err(|x| format!("{}: {x}", dir.display()))?;
        free_name(&dir, &name)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let done = handle.state::<App>().store.export(&board, &dest).map_err(e)?;
        Ok(Saved { path: dest.display().to_string(), missing: done.missing })
    })
    .await
    .map_err(|x| x.to_string())?
}

/// Makes a new board from an exported file: a path on this device, or an upload from the page
/// (`upload_part`; phones).
#[tauri::command]
async fn import_board(handle: tauri::AppHandle, path: Option<String>, upload: Option<String>) -> Res<Board> {
    let uploaded = upload.map(|id| upload_file(&handle, &id)).transpose()?;
    let from = uploaded.clone().or(path.map(PathBuf::from)).ok_or("no file")?;
    let done = tauri::async_runtime::spawn_blocking(move || handle.state::<App>().store.import(&from, u64::MAX).map_err(e)).await.map_err(|x| x.to_string())?;
    if let Some(f) = uploaded {
        let _ = std::fs::remove_file(f);
    }
    done
}

/// A file name for a saved copy: the pin's title if it looks like one, else the stored name
/// without its fingerprint (`cat-1a2b3c4d.png` → `cat.png`).
fn nice_name(p: &Pin, stored: &str) -> String {
    let ext = Path::new(stored).extension().map(|x| x.to_string_lossy().to_string());
    let title = p.title.trim();
    if !title.is_empty() && Path::new(title).extension().is_some() && !title.contains(['/', '\\']) {
        return title.to_string();
    }
    let stem = Path::new(stored).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "picture".into());
    let stem = match stem.rsplit_once('-') {
        Some((a, fp)) if fp.len() == 8 && fp.bytes().all(|b| b.is_ascii_hexdigit()) => a.to_string(),
        _ => stem,
    };
    let base = if title.is_empty() || title.contains(['/', '\\']) { stem } else { title.to_string() };
    match ext {
        Some(x) => format!("{base}.{x}"),
        None => base,
    }
}

/// The last part of a web address, as a file name.
fn url_file_name(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let last = percent_decode(path.rsplit('/').next().unwrap_or(""));
    if last.contains('.') { last } else { format!("{}.jpg", if last.is_empty() { "picture" } else { &last }) }
}

/// `name`, or `name (2)` etc. if a file with that name is already in `dir`.
#[cfg_attr(desktop, allow(dead_code))]
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
    let ext = p.extension().map(|x| format!(".{}", x.to_string_lossy())).unwrap_or_default();
    let mut out = dir.join(name);
    let mut n = 2;
    while out.exists() {
        out = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    out
}

/// Pins on all boards whose title, text, address or path contain all the words.
#[tauri::command]
fn search(app: State<App>, query: String) -> Res<Vec<recolo_core::Found>> {
    app.store.search(&query, None).map_err(e)
}

/// Things other apps shared to Recolo (Android's share menu). Our MainActivity writes each share
/// as `<n>.json` (+ the shared files) into the app's `share-inbox` folder; this hands them to the
/// page once and removes the notes (the files are removed once imported).
#[derive(Serialize, serde::Deserialize, Default)]
struct Shared {
    #[serde(default)]
    text: String,
    #[serde(default)]
    subject: String,
    #[serde(default)]
    files: Vec<SharedFile>,
    /// Spoken (VoiceActivity.kt), not shared.
    #[serde(default)]
    voice: bool,
    /// When it was said (ms).
    #[serde(default)]
    at: u64,
}
#[derive(Serialize, serde::Deserialize)]
struct SharedFile {
    path: String,
    name: String,
    #[serde(default)]
    mime: String,
}

#[tauri::command]
fn take_shared(handle: tauri::AppHandle) -> Vec<Shared> {
    let _ = &handle;
    #[cfg(mobile)]
    {
        // One at a time, so a share is never handed out twice.
        static TAKING: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = TAKING.lock().unwrap_or_else(|p| p.into_inner());
        let mut out = Vec::new();
        for dir in share_inboxes(&handle) {
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            // Shared files already copied into a board (an hour is plenty): gone.
            let rd: Vec<_> = rd.filter_map(|e| e.ok()).collect();
            for e in &rd {
                let old = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() > 3600);
                if old && e.path().is_dir() {
                    let _ = std::fs::remove_dir_all(e.path());
                }
            }
            let mut notes: Vec<PathBuf> = rd.iter().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
            notes.sort();
            for n in notes {
                if let Ok(s) = std::fs::read_to_string(&n).map_err(|_| ()).and_then(|t| serde_json::from_str::<Shared>(&t).map_err(|_| ())) {
                    out.push(s);
                }
                let _ = std::fs::remove_file(&n);
            }
        }
        out
    }
    #[cfg(desktop)]
    Vec::new()
}

/// Where MainActivity puts shared things (`filesDir/share-inbox`), seen from Rust.
#[cfg(mobile)]
fn share_inboxes(handle: &tauri::AppHandle) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(d) = handle.path().app_data_dir() {
        dirs.push(d.join("share-inbox"));
        if let Some(parent) = d.parent() {
            dirs.push(parent.join("files").join("share-inbox"));
        }
    }
    dirs.push(PathBuf::from(format!("/data/data/{}/files/share-inbox", handle.config().identifier)));
    dirs.dedup();
    dirs
}

/// Shows a file in its folder.
#[tauri::command]
fn reveal_pin(handle: tauri::AppHandle, app: State<App>, board: String, id: String) -> Res<()> {
    let b = app.store.load(&board).map_err(e)?;
    let p = b.pin(&id).ok_or("no such pin")?;
    let path = match (&p.path, &p.asset) {
        (Some(path), _) => PathBuf::from(path),
        (None, Some(a)) => app.store.assets_dir(&board).join(a),
        _ => return Err("this pin has no file on this computer".into()),
    };
    if !path.exists() {
        return Err(format!("{} doesn't exist (anymore)", path.display()));
    }
    // Highlight the item in its folder where the file manager supports that (Windows, macOS, and
    // Linux file managers with the FileManager1 D-Bus interface); otherwise just open the folder.
    match handle.opener().reveal_item_in_dir(&path) {
        Ok(()) => Ok(()),
        Err(first) => {
            let parent = path.parent().ok_or_else(|| first.to_string())?;
            handle.opener().open_path(parent.to_string_lossy(), None::<&str>).map_err(|x| format!("{first}; {x}"))
        }
    }
}

#[derive(Serialize)]
struct Info {
    data_dir: String,
    version: &'static str,
    engine: &'static str,
}

/// How many frames a picture in a board's assets has (GIFs: to show a pause button only on moving
/// ones; the page can't read pinasset:// files itself). -1: not a GIF.
#[tauri::command]
fn gif_frames(app: State<App>, board: String, file: String) -> Res<i32> {
    Store::check_id(&board).map_err(e)?;
    if file.is_empty() || file.contains(['/', '\\']) || file.starts_with('.') {
        return Err("bad file name".into());
    }
    let bytes = std::fs::read(app.store.assets_dir(&board).join(&file)).map_err(|x| x.to_string())?;
    Ok(recolo_core::gif_frames(&bytes).map(|n| n as i32).unwrap_or(-1))
}

#[tauri::command]
fn app_info(app: State<App>) -> Info {
    Info { data_dir: app.store.root().display().to_string(), version: env!("CARGO_PKG_VERSION"), engine: engine() }
}

fn engine() -> &'static str {
    if cfg!(feature = "chromium") {
        "chromium"
    } else if cfg!(target_os = "linux") {
        "webkitgtk"
    } else if cfg!(target_os = "windows") {
        "webview2"
    } else if cfg!(target_os = "android") {
        "android-webview"
    } else {
        "wkwebview"
    }
}

/// Shares a board with AI assistants (the MCP server) or stops sharing it. Only the app and `recolo` do this.
#[tauri::command]
fn set_board_ai(app: State<App>, board: String, share: bool) -> Res<Change> {
    ops::set_board_ai(&app.store, &board, share).map_err(e)
}

#[tauri::command]
fn set_reminder(app: State<App>, board: String, id: String, remind: Option<recolo_core::Remind>) -> Res<Change> {
    ops::set_reminder(&app.store, &board, &id, remind).map_err(e)
}

/// All pins with a reminder, on every board.
#[tauri::command]
fn reminders(app: State<App>) -> Res<Vec<recolo_core::Found>> {
    app.store.reminders().map_err(e)
}

/// A reminder is due while the window may be out of sight: asks for attention (the taskbar button
/// flashes), and on Linux shows a notification of the desktop. Phones have their own (Reminders.kt).
#[tauri::command]
async fn notify(handle: tauri::AppHandle, title: String, body: String) {
    #[cfg(desktop)]
    if let Some(w) = handle.webview_windows().values().next() {
        let _ = w.request_user_attention(Some(tauri::UserAttentionType::Critical));
    }
    #[cfg(target_os = "linux")]
    {
        let show = async {
            let c = zbus::Connection::session().await?;
            let hints = std::collections::HashMap::from([("urgency", zbus::zvariant::Value::U8(2))]);
            let to = Some("org.freedesktop.Notifications");
            // The body may hold markup: what someone wrote on a pin is text.
            let body = body.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            c.call_method(to, "/org/freedesktop/Notifications", to, "Notify", &("Recolo", 0u32, "recolo-app", title, body, Vec::<String>::new(), hints, -1i32)).await?;
            Ok::<(), zbus::Error>(())
        };
        if let Err(x) = show.await {
            eprintln!("recolo: no desktop notification: {x}");
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (&handle, title, body);
}

/// What AI may do with these pins: "open", "read_only" or "hidden" (folders pass it on).
#[tauri::command]
fn set_ai(app: State<App>, board: String, ids: Vec<String>, rule: String) -> Res<Change> {
    ops::set_ai(&app.store, &board, &ids, &rule).map_err(e)
}

#[derive(Serialize)]
struct Location {
    /// The folder in use now.
    current: String,
    /// The folder chosen in the app, if any.
    chosen: Option<String>,
    /// The system default.
    system: String,
    /// `$RECOLO_DIR` is set and wins over the choice.
    env: bool,
}

#[tauri::command]
fn get_location(app: State<App>) -> Location {
    Location {
        current: app.store.root().display().to_string(),
        chosen: Store::chosen_location().map(|p| p.display().to_string()),
        system: Store::system_root().map(|p| p.display().to_string()).unwrap_or_default(),
        env: recolo_core::env_os("DIR").is_some(),
    }
}

/// Copies `from` into `to`, leaving files that already exist there alone.
fn copy_missing(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            let name = entry.file_name();
            if name.to_string_lossy().starts_with(".lock") {
                continue;
            }
            copy_missing(&entry.path(), &to.join(name))?;
        }
    } else if from.is_file() && !to.exists() {
        std::fs::copy(from, to)?;
    }
    Ok(())
}

/// Chooses the board folder for the app, `recolo` and the MCP server (None: the system default),
/// optionally copying the current boards there, then restarts the app.
#[tauri::command]
fn set_location(handle: tauri::AppHandle, app: State<App>, dir: Option<String>, copy: bool) -> Res<()> {
    let target = match dir.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        Some(d) => {
            let p = PathBuf::from(d);
            if !p.is_absolute() {
                return Err("Please give a full path (starting with / or a drive letter).".into());
            }
            Some(p)
        }
        None => None,
    };
    let new_root = match &target {
        Some(p) => p.clone(),
        None => Store::system_root().map_err(e)?,
    };
    if copy && new_root != app.store.root() {
        let old = app.store.root().to_path_buf();
        for part in ["boards", "trash", "config.json"] {
            copy_missing(&old.join(part), &new_root.join(part)).map_err(|x| format!("copying {part}: {x}"))?;
        }
    }
    Store::set_location(target.as_deref()).map_err(e)?;
    handle.restart()
}

#[tauri::command]
fn get_settings(app: State<App>) -> video::Settings {
    app.video.settings()
}

#[tauri::command]
fn set_settings(app: State<App>, settings: video::Settings) -> Res<()> {
    app.video.save(settings)
}

#[tauri::command]
async fn video_info(app: State<'_, App>) -> Res<video::CacheInfo> {
    Ok(app.video.info())
}

/// The file behind a video pin.
fn pinned_video(app: &App, board: &str, id: &str) -> Res<PathBuf> {
    let b = app.store.load(board).map_err(e)?;
    let p = b.pin(id).ok_or("no such pin")?;
    let path = p.path.clone().filter(|_| p.kind == Kind::File).ok_or("not a file pin")?;
    media_type(&path).ok_or("not a video")?;
    Ok(PathBuf::from(path))
}

#[tauri::command]
fn video_cached(app: State<App>, board: String, id: String) -> Res<bool> {
    Ok(app.video.cached(&pinned_video(&app, &board, &id)?).is_some())
}

#[derive(Clone, Serialize)]
struct Progress {
    board: String,
    id: String,
    done: f64,
}

/// Converts a video pin's file to WebM (ffmpeg), sending `video-progress` events; returns when done.
#[tauri::command]
async fn video_convert(handle: tauri::AppHandle, board: String, id: String) -> Res<()> {
    let src = pinned_video(&handle.state::<App>(), &board, &id)?;
    let h = handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let app = h.state::<App>();
        let last = std::cell::Cell::new(-1.0f64);
        app.video
            .convert(&src, |done| {
                // Every whole percent is plenty.
                if (done * 100.0).floor() > (last.get() * 100.0).floor() {
                    last.set(done);
                    let _ = h.emit("video-progress", Progress { board: board.clone(), id: id.clone(), done });
                }
            })
            .map(|_| ())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn video_cache_clear(app: State<App>) -> usize {
    app.video.clear()
}

#[tauri::command]
fn video_cache_open(handle: tauri::AppHandle, app: State<App>) -> Res<()> {
    let dir = app.video.cache_dir();
    std::fs::create_dir_all(&dir).map_err(|x| x.to_string())?;
    handle.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|x| x.to_string())
}

/// Media type of a video/audio file by its extension; `None` for everything else.
fn media_type(path: &str) -> Option<&'static str> {
    Some(match path.rsplit('.').next()?.to_lowercase().as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "ogv" => "video/ogg",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "weba" => "audio/webm",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        _ => return None,
    })
}

/// pinfile://localhost/<board>/<pin id>: the video/audio file a file pin points to, with HTTP
/// Range support so players can seek. Only files that are pinned, and only media types, are served.
fn pinned_file_response(store: &Store, video: &video::Video, req: &tauri::http::Request<Vec<u8>>) -> tauri::http::Response<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    const CHUNK: u64 = 4 << 20;
    let bad = |code: u16| tauri::http::Response::builder().status(code).body(Vec::new()).expect("response");
    let uri = req.uri().to_string();
    let rest = uri.split("://").nth(1).unwrap_or("");
    let rest = rest.split_once('/').map(|(_, p)| p).unwrap_or("");
    let decoded = percent_decode(rest.split(['?', '#']).next().unwrap_or(""));
    let Some((board, id)) = decoded.split_once('/') else { return bad(400) };
    if board.is_empty() || id.is_empty() || id.contains(['/', '\\']) || board.contains("..") {
        return bad(400);
    }
    let Ok(b) = store.load(board) else { return bad(404) };
    // The file it points to, or the copy the board carries.
    let Some(path) = b
        .pin(id)
        .filter(|p| p.kind == Kind::File)
        .and_then(|p| p.path.clone().or_else(|| p.asset.as_deref().and_then(|a| store.asset_path(board, a)).map(|f| f.to_string_lossy().to_string())))
    else {
        return bad(404);
    };
    let Some(mut mime) = media_type(&path) else { return bad(403) };
    // `?transcoded`: the WebM copy ffmpeg made of it (video.rs).
    let mut path = path;
    if req.uri().query().is_some_and(|q| q.split('&').any(|kv| kv == "transcoded")) {
        let Some(copy) = video.cached(Path::new(&path)) else { return bad(404) };
        if !req.headers().get("range").and_then(|v| v.to_str().ok()).is_some_and(|r| !r.starts_with("bytes=0-")) {
            video::Video::touch(&copy);
        }
        path = copy.to_string_lossy().into_owned();
        mime = "video/webm";
    }
    let Ok(mut f) = std::fs::File::open(&path) else { return bad(404) };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if len == 0 {
        return bad(404);
    }
    // "bytes=a-b", "bytes=a-" or "bytes=-n"; without a Range header, start at 0.
    let range = req.headers().get("range").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("bytes=")).map(|v| v.to_string());
    let (start, end) = match range.as_deref().and_then(|r| r.split(',').next()).and_then(|r| r.split_once('-')) {
        Some(("", n)) => {
            let n: u64 = n.trim().parse().unwrap_or(0).min(len);
            (len - n, len - 1)
        }
        Some((a, b)) => {
            let a: u64 = a.trim().parse().unwrap_or(0);
            let b: u64 = b.trim().parse().unwrap_or(len - 1);
            (a, b.min(len - 1))
        }
        None => (0, len - 1),
    };
    if start >= len || start > end {
        return tauri::http::Response::builder().status(416).header("Content-Range", format!("bytes */{len}")).body(Vec::new()).expect("response");
    }
    let end = end.min(start + CHUNK - 1);
    let mut buf = vec![0; (end - start + 1) as usize];
    if f.seek(SeekFrom::Start(start)).is_err() || f.read_exact(&mut buf).is_err() {
        return bad(500);
    }
    let whole = start == 0 && end == len - 1;
    tauri::http::Response::builder()
        .status(if whole { 200 } else { 206 })
        .header("Content-Type", mime)
        .header("Accept-Ranges", "bytes")
        .header("Content-Length", buf.len().to_string())
        .header("Content-Range", format!("bytes {start}-{end}/{len}"))
        .body(buf)
        .expect("response")
}

/// pinasset://localhost/<board>/<file>: the board's pictures.
fn asset_response(store: &Store, uri: &str) -> tauri::http::Response<Vec<u8>> {
    let path = uri.split("://").nth(1).unwrap_or("");
    let path = path.split_once('/').map(|(_, p)| p).unwrap_or("");
    let path = path.split(['?', '#']).next().unwrap_or("");
    let decoded = percent_decode(path);
    let mut parts = decoded.splitn(2, '/');
    let (board, file) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let bad = |code: u16| tauri::http::Response::builder().status(code).body(Vec::new()).expect("response");
    if board.is_empty() || file.is_empty() || file.contains(['/', '\\']) || file.starts_with('.') || board.contains("..") {
        return bad(400);
    }
    match std::fs::read(store.assets_dir(board).join(file)) {
        Ok(bytes) => {
            let mime = match file.rsplit('.').next().map(str::to_lowercase).as_deref() {
                Some("png") => "image/png",
                Some("jpg" | "jpeg") => "image/jpeg",
                Some("gif") => "image/gif",
                Some("webp") => "image/webp",
                Some("svg") => "image/svg+xml",
                Some("bmp") => "image/bmp",
                _ => "application/octet-stream",
            };
            tauri::http::Response::builder()
                .header("Content-Type", mime)
                .header("Cache-Control", "max-age=31536000, immutable")
                .body(bytes)
                .expect("response")
        }
        Err(_) => bad(404),
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Opens a YouTube video in the browser, from a certain second on.
#[tauri::command]
fn open_video(handle: tauri::AppHandle, id: String, start: u32) -> Res<()> {
    if id.len() != 11 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err("Not a YouTube video".into());
    }
    handle.opener().open_url(format!("https://www.youtube.com/watch?v={id}&t={start}s"), None::<&str>).map_err(|x| x.to_string())
}

/// The Chromium (CEF) runtime for the Linux build.
#[cfg(feature = "chromium")]
fn chromium_runtime() -> tauri_runtime_cef::Cef {
    let mut cef = tauri_runtime_cef::Cef::default();
    for switch in ["--disable-background-timer-throttling", "--disable-renderer-backgrounding"] {
        cef = cef.command_line_arg(switch.to_string(), None::<String>);
    }
    if chromium_sandbox_unusable() {
        eprintln!("Recolo: starting Chromium without its own sandbox (Flatpak, or no setuid chrome-sandbox helper and this system restricts unprivileged user namespaces)");
        cef = cef.sandbox(tauri_runtime_cef::SandboxPolicy::Disabled);
    }
    cef
}

/// The per-user (tarball) install can't ship a root-owned setuid
/// `chrome-sandbox`, and Ubuntu 23.10+ restricts unprivileged user namespaces
/// (Chromium's other sandbox). Inside Flatpak neither works.
#[cfg(feature = "chromium")]
fn chromium_sandbox_unusable() -> bool {
    use std::os::unix::fs::MetadataExt;
    if Path::new("/.flatpak-info").exists() {
        return true;
    }
    let helper = std::env::var_os("CHROME_DEVEL_SANDBOX")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok().and_then(|x| x.parent().map(|d| d.join("chrome-sandbox"))));
    let helper_ok = helper
        .and_then(|p| std::fs::metadata(p).ok())
        .is_some_and(|m| m.uid() == 0 && m.mode() & 0o4000 != 0 && m.mode() & 0o001 != 0);
    if helper_ok {
        return false;
    }
    let read = |p: &str| std::fs::read_to_string(p).ok().and_then(|s| s.trim().parse::<u64>().ok());
    read("/proc/sys/kernel/apparmor_restrict_unprivileged_userns") == Some(1)
        || read("/proc/sys/kernel/unprivileged_userns_clone") == Some(0)
        || read("/proc/sys/user/max_user_namespaces") == Some(0)
}

/// The app was called Pinboard (`io.github.luminoowo.pinboard`) before: its settings, sync address +
/// token and sync memory are copied once into the new config folder, so nothing has to be set up again.
fn take_over_old_settings(new: &Path) {
    let old = new.with_file_name("io.github.luminoowo.pinboard");
    if new.exists() || !old.is_dir() {
        return;
    }
    if std::fs::create_dir_all(new).is_err() {
        return;
    }
    if let Ok(dir) = std::fs::read_dir(&old) {
        for e in dir.flatten() {
            if e.path().is_file() {
                // fs::copy keeps the permissions (sync.json holds the token: only the user may read it).
                let _ = std::fs::copy(e.path(), new.join(e.file_name()));
            }
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(feature = "chromium")]
    let builder = builder.runtime(chromium_runtime());
    builder
        .plugin(tauri_plugin_opener::init())
        .register_uri_scheme_protocol("pinasset", |ctx, req| {
            let app = ctx.app_handle().state::<App>();
            asset_response(&app.store, &req.uri().to_string())
        })
        .register_uri_scheme_protocol("pinfile", |ctx, req| {
            let app = ctx.app_handle().state::<App>();
            pinned_file_response(&app.store, &app.video, &req)
        })
        .setup(|app| {
            // Desktop: the shared data folder (the same one `recolo` and the MCP server use).
            // Phones: the app's own folder.
            #[cfg(desktop)]
            let store = Store::open_default()?;
            #[cfg(mobile)]
            let store = Store::open(app.path().app_data_dir()?.join("recolo"))?;
            #[cfg(desktop)]
            watch::start(app.handle().clone(), store.root().to_path_buf());
            // Settings and the video cache are per computer (not in the shared, maybe synced, data folder).
            take_over_old_settings(&app.path().app_config_dir()?);
            let video = video::Video::new(app.path().app_config_dir()?, app.path().app_cache_dir()?.join("video"));
            video.cleanup();
            let sync = sync::Sync::start(app.handle().clone(), store.root(), &app.path().app_config_dir()?);
            app.manage(App { store, video, sync });
            #[cfg(all(target_os = "linux", feature = "chromium"))]
            glibpoll::install();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_boards,
            open_board,
            create_board,
            rename_board,
            delete_board,
            set_default_board,
            add_pin,
            make_sub_board,
            peek_boards,
            set_sub_of,
            link_preview,
            link_picture,
            update_pin,
            move_pins,
            set_parent,
            set_on,
            remove_pins,
            trash_restore,
            trash_purge,
            restore,
            put_back,
            get_settings,
            set_board_ai,
            set_ai,
            set_reminder,
            reminders,
            notify,
            get_location,
            set_location,
            set_settings,
            video_info,
            video_cached,
            video_convert,
            video_cache_clear,
            video_cache_open,
            connect,
            disconnect,
            fold,
            make_folder,
            import_image,
            add_paths,
            open_pin,
            reveal_pin,
            app_info,
            gif_frames,
            sync_status,
            sync_connect,
            sync_disconnect,
            server_admin,
            sync_now,
            pick_paths,
            import_local,
            upload_part,
            upload_done,
            save_copy,
            export_board,
            import_board,
            search,
            take_shared,
            open_video,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Recolo");
}

#[cfg(test)]
mod tests {
    #[test]
    fn decodes_asset_names() {
        assert_eq!(super::percent_decode("my%20board/sky%2D1.png"), "my board/sky-1.png");
        assert_eq!(super::percent_decode("50%"), "50%");
    }
}
