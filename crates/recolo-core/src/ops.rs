//! The board operations the app offers, shared by the desktop app (Tauri commands) and
//! `recolo-server` (its web page and sync API): the same code, so they behave the same.
//! `dispatch` runs one by name with JSON arguments (camelCase keys, as the frontend sends them).

use crate::{err, model::*, now_ms, store::{Peek, Store}, Error, Remind, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// What every change returns: the whole board after it, and the pin it made or changed.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Change {
    pub board: Board,
    pub pin: Option<Pin>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Move {
    pub id: String,
    pub x: f64,
    pub y: f64,
}

/// What a delete took away, for undo.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Removed {
    pub pins: Vec<Pin>,
    pub edges: Vec<Edge>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RemoveResult {
    pub board: Board,
    pub removed: Removed,
}

fn change(store: &Store, board: &str, f: impl FnOnce(&mut Board) -> Result<Option<String>>) -> Result<Change> {
    let (board, id) = store.update(board, f)?;
    let pin = id.and_then(|i| board.pin(&i).cloned());
    Ok(Change { board, pin })
}

/// Opens a board by id or name; none (or not found): the default one (made on first start).
pub fn open_board(store: &Store, board: Option<&str>) -> Result<Board> {
    let id = match store.resolve(board) {
        Ok(id) => id,
        Err(_) => store.resolve(None)?,
    };
    store.load(&id)
}

pub fn add_pin(store: &Store, board: &str, mut pin: NewPin, by: &str) -> Result<Change> {
    pin.by = Some(by.into());
    pin.inbox = false;
    change(store, board, |b| Ok(Some(b.add_pin(pin)?.id)))
}

/// A new board as a part of this one: a sub-board, and the pin that shows it.
pub fn make_sub_board(store: &Store, board: &str, name: &str, x: Option<f64>, y: Option<f64>, parent: Option<String>, by: &str) -> Result<Change> {
    store.load(board)?;
    let made = store.create(name)?;
    store.set_sub_of(&made.id, Some(board))?;
    add_pin(store, board, NewPin { kind: Some(Kind::Link), url: Some(format!("{BOARD_URL}{}", made.id)), x, y, parent, ..Default::default() }, by)
}

/// Boards in miniature, for the pins that show them; those that aren't here are left out.
pub fn peek_boards(store: &Store, ids: &[String]) -> Vec<Peek> {
    ids.iter().filter_map(|id| store.peek(id).ok()).collect()
}

pub fn update_pin(store: &Store, board: &str, id: &str, patch: PinPatch) -> Result<Change> {
    change(store, board, |b| Ok(Some(b.update_pin(id, patch)?.id)))
}

/// Moves several pins at once (a drag). Folders take their pins along.
pub fn move_pins(store: &Store, board: &str, moves: &[Move]) -> Result<Change> {
    change(store, board, |b| {
        for m in moves {
            // A subpin moved together with its card stays on it.
            if b.pin(&m.id).and_then(|p| p.on.as_ref()).is_some_and(|h| moves.iter().any(|o| &o.id == h)) {
                continue;
            }
            b.move_pin(&m.id, m.x, m.y)?;
        }
        Ok(None)
    })
}

pub fn set_parent(store: &Store, board: &str, id: &str, folder: Option<&str>) -> Result<Change> {
    change(store, board, |b| Ok(Some(b.set_parent(id, folder)?.id)))
}

/// Sticks a pin to another one as its subpin (`None`: takes it off).
pub fn set_on(store: &Store, board: &str, id: &str, host: Option<&str>) -> Result<Change> {
    change(store, board, |b| Ok(Some(b.set_on(id, host)?.id)))
}

/// What `transfer` did.
pub struct Transferred {
    pub from: Board,
    pub to: Board,
    /// Old id -> id on the other board.
    pub ids: std::collections::BTreeMap<String, String>,
}

/// Moves pins to another board, with what's in and on them, their files and the lines between them.
/// The originals go to the trash of their board. They're only taken away once they are on the other
/// board: when something goes wrong in between, a pin is there twice rather than lost.
/// `may`: a last check of the pins on their board (e.g. that an AI may change them).
pub fn move_to_board(store: &Store, from: &str, to: &str, ids: &[String], place: &Place, by: &str, may: impl Fn(&Board, &[String]) -> Result<()>) -> Result<Transferred> {
    if from == to {
        return err("the pins are on that board already");
    }
    let old = store.load(from)?;
    let all = old.with_contents(ids);
    may(&old, &all)?;
    let new_ids = hand_over(store, &old, to, &all, place, |_| {})?;
    let taken = store.update(from, |b| {
        // Changed meanwhile (by another device or the app)? Then the copies aren't right any more.
        if b.with_contents(ids) != all || all.iter().any(|i| b.pin(i) != old.pin(i)) {
            return err("the pins were changed just now, nothing was moved: try again");
        }
        may(b, &all)?;
        // What's inside first: then everything is in the trash as it was, and comes back that way.
        let order: Vec<String> = all.iter().rev().cloned().collect();
        b.trash_pins(&order, by)?;
        Ok(())
    });
    let (from, _) = match taken {
        Ok(b) => b,
        Err(e) => {
            store.update(to, |b| {
                for i in new_ids.values().filter(|i| b.pin(i).is_some()).cloned().collect::<Vec<_>>() {
                    b.remove_pin(&i)?;
                }
                Ok(())
            })?;
            return Err(e);
        }
    };
    Ok(Transferred { from, to: store.load(to)?, ids: new_ids })
}

/// Copies pins to another board (or the same one), with what's in and on them, their files and the
/// lines between them. `from` is the board as the one asking may see it. Reminders stay with the
/// originals, or they'd come twice.
pub fn copy_to_board(store: &Store, from: &Board, to: &str, ids: &[String], place: &Place, by: &str) -> Result<Transferred> {
    let now = now_ms();
    let ids = hand_over(store, from, to, &from.with_contents(ids), place, |p| {
        (p.by, p.ai, p.remind, p.created) = (Some(by.into()), AiRule::Open, None, now);
    })?;
    Ok(Transferred { from: from.clone(), to: store.load(to)?, ids })
}

fn hand_over(store: &Store, from: &Board, to: &str, all: &[String], place: &Place, change: impl Fn(&mut Pin)) -> Result<std::collections::BTreeMap<String, String>> {
    let mut pins: Vec<Pin> = from.pins.iter().filter(|p| all.contains(&p.id)).cloned().collect();
    if pins.is_empty() {
        return err("which pins?");
    }
    if let Some(p) = pins.iter().find(|p| p.board_ref() == Some(to)) {
        return err(format!("'{}' ({}) shows the board it would go to", p.label(), p.id));
    }
    store.load(to)?;
    for p in &mut pins {
        if let Some(a) = &p.asset {
            p.asset = match store.copy_asset(&from.id, to, a) {
                Ok(a) => Some(a),
                // Only the preview picture of a link: the link is what counts.
                Err(_) if p.kind == Kind::Link => None,
                Err(e) => return Err(e),
            };
        }
        change(p);
    }
    let edges: Vec<Edge> = from.edges.iter().filter(|e| all.contains(&e.from) && all.contains(&e.to)).cloned().collect();
    Ok(store.update(to, |b| b.take_in(pins, edges, place))?.1)
}

/// Removes pins into the board's trash (`by`: who, shown in the deletion history).
pub fn remove_pins(store: &Store, board: &str, ids: &[String], by: &str) -> Result<RemoveResult> {
    let (board, removed) = store.update(board, |b| {
        let (pins, edges) = b.trash_pins(ids, by)?;
        Ok(Removed { pins, edges })
    })?;
    Ok(RemoveResult { board, removed })
}

/// Puts a removal from the trash back on the board.
pub fn trash_restore(store: &Store, board: &str, entry: &str) -> Result<Change> {
    change(store, board, |b| {
        b.restore_trash(entry)?;
        Ok(None)
    })
}

/// Deletes trash entries for good (`None`: empties the trash).
pub fn trash_purge(store: &Store, board: &str, entries: Option<&[String]>) -> Result<Change> {
    change(store, board, |b| {
        b.purge_trash(entries);
        Ok(None)
    })
}

/// Undo / redo: puts these exact pins and lines back, drops the listed ids.
pub fn put_back(store: &Store, board: &str, pins: Vec<Pin>, drop_pins: &[String], edges: Vec<Edge>, drop_edges: &[String]) -> Result<Change> {
    change(store, board, |b| {
        b.put_back(pins, drop_pins, edges, drop_edges);
        Ok(None)
    })
}

/// Undo for remove_pins (older frontends).
pub fn restore(store: &Store, board: &str, removed: Removed) -> Result<Change> {
    change(store, board, |b| {
        b.put_back(removed.pins, &[], removed.edges, &[]);
        Ok(None)
    })
}

/// `arrow`: "to", "from", "both", "none"; not given: a line that's there keeps its arrow.
pub fn connect(store: &Store, board: &str, from: &str, to: &str, label: Option<String>, arrow: Option<&str>) -> Result<Change> {
    let arrow = arrow.map(Arrow::parse).transpose()?;
    change(store, board, |b| {
        b.connect(from, to, label)?;
        if let Some(a) = arrow {
            b.set_arrow(from, to, a)?;
        }
        Ok(None)
    })
}

pub fn disconnect(store: &Store, board: &str, edge: &str) -> Result<Change> {
    change(store, board, |b| {
        b.disconnect(edge, None)?;
        Ok(None)
    })
}

pub fn fold(store: &Store, board: &str, id: &str, folded: bool) -> Result<Change> {
    change(store, board, |b| Ok(Some(b.set_folded(id, folded)?.id)))
}

pub fn make_folder(store: &Store, board: &str, name: &str, ids: &[String], x: Option<f64>, y: Option<f64>, by: &str) -> Result<Change> {
    change(store, board, |b| {
        if ids.is_empty() {
            let f = b.add_pin(NewPin { kind: Some(Kind::Folder), title: name.into(), x, y, by: Some(by.into()), ..Default::default() })?;
            return Ok(Some(f.id));
        }
        Ok(Some(b.make_folder(name, ids, Some(by.into()))?.id))
    })
}

/// A pasted or picked picture (base64, or a data: URL) becomes an image pin.
#[allow(clippy::too_many_arguments)] // mirrors the app command
pub fn import_image(store: &Store, board: &str, name: &str, data: &str, x: Option<f64>, y: Option<f64>, parent: Option<String>, by: &str) -> Result<Change> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.split_once(',').map(|(_, d)| d).unwrap_or(data))
        .map_err(|e| Error(format!("picture data: {e}")))?;
    let asset = store.import_asset(board, name, &bytes)?;
    change(store, board, |b| Ok(Some(b.add_pin(NewPin { kind: Some(Kind::Image), asset: Some(asset), x, y, parent, by: Some(by.into()), ..Default::default() })?.id)))
}

