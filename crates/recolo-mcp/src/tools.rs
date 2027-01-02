use recolo_core::{ops, AiRule, Arrow, Board, Kind, NewPin, Pin, PinPatch, Place, Remind, Repeat, Store};
use serde_json::{json, Map, Value};
use std::path::Path;

pub const INSTRUCTIONS: &str = "Recolo is the user's pinboard app (formerly called Pinboard): a virtual cork board for remembering \
projects and their key facts, planning, keeping track of things, and everyday life. When the user talks about their \
pinboard, cork board, boards, pins, Recolo or the \"From Claude\" tray, they mean this. \
Boards hold pins (notes, links, images, files, dirs) that can sit in folders and be connected with lines (strings). Read with list_boards / get_board / search_pins before changing things; get_picture shows an image pin's picture. \
Pins you add wait in the board's \"From Claude\" tray for the user to place, unless you pass x/y or a folder \
(or place_on_board: true); the same goes for pins you take to another board with move_to_board / copy_to_board. Refer to pins by id (p12) or by their title. Leave the user's layout alone unless asked. \
Only boards the user shared with AI are visible; pins marked read_only can be read but not changed, moved, removed \
or connected, and some pins may be hidden from you entirely. The user decides this in Recolo; don't try to work around it.";

/// Key under which a tool's answer carries a picture; `handle_as` turns it into MCP image content.
pub const IMAGE: &str = "_image";

fn s(desc: &str) -> Value {
    json!({"type": "string", "description": desc})
}
fn n(desc: &str) -> Value {
    json!({"type": "number", "description": desc})
}
fn b(desc: &str) -> Value {
    json!({"type": "boolean", "description": desc})
}

fn tool(name: &str, title: &str, desc: &str, props: Value, required: &[&str], read_only: bool) -> Value {
    let mut props = props;
    if let Some(m) = props.as_object_mut() {
        if !m.contains_key("board") && name != "list_boards" && name != "create_board" {
            m.insert("board".into(), s("Board name or id. Default: the user's default board."));
        }
    }
    json!({
        "name": name,
        "title": title,
        "description": desc,
        "inputSchema": {"type": "object", "properties": props, "required": required},
        "annotations": {"readOnlyHint": read_only, "destructiveHint": name == "unpin", "openWorldHint": false},
    })
}

pub fn list() -> Vec<Value> {
    list_as(true)
}

/// The tools; without `local_files` (on a server) the `recolo` tool has no `image_path`.
pub fn list_as(local_files: bool) -> Vec<Value> {
    let mut tools = list_all();
    if !local_files {
        for t in tools.iter_mut().filter(|t| t["name"] == "pin") {
            if let Some(p) = t["inputSchema"]["properties"].as_object_mut() {
                p.remove("image_path");
            }
            if let Some(d) = t["description"].as_str() {
                t["description"] = json!(d.replace("image (image_path on this computer, or url)", "image (url of a picture)"));
            }
        }
    }
    tools
}

const REMIND_AT: &str = "Reminds the user on their devices at this time: their local time, like 2027-01-31 08:00";

fn repeat() -> Value {
    json!({"type": "string", "enum": ["once", "daily", "weekdays", "weekly", "monthly", "yearly"], "description": "With remind_at: how often"})
}

/// The reminder in a call's arguments: not mentioned, taken away (""), or set.
fn reminder(a: &Value, now: Option<&Remind>) -> recolo_core::Result<Option<Option<Remind>>> {
    let every = arg(a, "repeat").map(Repeat::parse).transpose()?;
    Ok(match (arg(a, "remind_at"), now) {
        (Some(""), _) => Some(None),
        (Some(at), old) => Some(Some(Remind { at: at.into(), repeat: every.unwrap_or_default(), loud: old.is_some_and(|r| r.loud), clock: old.is_some_and(|r| r.clock), ..Default::default() }.checked()?)),
        (None, Some(old)) if every.is_some() => Some(Some(Remind { repeat: every.unwrap_or_default(), ..old.clone() })),
        _ => None,
    })
}

fn other_board(what: &str) -> Value {
    json!({
        "pins": {"type": "array", "items": {"type": "string"}, "minItems": 1, "description": format!("Ids or titles of the pins to {what}")},
        "board": s("Board the pins are on, name or id. Default: the user's default board."),
        "to_board": s("Board they go to, name or id"),
        "folder": s("Folder (id or title) on that board to put them in"),
        "x": n("Board x of their top left corner (with y)"),
        "y": n("Board y"),
        "place_on_board": b("Put them on the board at a free spot, arranged as they were, instead of the tray"),
    })
}

fn list_all() -> Vec<Value> {
    vec![
        tool("list_boards", "List boards", "All of the user's Recolo boards (their pinboard) with pin counts and how many of Claude's pins wait in each tray.", json!({}), &[], true),
        tool(
            "get_board",
            "Read a board",
            "Everything on a board: pins (id, kind, title, text, url, path, folder, folded, position) and lines. A link to recolo://board/<id> shows another board; read it with board: <id>.",
            json!({}),
            &[],
            true,
        ),
        tool(
            "search_pins",
            "Search pins",
            "Find pins whose title, text, url or path contain all the words. All boards unless board is given.",
            json!({"query": s("Words to look for")}),
            &["query"],
            true,
        ),
        tool(
            "get_picture",
            "Look at a picture",
            "Shows the picture of an image pin (large photos come scaled down).",
            json!({"pin": s("Pin id, title or file name")}),
            &["pin"],
            true,
        ),
        tool(
            "pin",
            "Pin something",
            "Add a pin. kind: note (text; '- [ ] x' lines become a checklist), link (url), image (image_path on this computer, or url), \
file (path), dir (path), folder (title). Lands in the 'From Claude' tray unless x/y, folder, subpin_of or place_on_board is given.",
            json!({
                "kind": {"type": "string", "enum": ["note", "link", "image", "file", "dir", "folder"]},
                "title": s("Title shown on the pin"),
                "text": s("Note text"),
                "url": s("Web address (link, or a picture on the web)"),
                "path": s("Absolute path of a file or folder on this computer"),
                "image_path": s("Absolute path of a picture to copy into the board"),
                "folder": s("Folder (id or title) to put it in"),
                "subpin_of": s("Pin (id or title) to stick it to: a small pin on that card, which moves and goes along with it"),
                "color": s("Pushpin colour: red, blue, green, yellow, purple, grey"),
                "x": n("Board x (with y: place it there)"),
                "y": n("Board y"),
                "place_on_board": b("Put it on the board at a free spot instead of the tray"),
                "remind_at": s(REMIND_AT),
                "repeat": repeat(),
            }),
            &["kind"],
            false,
        ),
        tool("unpin", "Unpin", "Remove a pin with its subpins and lines. A folder's pins stay on the board.", json!({"pin": s("Pin id or title")}), &["pin"], false),
        tool(
            "update_pin",
            "Change a pin",
            "Change title, text, url, path, colour or reminder. An empty string clears it.",
            json!({"pin": s("Pin id or title"), "title": s(""), "text": s(""), "url": s(""), "path": s(""), "color": s(""), "remind_at": s(REMIND_AT), "repeat": repeat()}),
            &["pin"],
            false,
        ),
        tool(
            "move_pin",
            "Move a pin",
            "Move to x/y, into a folder, out of its folder (out_of_folder), or onto another pin as its subpin (subpin_of; moving a subpin anywhere else takes it off). Folders and cards take what's in or on them along.",
            json!({"pin": s("Pin id or title"), "x": n(""), "y": n(""), "folder": s("Folder to put it in"), "out_of_folder": b("Take it out of its folder"), "subpin_of": s("Pin to stick it to")}),
            &["pin"],
            false,
        ),
        tool(
            "move_to_board",
            "Move pins to another board",
            "Move one or more pins to another board. What's in a folder or stuck to a card, pictures and files, reminders and the lines between the moved pins go along; lines to pins that stay behind are lost. \
The pins get new ids. They wait in the other board's 'From Claude' tray unless folder, x/y or place_on_board is given. The originals go to the trash of their board, where the user can restore them.",
            other_board("move"),
            &["pins", "to_board"],
            false,
        ),
        tool(
            "copy_to_board",
            "Copy pins to another board",
            "Copy one or more pins to another board; the originals stay as they are. What's in a folder or stuck to a card, pictures and files and the lines between the copied pins are copied too, reminders aren't. \
The copies wait in the other board's 'From Claude' tray unless folder, x/y or place_on_board is given.",
            other_board("copy"),
            &["pins", "to_board"],
            false,
        ),
        tool(
            "connect",
            "Connect pins",
            "Draw a line between two pins (label and arrow optional). Connecting again just updates the label and arrow.",
            json!({"from": s("Pin id or title"), "to": s("Pin id or title"), "label": s("Short label on the line"), "arrow": {"type": "string", "enum": ["to", "from", "both", "none"], "description": "Arrowheads: to = points at the 'to' pin (default: a plain string)"}}),
            &["from", "to"],
            false,
        ),
        tool("disconnect", "Disconnect pins", "Remove the line between two pins.", json!({"from": s(""), "to": s("")}), &["from", "to"], false),
        tool(
            "make_folder",
            "Make a folder",
            "Make a folder, around existing pins if given (it is drawn around them).",
            json!({"name": s("Folder name"), "pins": {"type": "array", "items": {"type": "string"}, "description": "Pin ids or titles to put in it"}}),
            &["name"],
            false,
        ),
        tool(
            "fold",
            "Fold or unfold",
            "Fold a folder into one card (folded: true) or spread its pins out again (folded: false).",
            json!({"folder": s("Folder id or title"), "folded": b("true to fold, false to unfold")}),
            &["folder", "folded"],
            false,
        ),
        tool("create_board", "New board", "Make a new board.", json!({"name": s("Board name")}), &["name"], false),
    ]
}