/// A picture someone picked for a link (base64, or a data: URL).
pub fn link_picture(store: &Store, board: &str, id: &str, name: &str, data: &str) -> Result<Change> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.split_once(',').map(|(_, d)| d).unwrap_or(data))
        .map_err(|e| Error(format!("picture data: {e}")))?;
    if crate::store::picture_ext(&bytes).is_none() {
        return err(format!("{name} isn't a picture"));
    }
    if store.load(board)?.pin(id).map(|p| p.kind) != Some(Kind::Link) {
        return err("only links have a preview picture");
    }
    let asset = store.import_asset(board, name, &bytes)?;
    update_pin(store, board, id, PinPatch { asset: Some(asset), ..Default::default() })
}

/// A file's bytes copied into the board (an upload, a file shared from another app): a picture pin
/// for pictures, else a file pin that carries the file (it syncs along like pictures do).
#[allow(clippy::too_many_arguments)]
pub fn import_file(store: &Store, board: &str, name: &str, bytes: &[u8], x: Option<f64>, y: Option<f64>, parent: Option<String>, by: &str) -> Result<Change> {
    if bytes.is_empty() {
        return err(format!("{name} is empty"));
    }
    let asset = store.import_asset(board, name, bytes)?;
    pin_asset(store, board, name, asset, crate::store::picture_ext(bytes).is_some(), x, y, parent, by)
}

#[allow(clippy::too_many_arguments)]
fn pin_asset(store: &Store, board: &str, name: &str, asset: String, picture: bool, x: Option<f64>, y: Option<f64>, parent: Option<String>, by: &str) -> Result<Change> {
    let title = if picture { String::new() } else { Path::new(name).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() };
    let kind = if picture { Kind::Image } else { Kind::File };
    change(store, board, |b| Ok(Some(b.add_pin(NewPin { kind: Some(kind), asset: Some(asset), title, x, y, parent, by: Some(by.into()), ..Default::default() })?.id)))
}

/// Copies a file on this computer into the board (see `import_file`).
pub fn import_local(store: &Store, board: &str, path: &Path, x: Option<f64>, y: Option<f64>, parent: Option<String>, by: &str) -> Result<Change> {
    if path.is_dir() {
        return err(format!("{} is a folder: only files can be copied in", path.display()));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
    import_path(store, board, &name, path, false, x, y, parent, by)
}

/// `import_file` for a file on disk of any size (`take`: moved in, not copied: a finished upload).
#[allow(clippy::too_many_arguments)]
pub fn import_path(store: &Store, board: &str, name: &str, path: &Path, take: bool, x: Option<f64>, y: Option<f64>, parent: Option<String>, by: &str) -> Result<Change> {
    let picture = crate::store::picture_ext(&crate::store::file_head(path)?).is_some();
    let asset = store.import_asset_path(board, name, path, take)?;
    pin_asset(store, board, name, asset, picture, x, y, parent, by)
}

fn is_picture(path: &Path) -> bool {
    matches!(
        path.extension().map(|x| x.to_string_lossy().to_lowercase()).as_deref(),
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp")
    )
}

/// Files and folders dropped on the window (or typed in): pictures are copied in, the rest pinned by path.
pub fn add_paths(store: &Store, board: &str, paths: &[String], x: f64, y: f64, parent: Option<String>, by: &str) -> Result<Change> {
    let mut news = Vec::new();
    for (i, p) in paths.iter().enumerate() {
        let path = PathBuf::from(p.trim());
        if !path.exists() {
            return err(format!("{} doesn't exist", path.display()));
        }
        let (dx, dy) = (x + (i % 4) as f64 * 280.0, y + (i / 4) as f64 * 240.0);
        let base = NewPin { x: Some(dx), y: Some(dy), parent: parent.clone(), by: Some(by.into()), ..Default::default() };
        if path.is_dir() {
            news.push(NewPin { kind: Some(Kind::Dir), path: Some(path.to_string_lossy().into()), ..base });
        } else if is_picture(&path) {
            let asset = store.import_asset_file(board, &path)?;
            news.push(NewPin { kind: Some(Kind::Image), asset: Some(asset), ..base });
        } else {
            news.push(NewPin { kind: Some(Kind::File), path: Some(path.to_string_lossy().into()), ..base });
        }
    }
    change(store, board, |b| {
        let mut last = None;
        for n in news {
            last = Some(b.add_pin(n)?.id);
        }
        Ok(last)
    })
}

pub fn set_board_ai(store: &Store, board: &str, share: bool) -> Result<Change> {
    change(store, board, |b| {
        b.set_ai_share(share);
        Ok(None)
    })
}

pub fn set_reminder(store: &Store, board: &str, id: &str, remind: Option<Remind>) -> Result<Change> {
    change(store, board, |b| Ok(Some(b.set_reminder(id, remind)?.id)))
}

pub fn set_ai(store: &Store, board: &str, ids: &[String], rule: &str) -> Result<Change> {
    let rule = AiRule::parse(rule)?;
    change(store, board, |b| {
        for id in ids {
            b.set_ai(id, rule)?;
        }
        Ok(None)
    })
}

/// Who may run what through `dispatch`.
#[derive(Clone, Copy)]
pub struct Caller<'a> {
    /// Stored as the pin's `by`.
    pub by: &'a str,
    /// May pin files and folders by their path on this computer (the desktop app); a server must not
    /// read paths a browser sends it.
    pub local_files: bool,
}