fn arg<'a>(a: &'a Value, k: &str) -> Option<&'a str> {
    a.get(k).and_then(Value::as_str)
}

fn num(a: &Value, k: &str) -> Option<f64> {
    a.get(k).and_then(Value::as_f64)
}

fn req<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> {
    arg(a, k).filter(|v| !v.trim().is_empty()).ok_or_else(|| format!("'{k}' is required"))
}

/// A pin as Claude sees it (no timestamps or sizes).
fn pin_json(b: &Board, p: &Pin) -> Value {
    let mut m = Map::new();
    m.insert("id".into(), json!(p.id));
    m.insert("kind".into(), json!(p.kind.name()));
    m.insert("label".into(), json!(p.label()));
    if !p.title.is_empty() {
        m.insert("title".into(), json!(p.title));
    }
    if !p.text.is_empty() {
        m.insert("text".into(), json!(p.text));
    }
    for (k, v) in [("url", &p.url), ("path", &p.path), ("image", &p.asset), ("color", &p.color), ("by", &p.by)] {
        if let Some(v) = v {
            m.insert(k.into(), json!(v));
        }
    }
    if let Some(r) = &p.remind {
        m.insert("reminder".into(), json!(r.describe()));
    }
    if let Some(f) = p.parent.as_deref().and_then(|f| b.pin(f)) {
        m.insert("folder".into(), json!(format!("{} ({})", f.label(), f.id)));
    }
    if let Some(h) = p.on.as_deref().and_then(|h| b.pin(h)) {
        m.insert("subpin_of".into(), json!(format!("{} ({})", h.label(), h.id)));
    }
    if p.kind == Kind::Folder {
        m.insert("folded".into(), json!(p.folded));
        m.insert("pins_inside".into(), json!(b.descendants(&p.id).len()));
    }
    if b.ai_rule(&p.id) == AiRule::ReadOnly {
        m.insert("read_only".into(), json!(true));
    }
    if b.in_tray(&p.id) {
        m.insert("in_tray".into(), json!(true));
    } else if p.on.is_none() {
        m.insert("x".into(), json!(p.x));
        m.insert("y".into(), json!(p.y));
    }
    Value::Object(m)
}

fn board_json(b: &Board) -> Value {
    let label = |id: &str| b.pin(id).map(|p| format!("{} ({id})", p.label())).unwrap_or_else(|| id.to_string());
    json!({
        "board": b.name,
        "id": b.id,
        "pins": b.pins.iter().map(|p| pin_json(b, p)).collect::<Vec<_>>(),
        "lines": b.edges.iter().map(|e| {
            let mut v = json!({"id": e.id, "from": label(&e.from), "to": label(&e.to)});
            if let Some(l) = &e.label { v["label"] = json!(l); }
            if !e.arrow.is_none() { v["arrow"] = json!(e.arrow); }
            v
        }).collect::<Vec<_>>(),
    })
}

// ---------- what AI may see and change (only the user sets this, in the app or with `recolo`) ----------
// A board must be shared with AI (Board::ai_share, off by default). On a shared board each pin is open,
// read-only or hidden (AiRule, folders pass it on); hidden pins don't exist for these tools.

/// `named`: what the board was asked for as (its real name isn't given away).
fn not_shared(named: Option<&str>) -> String {
    if let Some(named) = named {
        format!("The board '{}' isn't shared with AI assistants. The user can share it in Recolo (Boards panel, \"Share with AI\").", named)
    } else {
        "The user's default board isn't shared with AI assistants. Use list_boards for the shared ones, or ask the user to share a board in Recolo (Boards panel, \"Share with AI\").".into()
    }
}

/// The id of a board the user shared with AI (the default board when `r` is None).
fn shared(store: &Store, r: Option<&str>) -> Result<String, String> {
    // The store's own "no board" message lists every board; name only the shared ones here.
    let id = store.resolve(r).map_err(|_| {
        let names: Vec<String> = store.list().unwrap_or_default().into_iter().filter(|b| b.ai_share).map(|b| b.name).collect();
        let list = if names.is_empty() { "none yet".to_string() } else { names.join(", ") };
        format!("No shared board '{}'. Boards shared with AI assistants: {list}.", r.unwrap_or(""))
    })?;
    let b = store.load(&id).map_err(|x| x.to_string())?;
    if b.ai_share {
        Ok(id)
    } else {
        Err(not_shared(r))
    }
}

/// The board as AI sees it: hidden pins left out, and pins that show another board name it only if
/// that one is shared too (its id says its name, so that goes as well).
fn view(store: &Store, b: &Board) -> Board {
    let mut b = b.ai_view();
    for p in &mut b.pins {
        if let Some(id) = p.board_ref().map(String::from) {
            match store.load(&id).ok().filter(|o| o.ai_share) {
                Some(o) if p.title.is_empty() => p.title = o.name,
                Some(_) => {}
                None => {
                    p.url = None;
                    if p.title.is_empty() {
                        p.title = NOT_SHARED_BOARD.into();
                    }
                }
            }
        }
    }
    b
}

const NOT_SHARED_BOARD: &str = "(a board that isn't shared with AI)";

/// `pin_json` of a pin just changed, seen the same way.
fn pin_view(store: &Store, b: &Board, id: &str) -> Value {
    let v = view(store, b);
    v.pin(id).map(|p| pin_json(&v, p)).unwrap_or(Value::Null)
}

/// A pin by id or title, as AI sees the board (hidden pins aren't found).
fn find(b: &Board, r: &str) -> recolo_core::Result<String> {
    b.ai_view().find_id(r)
}