fn s<'a>(a: &'a Value, k: &str) -> Result<&'a str> {
    a.get(k).and_then(Value::as_str).ok_or_else(|| Error(format!("'{k}' is missing")))
}

fn opt_s(a: &Value, k: &str) -> Option<String> {
    a.get(k).and_then(Value::as_str).map(String::from)
}

fn f(a: &Value, k: &str) -> Option<f64> {
    a.get(k).and_then(Value::as_f64)
}

fn de<T: serde::de::DeserializeOwned>(a: &Value, k: &str) -> Result<T> {
    serde_json::from_value(a.get(k).cloned().unwrap_or(Value::Null)).map_err(|e| Error(format!("'{k}': {e}")))
}

/// Runs one operation by name. `a` holds the arguments as the frontend sends them (camelCase).
pub fn dispatch(store: &Store, caller: Caller, cmd: &str, a: &Value) -> Result<Value> {
    let by = caller.by;
    let board = || s(a, "board");
    let out = |c: Change| Ok(serde_json::to_value(c)?);
    match cmd {
        "list_boards" => Ok(serde_json::to_value(store.list()?)?),
        "open_board" => Ok(serde_json::to_value(open_board(store, a.get("board").and_then(Value::as_str))?)?),
        "create_board" => Ok(serde_json::to_value(store.create(s(a, "name")?)?)?),
        "rename_board" => Ok(serde_json::to_value(store.rename(board()?, s(a, "name")?)?)?),
        "delete_board" => {
            store.delete(board()?)?;
            Ok(Value::Null)
        }
        "set_default_board" => {
            store.set_default(board()?)?;
            Ok(Value::Null)
        }
        "make_sub_board" => out(make_sub_board(store, board()?, s(a, "name")?, f(a, "x"), f(a, "y"), opt_s(a, "parent"), by)?),
        "peek_boards" => Ok(serde_json::to_value(peek_boards(store, &de::<Vec<String>>(a, "ids")?))?),
        "set_sub_of" => Ok(serde_json::to_value(store.set_sub_of(board()?, a.get("parent").and_then(Value::as_str))?)?),
        "add_pin" => out(add_pin(store, board()?, de(a, "pin")?, by)?),
        "update_pin" => out(update_pin(store, board()?, s(a, "id")?, de(a, "patch")?)?),
        "move_pins" => out(move_pins(store, board()?, &de::<Vec<Move>>(a, "moves")?)?),
        "set_parent" => out(set_parent(store, board()?, s(a, "id")?, a.get("folder").and_then(Value::as_str))?),
        "set_on" => out(set_on(store, board()?, s(a, "id")?, a.get("host").and_then(Value::as_str))?),
        "remove_pins" => Ok(serde_json::to_value(remove_pins(store, board()?, &de::<Vec<String>>(a, "ids")?, by)?)?),
        "trash_restore" => out(trash_restore(store, board()?, s(a, "entry")?)?),
        "trash_purge" => out(trash_purge(store, board()?, de::<Option<Vec<String>>>(a, "entries")?.as_deref())?),
        "put_back" => out(put_back(store, board()?, de(a, "pins")?, &de::<Vec<String>>(a, "dropPins")?, de(a, "edges")?, &de::<Vec<String>>(a, "dropEdges")?)?),
        "restore" => out(restore(store, board()?, de(a, "removed")?)?),
        "connect" => out(connect(store, board()?, s(a, "from")?, s(a, "to")?, opt_s(a, "label"), opt_s(a, "arrow").as_deref())?),
        "disconnect" => out(disconnect(store, board()?, s(a, "edge")?)?),
        "fold" => out(fold(store, board()?, s(a, "id")?, a.get("folded").and_then(Value::as_bool).unwrap_or(true))?),
        "make_folder" => out(make_folder(store, board()?, s(a, "name")?, &de::<Vec<String>>(a, "ids").unwrap_or_default(), f(a, "x"), f(a, "y"), by)?),
        "import_image" => out(import_image(store, board()?, s(a, "name")?, s(a, "data")?, f(a, "x"), f(a, "y"), opt_s(a, "parent"), by)?),
        "link_picture" => out(link_picture(store, board()?, s(a, "id")?, s(a, "name")?, s(a, "data")?)?),
        "add_paths" if caller.local_files => out(add_paths(store, board()?, &de::<Vec<String>>(a, "paths")?, f(a, "x").unwrap_or(0.0), f(a, "y").unwrap_or(0.0), opt_s(a, "parent"), by)?),
        "add_paths" => err("files and folders can only be pinned in the desktop app"),
        "set_reminder" => out(set_reminder(store, board()?, s(a, "id")?, de(a, "remind")?)?),
        "reminders" => Ok(serde_json::to_value(store.reminders()?)?),
        "search" => Ok(serde_json::to_value(store.search(s(a, "query")?, None)?)?),
        "set_board_ai" => out(set_board_ai(store, board()?, a.get("share").and_then(Value::as_bool).unwrap_or(false))?),
        "set_ai" => out(set_ai(store, board()?, &de::<Vec<String>>(a, "ids")?, s(a, "rule")?)?),
        _ => Err(Error(format!("unknown command '{cmd}'"))),
    }
}