/// Errors unless AI may change this pin (and, for a folder, everything in it; for a card, its subpins).
fn writable(b: &Board, id: &str) -> recolo_core::Result<()> {
    let ro = |p: &str| b.ai_rule(p) != AiRule::Open;
    if ro(id) {
        let label = b.pin(id).map(|p| p.label()).unwrap_or_default();
        return Err(recolo_core::Error(format!("'{label}' is read-only for AI assistants (the user protected it)")));
    }
    if b.descendants(id).iter().any(|k| ro(k)) {
        let label = b.pin(id).map(|p| p.label()).unwrap_or_default();
        return Err(recolo_core::Error(format!("the folder '{label}' holds pins the user protected from AI changes")));
    }
    if b.subs(id).iter().any(|k| ro(k)) {
        let label = b.pin(id).map(|p| p.label()).unwrap_or_default();
        return Err(recolo_core::Error(format!("'{label}' has subpins the user protected from AI changes")));
    }
    Ok(())
}

/// The pin to stick a subpin to (the card, if a subpin was named); AI must be allowed to change it.
fn find_host(b: &Board, r: &str) -> recolo_core::Result<String> {
    let id = find(b, r)?;
    let host = b.pin(&id).and_then(|p| p.on.clone()).unwrap_or(id);
    writable(b, &host)?;
    Ok(host)
}

fn find_writable(b: &Board, r: &str) -> recolo_core::Result<String> {
    let id = find(b, r)?;
    writable(b, &id)?;
    Ok(id)
}

pub fn call(store: &Store, name: &str, a: &Value) -> Result<Value, String> {
    call_as(store, name, a, true)
}