/// The commands `dispatch` knows (for documentation and tests).
pub fn commands() -> Value {
    json!([
        "list_boards", "open_board", "create_board", "rename_board", "delete_board", "set_default_board", "make_sub_board", "peek_boards", "set_sub_of", "add_pin", "update_pin",
        "move_pins", "set_parent", "set_on", "remove_pins", "trash_restore", "trash_purge", "put_back", "restore", "connect", "disconnect", "fold", "make_folder",
        "import_image", "link_picture", "add_paths", "search", "set_board_ai", "set_ai", "set_reminder", "reminders"
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatch_runs_the_app_commands() {
        let d = tempfile::tempdir().unwrap();
        let st = Store::open(d.path()).unwrap();
        let web = Caller { by: "web", local_files: false };
        let b: Board = serde_json::from_value(dispatch(&st, web, "open_board", &json!({})).unwrap()).unwrap();
        let c: Change = serde_json::from_value(dispatch(&st, web, "add_pin", &json!({"board": b.id, "pin": {"kind": "note", "text": "hi", "x": 10, "y": 20}})).unwrap()).unwrap();
        let p = c.pin.unwrap();
        assert_eq!((p.text.as_str(), p.by.as_deref()), ("hi", Some("web")));
        dispatch(&st, web, "move_pins", &json!({"board": b.id, "moves": [{"id": p.id, "x": 300, "y": 40}]})).unwrap();
        let r: RemoveResult = serde_json::from_value(dispatch(&st, web, "remove_pins", &json!({"board": b.id, "ids": [p.id]})).unwrap()).unwrap();
        assert_eq!(r.removed.pins.len(), 1);
        dispatch(&st, web, "put_back", &json!({"board": b.id, "pins": r.removed.pins, "dropPins": [], "edges": [], "dropEdges": []})).unwrap();
        assert_eq!(st.load(&b.id).unwrap().pin(&p.id).unwrap().x, 300.0);
        assert!(dispatch(&st, web, "add_paths", &json!({"board": b.id, "paths": ["/etc/passwd"], "x": 0, "y": 0})).is_err(), "a server never reads paths it's sent");
        assert!(dispatch(&st, web, "nope", &json!({})).is_err());
    }
}