/// `call`; without `local_files` (on a server) nothing is read from the disk (`image_path`).
pub fn call_as(store: &Store, name: &str, a: &Value, local_files: bool) -> Result<Value, String> {
    if !local_files && a.get("image_path").is_some_and(|v| !v.is_null()) {
        return Err("image_path isn't available here (this Recolo runs on a server): pin the picture's url instead, or add it in the app".into());
    }
    let e = |x: recolo_core::Error| x.to_string();
    let board = || shared(store, arg(a, "board"));
    match name {
        "list_boards" => {
            let boards: Vec<_> = store.list().map_err(e)?.into_iter().filter(|b| b.ai_share).collect();
            let known: std::collections::HashSet<String> = boards.iter().map(|b: &recolo_core::BoardSummary| b.id.clone()).collect();
            let boards: Vec<_> = boards.into_iter().map(|mut b| {
                b.sub_of = b.sub_of.filter(|p| known.contains(p));
                b
            }).collect();
            let mut v = json!({"boards": boards});
            if boards.is_empty() {
                v["note"] = json!("No boards are shared with AI assistants yet. The user can share boards in Recolo (Boards panel, \"Share with AI\"), or you can make a new one with create_board.");
            }
            Ok(v)
        }
        "get_board" => Ok(board_json(&view(store, &store.load(&board()?).map_err(e)?))),
        "search_pins" => {
            if let Some(r) = arg(a, "board") {
                shared(store, Some(r))?;
            }
            let found = store.search(req(a, "query")?, arg(a, "board")).map_err(e)?;
            // Only shared boards, only pins AI may see.
            let mut boards = std::collections::HashMap::<String, Option<Board>>::new();
            let found: Vec<_> = found
                .into_iter()
                .filter(|f| {
                    let b = boards.entry(f.board.clone()).or_insert_with(|| store.load(&f.board).ok().filter(|b| b.ai_share).map(|b| view(store, &b)));
                    // A board pin was found by its address: that names the board.
                    b.as_ref().and_then(|b| b.pin(&f.pin.id)).is_some_and(|p| p.board_ref().is_some() || f.pin.board_ref().is_none())
                })
                .collect();
            Ok(json!({"found": found.iter().map(|f| {
                let mut v = json!({"board": f.board_name, "board_id": f.board, "id": f.pin.id, "kind": f.pin.kind.name(), "label": f.pin.label()});
                if !f.pin.text.is_empty() { v["text"] = json!(f.pin.text); }
                if let Some(u) = f.pin.url.as_ref().or(f.pin.path.as_ref()) { v["target"] = json!(u); }
                v
            }).collect::<Vec<_>>()}))
        }
        "get_picture" => {
            let id = board()?;
            // Through ai_view: a hidden pin doesn't exist here, so its picture can't be asked for either.
            let b = view(store, &store.load(&id).map_err(e)?);
            let r = req(a, "pin")?;
            let p = match b.pins.iter().find(|p| p.asset.as_deref() == Some(r)) {
                Some(p) => p,
                None => b.find(r).map_err(e)?,
            };
            let Some(file) = p.asset.as_deref().filter(|_| matches!(p.kind, Kind::Image | Kind::Link)) else {
                return Err(match (&p.kind, &p.url) {
                    (Kind::Image, Some(u)) => format!("'{}' shows a picture from the web, Recolo has no copy of it: {u}", p.label()),
                    _ => format!("'{}' is a {}, not a picture", p.label(), p.kind.name()),
                });
            };
            let path = store.asset_path(&id, file).ok_or("the picture isn't here yet (it may still be syncing)")?;
            let pic = crate::picture::load(&path)?;
            let mut v = pin_json(&b, p);
            v["width"] = json!(pic.width);
            v["height"] = json!(pic.height);
            v[IMAGE] = json!({"type": "image", "data": pic.base64, "mimeType": pic.mime});
            Ok(v)
        }
        "pin" => {
            let id = board()?;
            let kind = Kind::parse(req(a, "kind")?).map_err(e)?;
            let mut new = NewPin {
                kind: Some(kind),
                title: arg(a, "title").unwrap_or("").into(),
                text: arg(a, "text").unwrap_or("").into(),
                url: arg(a, "url").map(String::from),
                path: arg(a, "path").map(String::from),
                color: arg(a, "color").map(String::from),
                parent: arg(a, "folder").map(String::from),
                on: arg(a, "subpin_of").map(String::from),
                x: num(a, "x"),
                y: num(a, "y"),
                by: Some("claude".into()),
                remind: reminder(a, None).map_err(e)?.flatten(),
                ..Default::default()
            };
            if kind == Kind::Link {
                if let Some(u) = &new.url {
                    if !u.contains("://") {
                        new.url = Some(format!("https://{u}"));
                    }
                }
            }
            if let Some(p) = &new.path {
                if !Path::new(p).is_absolute() {
                    return Err(format!("path must be absolute: {p}"));
                }
            }
            let place = a.get("place_on_board").and_then(Value::as_bool).unwrap_or(false);
            new.inbox = !place && new.on.is_none() && new.parent.is_none() && new.x.is_none();
            // Into a folder AI may change, checked before copying a picture in.
            if let Some(f) = &new.parent {
                let b = store.load(&id).map_err(e)?;
                new.parent = Some(find_writable(&b, f).map_err(e)?);
            }
            if let Some(h) = &new.on {
                let b = store.load(&id).map_err(e)?;
                new.on = Some(find_host(&b, h).map_err(e)?);
            }
            if let Some(img) = arg(a, "image_path") {
                new.asset = Some(store.import_asset_file(&id, Path::new(img)).map_err(e)?);
            }
            let (b, p) = store
                .update(&id, |b| {
                    if let Some(f) = &new.parent {
                        writable(b, f)?;
                    }
                    if let Some(h) = &new.on {
                        find_host(b, h)?;
                    }
                    b.add_pin(new)
                })
                .map_err(e)?;
            let mut v = pin_view(store, &b, &p.id);
            v["note"] = json!(if p.inbox {
                "Waiting in the board's 'From Claude' tray for the user to place."
            } else if b.in_tray(&p.id) {
                "Inside a folder that waits in the 'From Claude' tray; it comes along when the user places the folder."
            } else {
                "Placed on the board."
            });
            Ok(v)
        }
        "unpin" => {
            let pin = req(a, "pin")?.to_string();
            let (_, p) = store.update(&board()?, |b| {
                let id = find_writable(b, &pin)?;
                let p = b.pin(&id).cloned().ok_or_else(|| recolo_core::Error(format!("no pin '{id}'")))?;
                b.trash_pins(&[id], "claude")?;
                Ok(p)
            }).map_err(e)?;
            Ok(json!({"removed": p.id, "label": p.label()}))
        }
        "update_pin" => {
            let pin = req(a, "pin")?.to_string();
            let patch = PinPatch {
                title: arg(a, "title").map(String::from),
                text: arg(a, "text").map(String::from),
                url: arg(a, "url").map(String::from),
                path: arg(a, "path").map(String::from),
                color: arg(a, "color").map(String::from),
                ..Default::default()
            };
            let (b, p) = store.update(&board()?, |b| {
                let id = find_writable(b, &pin)?;
                if let Some(r) = reminder(a, b.pin(&id).and_then(|p| p.remind.as_ref()))? {
                    b.set_reminder(&id, r)?;
                }
                b.update_pin(&id, patch)
            }).map_err(e)?;
            Ok(pin_view(store, &b, &p.id))
        }
        "move_pin" => {
            let pin = req(a, "pin")?.to_string();
            let folder = arg(a, "folder").map(String::from);
            let host = arg(a, "subpin_of").map(String::from);
            let out = a.get("out_of_folder").and_then(Value::as_bool).unwrap_or(false);
            let (x, y) = (num(a, "x"), num(a, "y"));
            let (b, p) = store.update(&board()?, |b| {
                let id = find_writable(b, &pin)?;
                if out {
                    b.set_parent(&id, None)?;
                }
                if let Some(f) = &folder {
                    let f = find_writable(b, f)?;
                    b.set_parent(&id, Some(&f))?;
                }
                if let Some(h) = &host {
                    let h = find_host(b, h)?;
                    b.set_on(&id, Some(&h))?;
                    return Ok(b.pin(&id).cloned().expect("pin"));
                }
                if x.is_some() || y.is_some() {
                    let cur = b.pin(&id).cloned().expect("pin");
                    b.move_pin(&id, x.unwrap_or(cur.x), y.unwrap_or(cur.y))?;
                }
                Ok(b.pin(&id).cloned().expect("pin"))
            }).map_err(e)?;
            Ok(pin_view(store, &b, &p.id))
        }
        "move_to_board" | "copy_to_board" => {
            let moving = name == "move_to_board";
            let (from, to) = (board()?, shared(store, Some(req(a, "to_board")?))?);
            let refs: Vec<String> = match a.get("pins") {
                Some(Value::Array(v)) => v.iter().map(|r| r.as_str().map(String::from).ok_or("'pins' is a list of pin ids or titles")).collect::<Result<_, _>>()?,
                Some(Value::String(r)) => vec![r.clone()],
                _ => vec![],
            };
            if refs.is_empty() {
                return Err("'pins' is required".into());
            }
            // Only what AI sees: what's hidden in a folder isn't copied.
            let seen = store.load(&from).map_err(e)?.ai_view();
            let mut ids = Vec::new();
            for r in &refs {
                let id = seen.find_id(r).map_err(e)?;
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            let place = match (arg(a, "folder"), num(a, "x"), num(a, "y")) {
                (Some(f), ..) => Place::Folder(find_writable(&store.load(&to).map_err(e)?, f).map_err(e)?),
                (None, Some(x), Some(y)) => Place::At(x, y),
                (None, None, None) if a.get("place_on_board").and_then(Value::as_bool).unwrap_or(false) => Place::Free,
                (None, None, None) => Place::Tray,
                _ => return Err("x and y go together".into()),
            };
            let all = seen.with_contents(&ids);
            let done = if moving {
                ops::move_to_board(store, &from, &to, &ids, &place, "claude", |b, all| all.iter().try_for_each(|i| writable(b, i)))
            } else {
                ops::copy_to_board(store, &seen, &to, &ids, &place, "claude")
            }
            .map_err(e)?;
            if moving {
                // A sub-board whose pin moved belongs to the other board now (if AI may change it).
                for sub in all.iter().filter_map(|i| seen.pin(i)?.board_ref()) {
                    if store.load(sub).is_ok_and(|b| b.ai_share && b.sub_of.as_deref() == Some(from.as_str())) {
                        let _ = store.set_sub_of(sub, Some(&to));
                    }
                }
            }
            let v = view(store, &done.to);
            let pins: Vec<Value> = all.iter().filter_map(|i| {
                let p = v.pin(done.ids.get(i)?)?;
                let mut m = pin_json(&v, p);
                m["was"] = json!(i);
                Some(m)
            }).collect();
            let lost = seen.edges.iter().filter(|l| all.contains(&l.from) != all.contains(&l.to)).count();
            let reminders = !moving && all.iter().any(|i| seen.pin(i).is_some_and(|p| p.remind.is_some()));
            let mut out = json!({"board": done.to.name, "board_id": done.to.id, "pins": pins});
            let mut note = match &place {
                Place::Tray => "Waiting in that board's 'From Claude' tray for the user to place.".to_string(),
                Place::Folder(_) => "In the folder.".into(),
                _ => "Placed on the board.".into(),
            };
            if lost > 0 {
                note += &format!(" {lost} line(s) to pins that aren't among them {}.", if moving { "are gone" } else { "weren't copied" });
            }
            if reminders {
                note += " Reminders stay with the originals.";
            }
            if moving {
                note += " The originals are in the trash of their old board.";
            }
            out["note"] = json!(note);
            Ok(out)
        }
        "connect" => {
            let (from, to) = (req(a, "from")?.to_string(), req(a, "to")?.to_string());
            let label = arg(a, "label").map(String::from);
            let arrow = arg(a, "arrow").map(Arrow::parse).transpose().map_err(e)?;
            let (b, edge) = store.update(&board()?, |b| {
                let (f, t) = (find_writable(b, &from)?, find_writable(b, &to)?);
                let edge = b.connect(&f, &t, label)?;
                arrow.map_or(Ok(edge), |w| b.set_arrow(&f, &t, w))
            }).map_err(e)?;
            let l = |id: &str| b.pin(id).map(|p| p.label()).unwrap_or_default();
            Ok(json!({"line": edge.id, "from": l(&edge.from), "to": l(&edge.to), "label": edge.label, "arrow": edge.arrow}))
        }
        "disconnect" => {
            let (from, to) = (req(a, "from")?.to_string(), req(a, "to")?.to_string());
            let (_, edge) = store.update(&board()?, |b| {
                let (f, t) = (find_writable(b, &from)?, find_writable(b, &to)?);
                b.disconnect(&f, Some(&t))
            }).map_err(e)?;
            Ok(json!({"removed_line": edge.id}))
        }
        "make_folder" => {
            let name = req(a, "name")?.to_string();
            let pins: Vec<String> = a
                .get("pins")
                .and_then(Value::as_array)
                .map(|v| v.iter().filter_map(Value::as_str).map(String::from).collect())
                .unwrap_or_default();
            let (b, f) = store.update(&board()?, |b| {
                let ids = pins.iter().map(|r| find_writable(b, r)).collect::<recolo_core::Result<Vec<_>>>()?;
                b.make_folder(&name, &ids, Some("claude".into()))
            }).map_err(e)?;
            Ok(pin_view(store, &b, &f.id))
        }
        "fold" => {
            let folder = req(a, "folder")?.to_string();
            let folded = a.get("folded").and_then(Value::as_bool).ok_or("'folded' is required")?;
            let (b, f) = store.update(&board()?, |b| {
                let id = find_writable(b, &folder)?;
                b.set_folded(&id, folded)
            }).map_err(e)?;
            Ok(pin_view(store, &b, &f.id))
        }
        "create_board" => {
            // A board Claude makes is shared with AI from the start (the user can turn it off).
            let made = store.create(req(a, "name")?).map_err(e)?;
            let (b, _) = store.update(&made.id, |b| {
                b.set_ai_share(true);
                Ok(())
            }).map_err(e)?;
            Ok(json!({"id": b.id, "name": b.name, "note": "Shared with AI assistants (the user can change that in Recolo)."}))
        }
        _ => Err(format!("unknown tool '{name}'")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_into_a_folder_in_the_tray_wait_with_it() {
        let d = tempfile::tempdir().unwrap();
        let st = shared_store(&d);
        // What Claude did on claude.ai: a folder (goes to the tray), then notes into it.
        let f = call(&st, "pin", &json!({"kind": "folder", "title": "Sample ideas"})).unwrap();
        assert_eq!(f["in_tray"], json!(true));
        let fid = f["id"].as_str().unwrap().to_string();
        let n = call(&st, "pin", &json!({"kind": "note", "text": "inside", "folder": fid})).unwrap();
        assert_eq!(n["in_tray"], json!(true), "the note waits with its folder: {n}");
        assert!(n["note"].as_str().unwrap().contains("comes along"), "{n}");
        let id = st.resolve(None).unwrap();
        let mut b = st.load(&id).unwrap();
        let nid = n["id"].as_str().unwrap().to_string();
        // The user places the folder: the note comes along, inside it.
        b.move_pin(&fid, 1000.0, 800.0).unwrap();
        let (fp, np) = (b.pin(&fid).unwrap().clone(), b.pin(&nid).unwrap().clone());
        assert!(!b.in_tray(&nid));
        assert!(np.x >= fp.x && np.y >= fp.y && np.x < fp.x + fp.w && np.y < fp.y + fp.h.unwrap(), "inside the placed folder: {np:?} in {fp:?}");
    }

    #[test]
    fn a_pin_of_a_private_board_does_not_name_it() {
        let d = tempfile::tempdir().unwrap();
        let st = shared_store(&d);
        let main = st.resolve(None).unwrap();
        let pin = recolo_core::ops::make_sub_board(&st, &main, "Surprise party", None, None, None, "app").unwrap().pin.unwrap();
        let sub = pin.board_ref().unwrap().to_string();
        let all = |st: &Store| {
            let mut s = String::new();
            for (t, a) in [("list_boards", json!({})), ("get_board", json!({})), ("search_pins", json!({"query": "surprise"})), ("search_pins", json!({"query": "board"})), ("move_pin", json!({"pin": pin.id, "x": 5})), ("update_pin", json!({"pin": pin.id, "color": "red"}))] {
                s += &call(st, t, &a).map(|v| v.to_string()).unwrap_or_else(|e| e);
            }
            for a in ["surp", "surprise-party"] {
                s += &call(st, "get_board", &json!({"board": a})).unwrap_err().replace(a, "");
            }
            s.to_lowercase()
        };
        assert!(!all(&st).contains("surprise"), "{}", all(&st));
        st.update(&sub, |b| { b.set_ai_share(true); Ok(()) }).unwrap();
        let v = call(&st, "get_board", &json!({})).unwrap().to_string();
        assert!(v.contains("Surprise party") && v.contains(&format!("recolo://board/{sub}")), "{v}");
        assert!(call(&st, "list_boards", &json!({})).unwrap().to_string().contains("sub_of"));
        // The other way round: the sub-board is shared, the board around it isn't.
        st.update(&main, |b| { b.set_ai_share(false); Ok(()) }).unwrap();
        assert!(!call(&st, "list_boards", &json!({})).unwrap().to_string().contains(&main));
    }

    #[test]
    fn subpins_follow_their_cards_ai_rule() {
        let d = tempfile::tempdir().unwrap();
        let st = shared_store(&d);
        let id = st.resolve(None).unwrap();
        let card = call(&st, "pin", &json!({"kind": "note", "text": "card", "place_on_board": true})).unwrap()["id"].as_str().unwrap().to_string();
        let sub = call(&st, "pin", &json!({"kind": "note", "text": "small", "subpin_of": "card"})).unwrap();
        assert!(sub["subpin_of"].as_str().unwrap().contains(&card) && sub.get("in_tray").is_none(), "{sub}");
        let sub = sub["id"].as_str().unwrap().to_string();
        let off = call(&st, "move_pin", &json!({"pin": sub, "x": 900, "y": 900})).unwrap();
        assert!(off.get("subpin_of").is_none());
        assert!(call(&st, "move_pin", &json!({"pin": sub, "subpin_of": card})).unwrap()["subpin_of"].is_string());
        // A protected subpin: its card can't be removed or moved from under it.
        st.update(&id, |b| b.set_ai(&sub, AiRule::ReadOnly)).unwrap();
        assert!(call(&st, "unpin", &json!({"pin": card})).is_err());
        assert!(call(&st, "move_pin", &json!({"pin": card, "x": 5})).is_err());
        // A read-only card takes no subpins; a hidden one hides those it has.
        st.update(&id, |b| { b.set_ai(&sub, AiRule::Open)?; b.set_ai(&card, AiRule::ReadOnly) }).unwrap();
        for (t, a) in [("pin", json!({"kind": "note", "text": "x", "subpin_of": card})), ("pin", json!({"kind": "note", "text": "x", "subpin_of": sub})), ("update_pin", json!({"pin": sub, "text": "y"})), ("move_pin", json!({"pin": sub, "x": 1}))] {
            assert!(call(&st, t, &a).is_err(), "{t} {a}");
        }
        st.update(&id, |b| b.set_ai(&card, AiRule::Hidden)).unwrap();
        assert!(!call(&st, "get_board", &json!({})).unwrap().to_string().contains("small"));
        assert!(!call(&st, "search_pins", &json!({"query": "small"})).unwrap().to_string().contains("p2"));
        assert!(call(&st, "unpin", &json!({"pin": sub})).is_err());
    }

    #[test]
    fn claude_can_set_reminders() {
        let d = tempfile::tempdir().unwrap();
        let st = shared_store(&d);
        let v = call(&st, "pin", &json!({"kind": "note", "text": "bins out", "remind_at": "2027-1-31 7:30", "repeat": "weekly"})).unwrap();
        assert_eq!(v["reminder"], json!("2027-01-31 07:30, weekly"));
        let id = v["id"].clone();
        assert!(call(&st, "update_pin", &json!({"pin": id, "remind_at": "tomorrow"})).is_err());
        assert_eq!(call(&st, "update_pin", &json!({"pin": id, "repeat": "daily"})).unwrap()["reminder"], json!("2027-01-31 07:30, daily"));
        assert_eq!(call(&st, "update_pin", &json!({"pin": id, "title": "Bins"})).unwrap()["reminder"], json!("2027-01-31 07:30, daily"));
        assert!(call(&st, "update_pin", &json!({"pin": id, "remind_at": ""})).unwrap().get("reminder").is_none());
    }

    #[test]
    fn on_a_server_nothing_is_read_from_the_disk() {
        let d = tempfile::tempdir().unwrap();
        let st = shared_store(&d);
        let pin = list_as(false).into_iter().find(|t| t["name"] == "pin").unwrap();
        assert!(pin["inputSchema"]["properties"].get("image_path").is_none(), "no image_path offered on a server");
        assert!(list_as(true).iter().any(|t| t["name"] == "pin" && t["inputSchema"]["properties"].get("image_path").is_some()));
        let err = call_as(&st, "pin", &json!({"kind": "image", "image_path": "/etc/hostname"}), false).unwrap_err();
        assert!(err.contains("isn't available"), "{err}");
        assert!(call_as(&st, "pin", &json!({"kind": "note", "text": "hi"}), false).is_ok(), "everything else works");
    }

    /// The default board, shared with AI (as the user would in the app).
    fn shared_store(d: &tempfile::TempDir) -> Store {
        let st = Store::open(d.path()).unwrap();
        let id = st.resolve(None).unwrap();
        st.update(&id, |b| {
            b.set_ai_share(true);
            Ok(())
        })
        .unwrap();
        st
    }

    #[test]
    fn pins_go_to_another_board() {
        let d = tempfile::tempdir().unwrap();
        let st = shared_store(&d);
        let a = st.resolve(None).unwrap();
        let b = call(&st, "create_board", &json!({"name": "Garden"})).unwrap()["id"].as_str().unwrap().to_string();
        let asset = st.import_asset(&a, "plan.png", b"\x89PNG\r\n\x1a\nplan").unwrap();
        let note = |t: &str, x: f64, y: f64| NewPin { kind: Some(Kind::Note), text: t.into(), x: Some(x), y: Some(y), ..Default::default() };
        // A folder with a folder, a picture and a card with a subpin in it; lines inside and to a pin outside.
        let (_, ids) = st
            .update(&a, |b| {
                let card = b.add_pin(NewPin { color: Some("blue".into()), remind: Some(Remind { at: "2030-01-31 08:00".into(), ..Default::default() }), ..note("tomatoes", 500.0, 500.0) })?;
                let sub = b.add_pin(NewPin { on: Some(card.id.clone()), ..note("water daily", 0.0, 0.0) })?;
                let pic = b.add_pin(NewPin { kind: Some(Kind::Image), asset: Some(asset.clone()), x: Some(900.0), y: Some(500.0), ..Default::default() })?;
                let deep = b.make_folder("Deep", std::slice::from_ref(&pic.id), None)?;
                let f = b.make_folder("Beds", &[card.id.clone(), deep.id.clone()], None)?;
                let out = b.add_pin(note("outside", 3000.0, 0.0))?;
                b.connect(&card.id, &pic.id, Some("see".into()))?;
                b.set_arrow(&card.id, &pic.id, Arrow::To)?;
                b.connect(&card.id, &out.id, None)?;
                Ok([f.id, deep.id, pic.id, card.id, sub.id, out.id])
            })
            .unwrap();
        let before = st.load(&a).unwrap();
        // A copy: all of it is there, arranged the same way, the originals untouched.
        let v = call(&st, "copy_to_board", &json!({"pins": ["Beds"], "to_board": "Garden", "place_on_board": true})).unwrap();
        assert_eq!(st.load(&a).unwrap(), before, "a copy changes nothing");
        assert_eq!(v["pins"].as_array().unwrap().len(), 5, "{v}");
        let n = v["note"].as_str().unwrap();
        assert!(n.contains("1 line(s)") && n.contains("weren't copied") && n.contains("Reminders stay"), "{n}");
        let g = st.load(&b).unwrap();
        let new = |old: &str| g.pin(v["pins"].as_array().unwrap().iter().find(|p| p["was"] == old).unwrap()["id"].as_str().unwrap()).unwrap();
        let [f, deep, pic, card, sub] = [0, 1, 2, 3, 4].map(|i| new(&ids[i]));
        assert_eq!((&deep.parent, &pic.parent, &card.parent, &sub.parent, &sub.on), (&Some(f.id.clone()), &Some(deep.id.clone()), &Some(f.id.clone()), &Some(f.id.clone()), &Some(card.id.clone())));
        let old = |i: usize| before.pin(&ids[i]).unwrap();
        for (i, p) in [(1, deep), (2, pic), (3, card), (4, sub)] {
            assert_eq!((p.x - f.x, p.y - f.y, p.w, p.h), (old(i).x - old(0).x, old(i).y - old(0).y, old(i).w, old(i).h));
        }
        assert!(!g.in_tray(&f.id) && card.color.as_deref() == Some("blue") && card.by.as_deref() == Some("claude") && card.remind.is_none());
        assert_eq!(pic.asset.as_deref(), Some(asset.as_str()), "the file keeps its name");
        assert_eq!(std::fs::read(st.asset_path(&b, pic.asset.as_deref().unwrap()).unwrap()).unwrap(), b"\x89PNG\r\n\x1a\nplan");
        assert_eq!(g.edges.iter().map(|e| (&e.from, &e.to, e.label.as_deref(), e.arrow)).collect::<Vec<_>>(), [(&card.id, &pic.id, Some("see"), Arrow::To)]);
        // Moved: into a folder there, away here, and the reminder goes along.
        call(&st, "make_folder", &json!({"board": "Garden", "name": "2030"})).unwrap();
        let v = call(&st, "move_to_board", &json!({"pins": ["Beds"], "to_board": b, "folder": "2030"})).unwrap();
        assert!(v["note"].as_str().unwrap().contains("are gone"), "{v}");
        let (h, g) = (st.load(&a).unwrap(), st.load(&b).unwrap());
        assert_eq!(h.pins.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), [ids[5].as_str()]);
        assert!(h.edges.is_empty() && g.pins.len() == 11 && g.edges.len() == 2);
        let moved = g.pin(v["pins"].as_array().unwrap().iter().find(|p| p["was"] == ids[3].as_str()).unwrap()["id"].as_str().unwrap()).unwrap();
        assert!(moved.remind.is_some() && moved.created == old(3).created);
        let top = g.pin(v["pins"][0]["id"].as_str().unwrap()).unwrap();
        let home = g.pins.iter().find(|p| p.title == "2030").unwrap();
        assert!(top.parent.as_deref() == Some(home.id.as_str()) && home.w >= top.w + 32.0, "the folder makes room");
        // The user can get the originals back as they were.
        let t = h.trash.last().unwrap();
        assert_eq!((t.by.as_deref(), t.pins.len()), (Some("claude"), 5));
        let (back, _) = st.update(&a, |b| b.restore_trash(&t.id)).unwrap();
        for i in 0..5 {
            let (now, was) = (back.pin(&ids[i]).unwrap(), old(i));
            assert_eq!((&now.parent, &now.on, now.x, now.y, &now.text), (&was.parent, &was.on, was.x, was.y, &was.text));
        }
        assert_eq!(back.edges.len(), 2);
        // Several pins, from different places: to the tray, each waiting by itself.
        let v = call(&st, "move_to_board", &json!({"pins": ["outside", "water daily", "outside"], "to_board": "Garden"})).unwrap();
        assert!(v["pins"].as_array().unwrap().len() == 2 && v["pins"].as_array().unwrap().iter().all(|p| p["in_tray"] == true && p.get("subpin_of").is_none()), "{v}");
        // From the tray onto a board: not on top of each other. And at a spot.
        for t in ["one", "two"] {
            call(&st, "pin", &json!({"kind": "note", "text": t})).unwrap();
        }
        let v = call(&st, "copy_to_board", &json!({"pins": ["one", "two"], "to_board": "Garden", "place_on_board": true})).unwrap();
        let g = st.load(&b).unwrap();
        let r = |i: usize| g.pin(v["pins"][i]["id"].as_str().unwrap()).unwrap().rect();
        assert!(!r(0).overlaps(&r(1), 10.0), "{v}");
        let v = call(&st, "move_to_board", &json!({"pins": "one", "to_board": "Garden", "x": 4000, "y": -200})).unwrap();
        assert_eq!((&v["pins"][0]["x"], &v["pins"][0]["y"]), (&json!(4000.0), &json!(-200.0)));
        // A name that only looks like it has a fingerprint: both boards' files stay what they are.
        for (board, what) in [(&a, "ours"), (&b, "theirs")] {
            std::fs::create_dir_all(st.assets_dir(board)).unwrap();
            std::fs::write(st.assets_dir(board).join("trip-20240101.txt"), what).unwrap();
        }
        st.update(&a, |b| b.add_pin(NewPin { kind: Some(Kind::File), title: "trip".into(), asset: Some("trip-20240101.txt".into()), ..Default::default() })).unwrap();
        let v = call(&st, "copy_to_board", &json!({"pins": ["trip"], "to_board": "Garden"})).unwrap();
        let file = st.load(&b).unwrap().pin(v["pins"][0]["id"].as_str().unwrap()).unwrap().asset.clone().unwrap();
        assert_eq!(std::fs::read(st.asset_path(&b, &file).unwrap()).unwrap(), b"ours");
        assert_eq!(std::fs::read(st.asset_path(&b, "trip-20240101.txt").unwrap()).unwrap(), b"theirs");
        // On the same board a copy is a duplicate; moving there makes no sense.
        assert!(call(&st, "copy_to_board", &json!({"pins": ["two"], "to_board": a})).is_ok());
        for bad in [json!({"pins": ["tomatoes"], "to_board": a}), json!({"pins": [], "to_board": "Garden"}), json!({"pins": [7], "to_board": "Garden"}), json!({"pins": ["tomatoes"]}), json!({"pins": ["nothing like it"], "to_board": "Garden"}), json!({"pins": ["tomatoes"], "to_board": "Garden", "x": 5}), json!({"pins": ["tomatoes"], "to_board": "Garden", "folder": "nope"})] {
            let (x, y) = (st.load(&a).unwrap(), st.load(&b).unwrap());
            assert!(call(&st, "move_to_board", &bad).is_err(), "{bad}");
            assert!(st.load(&a).unwrap() == x && st.load(&b).unwrap() == y, "nothing changed: {bad}");
        }
    }

    #[test]
    fn going_to_another_board_keeps_to_the_ai_rules() {
        let d = tempfile::tempdir().unwrap();
        let st = shared_store(&d);
        let a = st.resolve(None).unwrap();
        let b = call(&st, "create_board", &json!({"name": "Garden"})).unwrap()["id"].as_str().unwrap().to_string();
        let private = st.create("Diary").unwrap().id;
        let (_, ids) = st
            .update(&a, |b| {
                let note = |t: &str| NewPin { kind: Some(Kind::Note), text: t.into(), x: Some(0.0), y: Some(0.0), ..Default::default() };
                let (open, ro, secret) = (b.add_pin(note("open idea"))?, b.add_pin(note("contract"))?, b.add_pin(note("bank hint"))?);
                let f = b.make_folder("Mixed", &[open.id.clone(), ro.id.clone(), secret.id.clone()], None)?;
                b.connect(&open.id, &secret.id, None)?;
                b.set_ai(&ro.id, AiRule::ReadOnly)?;
                b.set_ai(&secret.id, AiRule::Hidden)?;
                Ok([f.id, open.id, ro.id, secret.id])
            })
            .unwrap();
        let both = |st: &Store| (st.load(&a).unwrap(), st.load(&b).unwrap());
        let start = both(&st);
        // Protected pins stay, also inside a folder; hidden ones don't exist; neither does an unshared board.
        for p in ["contract", "Mixed", "bank hint", ids[3].as_str()] {
            let err = call(&st, "move_to_board", &json!({"pins": [p], "to_board": "Garden"})).unwrap_err();
            assert!(!err.contains("bank") || p == "bank hint", "{err}");
        }
        assert!(call(&st, "copy_to_board", &json!({"pins": [ids[3]], "to_board": "Garden"})).unwrap_err().contains("no pin"));
        for (from, to) in [(a.as_str(), "Diary"), (a.as_str(), private.as_str()), ("Diary", "Garden")] {
            for t in ["move_to_board", "copy_to_board"] {
                assert!(call(&st, t, &json!({"board": from, "pins": ["open idea"], "to_board": to})).is_err());
            }
        }
        assert!(both(&st) == start && st.load(&private).unwrap().pins.is_empty());
        // A copy of the folder leaves out what's hidden and doesn't mention it.
        let v = call(&st, "copy_to_board", &json!({"pins": ["Mixed"], "to_board": "Garden"})).unwrap();
        assert_eq!(v["pins"].as_array().unwrap().len(), 3, "{v}");
        assert!(!v.to_string().contains("bank") && !v["note"].as_str().unwrap().contains("line(s)"), "{v}");
        assert!(!serde_json::to_string(&st.load(&b).unwrap()).unwrap().contains("bank"));
        // Not into a folder the user protected.
        st.update(&b, |b| { let f = b.make_folder("Mine", &[], None)?; b.set_ai(&f.id, AiRule::ReadOnly) }).unwrap();
        assert!(call(&st, "move_to_board", &json!({"pins": ["open idea"], "to_board": "Garden", "folder": "Mine"})).unwrap_err().contains("read-only"));
        // A pin of an unshared board can go along, but still isn't named; a shared sub-board moves over.
        let secret = ops::make_sub_board(&st, &a, "Surprise party", None, None, None, "app").unwrap().pin.unwrap();
        let sub = ops::make_sub_board(&st, &a, "Tools", None, None, None, "app").unwrap().pin.unwrap();
        st.update(sub.board_ref().unwrap(), |b| { b.set_ai_share(true); Ok(()) }).unwrap();
        let v = call(&st, "move_to_board", &json!({"pins": [secret.id, sub.id], "to_board": "Garden"})).unwrap().to_string();
        assert!(!v.to_lowercase().contains("surprise") && v.contains("Tools"), "{v}");
        assert_eq!(st.load(sub.board_ref().unwrap()).unwrap().sub_of.as_deref(), Some(b.as_str()));
        assert_eq!(st.load(secret.board_ref().unwrap()).unwrap().sub_of.as_deref(), Some(a.as_str()), "AI doesn't change a board it may not see");
        // Not onto the board it shows.
        let moved = st.load(&b).unwrap().pins.iter().find(|p| p.board_ref() == sub.board_ref()).unwrap().id.clone();
        assert!(call(&st, "move_to_board", &json!({"board": "Garden", "pins": [moved], "to_board": sub.board_ref()})).unwrap_err().contains("shows the board"));
    }

    #[test]
    fn a_move_that_fails_half_way_loses_nothing() {
        let d = tempfile::tempdir().unwrap();
        let st = shared_store(&d);
        let (a, b) = (st.resolve(None).unwrap(), st.create("Garden").unwrap().id);
        let id = call(&st, "pin", &json!({"kind": "note", "text": "idea"})).unwrap()["id"].as_str().unwrap().to_string();
        // Someone edits the note while it's being moved (after the first look, before it's taken away).
        let first = std::cell::Cell::new(true);
        let r = ops::move_to_board(&st, &a, &b, std::slice::from_ref(&id), &Place::Tray, "claude", |_, _| {
            if first.replace(false) {
                st.update(&a, |b| b.update_pin(&id, PinPatch { text: Some("better idea".into()), ..Default::default() }))?;
            }
            Ok(())
        });
        assert!(r.err().unwrap().to_string().contains("try again"));
        assert_eq!(st.load(&a).unwrap().pin(&id).unwrap().text, "better idea");
        assert!(st.load(&b).unwrap().pins.is_empty(), "the copy is taken back");
        // A picture that isn't here yet: refused before anything changes.
        st.update(&a, |b| b.add_pin(NewPin { kind: Some(Kind::Image), title: "pic".into(), asset: Some("gone.png".into()), ..Default::default() })).unwrap();
        st.update(&b, |b| { b.set_ai_share(true); Ok(()) }).unwrap();
        let before = st.load(&a).unwrap();
        assert!(call(&st, "move_to_board", &json!({"pins": ["idea", "pic"], "to_board": "Garden"})).unwrap_err().contains("isn't here yet"));
        assert!(st.load(&a).unwrap() == before && st.load(&b).unwrap().pins.is_empty());
    }

    #[test]
    fn claude_flow() {
        let d = tempfile::tempdir().unwrap();
        let st = shared_store(&d);
        let r = call(&st, "pin", &json!({"kind": "note", "text": "- [ ] buy rack screws"})).unwrap();
        assert_eq!(r["in_tray"], json!(true));
        let r2 = call(&st, "pin", &json!({"kind": "link", "url": "wiki.archlinux.org/title/Wake-on-LAN", "title": "WoL", "place_on_board": true})).unwrap();
        assert_eq!(r2["url"], json!("https://wiki.archlinux.org/title/Wake-on-LAN"));
        assert!(r2.get("x").is_some());
        call(&st, "make_folder", &json!({"name": "Homelab", "pins": ["WoL"]})).unwrap();
        call(&st, "connect", &json!({"from": "WoL", "to": "rack screws", "label": "needs"})).unwrap();
        call(&st, "fold", &json!({"folder": "Homelab", "folded": true})).unwrap();
        let b = call(&st, "get_board", &json!({})).unwrap();
        assert_eq!(b["pins"].as_array().unwrap().len(), 3);
        assert_eq!(b["lines"].as_array().unwrap().len(), 1);
        assert!(call(&st, "unpin", &json!({"pin": "nothing like this"})).is_err());
        call(&st, "unpin", &json!({"pin": "WoL"})).unwrap();
        let list = call(&st, "list_boards", &json!({})).unwrap();
        assert_eq!(list["boards"][0]["inbox"], json!(1));
        assert!(call(&st, "pin", &json!({"kind": "file", "path": "relative.txt"})).is_err());
    }

    #[test]
    fn boards_are_private_until_shared() {
        let d = tempfile::tempdir().unwrap();
        let st = Store::open(d.path()).unwrap();
        let id = st.resolve(None).unwrap();
        st.update(&id, |b| b.add_pin(NewPin { kind: Some(Kind::Note), text: "tax number 123".into(), ..Default::default() }).map(|_| ())).unwrap();
        // Not shared: nothing is visible or changeable.
        assert_eq!(call(&st, "list_boards", &json!({})).unwrap()["boards"], json!([]));
        assert!(call(&st, "get_board", &json!({})).unwrap_err().contains("isn't shared"));
        assert!(call(&st, "get_board", &json!({"board": "Project ideas"})).unwrap_err().contains("isn't shared"));
        st.create("Secret plans").unwrap();
        let err = call(&st, "get_board", &json!({"board": "nonexistent"})).unwrap_err();
        assert!(!err.contains("Secret") && !err.contains("Project ideas"), "unshared board names don't leak: {err}");
        assert_eq!(call(&st, "search_pins", &json!({"query": "tax"})).unwrap()["found"], json!([]));
        assert!(call(&st, "pin", &json!({"kind": "note", "text": "x"})).is_err());
        // A board Claude makes itself is shared.
        call(&st, "create_board", &json!({"name": "Claude's ideas"})).unwrap();
        let list = call(&st, "list_boards", &json!({})).unwrap();
        assert_eq!(list["boards"].as_array().unwrap().len(), 1);
        call(&st, "pin", &json!({"board": "Claude's ideas", "kind": "note", "text": "hello", "place_on_board": true})).unwrap();
    }

    #[test]
    fn protected_and_hidden_pins() {
        let d = tempfile::tempdir().unwrap();
        let st = shared_store(&d);
        let id = st.resolve(None).unwrap();
        st.update(&id, |b| {
            let note = |t: &str| NewPin { kind: Some(Kind::Note), text: t.into(), x: Some(0.0), y: Some(0.0), ..Default::default() };
            let open = b.add_pin(note("open idea"))?;
            let ro = b.add_pin(note("signed contract"))?;
            let secret = b.add_pin(note("bank login hint"))?;
            let inside = b.add_pin(note("inside the private folder"))?;
            let f = b.make_folder("Private", std::slice::from_ref(&inside.id), None)?;
            b.set_ai(&ro.id, AiRule::ReadOnly)?;
            b.set_ai(&secret.id, AiRule::Hidden)?;
            b.set_ai(&f.id, AiRule::Hidden)?;
            b.connect(&open.id, &secret.id, None)?;
            Ok(())
        })
        .unwrap();
        let b = call(&st, "get_board", &json!({})).unwrap();
        let text = b.to_string();
        assert!(text.contains("open idea") && text.contains("signed contract"));
        assert!(!text.contains("bank login") && !text.contains("Private") && !text.contains("inside the private"), "hidden pins (and a hidden folder's pins) are left out");
        assert_eq!(b["lines"], json!([]), "strings to hidden pins are left out");
        assert!(text.contains("\"read_only\":true"));
        assert_eq!(call(&st, "search_pins", &json!({"query": "bank"})).unwrap()["found"], json!([]));
        assert_eq!(call(&st, "search_pins", &json!({"query": "inside"})).unwrap()["found"], json!([]));
        // Read-only: no changes, moves, removal or strings.
        for (tool, args) in [
            ("update_pin", json!({"pin": "signed contract", "text": "changed"})),
            ("unpin", json!({"pin": "signed contract"})),
            ("move_pin", json!({"pin": "signed contract", "x": 500})),
            ("connect", json!({"from": "open idea", "to": "signed contract"})),
            ("make_folder", json!({"name": "F", "pins": ["signed contract"]})),
        ] {
            let err = call(&st, tool, &args).unwrap_err();
            assert!(err.contains("read-only"), "{tool}: {err}");
        }
        // Hidden: as if it weren't there.
        let err = call(&st, "update_pin", &json!({"pin": "bank login hint", "text": "x"})).unwrap_err();
        assert!(err.contains("no pin"), "{err}");
        assert!(call(&st, "pin", &json!({"kind": "note", "text": "x", "folder": "Private"})).is_err());
        // The open pin still works.
        call(&st, "update_pin", &json!({"pin": "open idea", "text": "open idea, edited"})).unwrap();
        let after = st.load(&id).unwrap();
        assert!(after.pins.iter().any(|p| p.text == "signed contract"), "read-only pin unchanged");
    }

    #[test]
    fn pictures_can_be_looked_at_unless_hidden() {
        let d = tempfile::tempdir().unwrap();
        let st = shared_store(&d);
        let id = st.resolve(None).unwrap();
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(3000, 1500).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let asset = st.import_asset(&id, "holiday.png", &png).unwrap();
        let (_, p) = st.update(&id, |b| b.add_pin(NewPin { kind: Some(Kind::Image), asset: Some(asset.clone()), x: Some(0.0), y: Some(0.0), ..Default::default() })).unwrap();
        let ask = |pin: &str| crate::handle_as(&st, &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "get_picture", "arguments": {"pin": pin}}}), false).unwrap()["result"].clone();
        for r in [p.id.as_str(), asset.as_str()] {
            let v = ask(r);
            let img = &v["content"][1];
            assert_eq!(img["type"], json!("image"), "{v}");
            assert_eq!(v["structuredContent"]["width"], json!(3000));
            assert!(v["structuredContent"].get(IMAGE).is_none() && !v["content"][0]["text"].as_str().unwrap().contains(IMAGE), "the picture isn't repeated as text");
            use base64::Engine;
            let bytes = base64::engine::general_purpose::STANDARD.decode(img["data"].as_str().unwrap()).unwrap();
            let small = image::load_from_memory(&bytes).unwrap();
            assert_eq!((small.width(), small.height()), (1568, 784), "scaled down");
        }
        let note = call(&st, "pin", &json!({"kind": "note", "text": "just text"})).unwrap();
        assert!(call(&st, "get_picture", &json!({"pin": note["id"]})).unwrap_err().contains("not a picture"));
        // Hidden pins and unshared boards: nothing, by id or by file name.
        st.update(&id, |b| b.set_ai(&p.id, AiRule::Hidden).map(|_| ())).unwrap();
        for r in [p.id.as_str(), asset.as_str()] {
            assert_eq!(ask(r)["isError"], json!(true));
        }
        st.update(&id, |b| {
            b.set_ai(&p.id, AiRule::Open)?;
            b.set_ai_share(false);
            Ok(())
        })
        .unwrap();
        assert!(call(&st, "get_picture", &json!({"pin": p.id})).unwrap_err().contains("isn't shared"));
    }

    #[test]
    fn protocol() {
        let d = tempfile::tempdir().unwrap();
        let st = Store::open(d.path()).unwrap();
        let init = crate::handle(&st, &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}})).unwrap();
        assert_eq!(init["result"]["protocolVersion"], json!("2025-06-18"));
        assert!(crate::handle(&st, &json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
        let tools = crate::handle(&st, &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).unwrap();
        assert!(tools["result"]["tools"].as_array().unwrap().len() >= 10);
        let bad = crate::handle(&st, &json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "unpin", "arguments": {}}})).unwrap();
        assert_eq!(bad["result"]["isError"], json!(true));
    }
}
