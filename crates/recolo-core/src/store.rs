use crate::{err, model::*, now_ms, Error, Result};
use fs4::fs_std::FileExt;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// The data folder with all boards.
#[derive(Clone, Debug)]
pub struct Store {
    root: PathBuf,
}

/// A board in the board list.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BoardSummary {
    pub id: String,
    pub name: String,
    pub pins: usize,
    pub inbox: usize,
    pub updated: u64,
    pub default: bool,
    /// Shared with AI assistants (the MCP server).
    pub ai_share: bool,
    /// The board it's a sub-board of, as long as a pin there shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_of: Option<String>,
}

/// A board in miniature, as a board pin shows it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Peek {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_of: Option<String>,
    /// How many pins it has.
    pub pins: usize,
    /// Its cards, those in folded folders left out (at most [`PEEK_MAX`]).
    pub items: Vec<PeekItem>,
    /// Its strings, as pairs of indexes into `items`.
    pub lines: Vec<(usize, usize)>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PeekItem {
    pub kind: Kind,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folded: bool,
}

const PEEK_MAX: usize = 300;

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Config {
    default_board: Option<String>,
}

/// A pin found by [`Store::search`].
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Found {
    pub board: String,
    pub board_name: String,
    pub pin: Pin,
}

const BOARD_FILE: &str = "board.json";

/// `Project ideas` → `project-ideas`.
pub fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s = s.trim_end_matches('-').chars().take(48).collect::<String>();
    if s.is_empty() {
        "board".into()
    } else {
        s
    }
}

impl Store {
    /// `$RECOLO_DIR`, else the folder chosen in the app (`location_file`), else
    /// `<system data folder>/recolo`. The app, `recolo` and the MCP server all use this.
    pub fn default_root() -> Result<PathBuf> {
        if let Some(d) = crate::env_os("DIR") {
            return Ok(PathBuf::from(d));
        }
        if let Some(d) = Store::chosen_location() {
            return Ok(d);
        }
        Store::system_root()
    }

    /// `<system data folder>/recolo`, where boards live unless another folder was chosen. The app
    /// was called Pinboard before: an old `<data folder>/pinboard` is moved here the first time.
    pub fn system_root() -> Result<PathBuf> {
        let data = dirs::data_dir().ok_or_else(|| Error("no data folder on this system; set RECOLO_DIR".into()))?;
        let new = data.join("recolo");
        let old = data.join("pinboard");
        if !new.exists() && old.join("boards").is_dir() && fs::rename(&old, &new).is_err() {
            // Couldn't move it (e.g. another disk): keep using the old folder.
            return Ok(old);
        }
        Ok(new)
    }

    /// `<config folder>/recolo/location`: one line, the board folder chosen in the app.
    pub fn location_file() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("recolo").join("location"))
    }

    /// The board folder chosen in the app, if any (also from the old Pinboard config folder).
    pub fn chosen_location() -> Option<PathBuf> {
        let old = dirs::config_dir().map(|d| d.join("pinboard").join("location"));
        let text = Store::location_file().and_then(|f| fs::read_to_string(f).ok()).or_else(|| old.and_then(|f| fs::read_to_string(f).ok()))?;
        let line = text.lines().next()?.trim();
        (!line.is_empty()).then(|| PathBuf::from(line))
    }

    /// Chooses the board folder for the app, `recolo` and the MCP server (`None`: back to the system default).
    pub fn set_location(dir: Option<&Path>) -> Result<()> {
        let file = Store::location_file().ok_or_else(|| Error("no config folder on this system".into()))?;
        match dir {
            Some(d) => {
                if !d.is_absolute() {
                    return err("the board folder must be an absolute path");
                }
                fs::create_dir_all(d)?;
                write_atomic(&file, format!("{}\n", d.display()).as_bytes())
            }
            None => {
                if let Some(old) = dirs::config_dir().map(|d| d.join("pinboard").join("location")) {
                    let _ = fs::remove_file(old);
                }
                match fs::remove_file(&file) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e.into()),
                }
            }
        }
    }

    pub fn open_default() -> Result<Store> {
        Store::open(Store::default_root()?)
    }

    pub fn open(root: impl Into<PathBuf>) -> Result<Store> {
        let root = root.into();
        fs::create_dir_all(root.join("boards"))?;
        Ok(Store { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn board_dir(&self, id: &str) -> PathBuf {
        self.root.join("boards").join(id)
    }

    pub fn assets_dir(&self, id: &str) -> PathBuf {
        self.board_dir(id).join("assets")
    }

    pub fn check_id(id: &str) -> Result<()> {
        if id.is_empty() || id.contains(['/', '\\']) || id.starts_with('.') {
            return err(format!("bad board id '{id}'"));
        }
        Ok(())
    }

    fn config(&self) -> Config {
        fs::read(self.root.join("config.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save_config(&self, c: &Config) -> Result<()> {
        write_atomic(&self.root.join("config.json"), &serde_json::to_vec_pretty(c)?)
    }

    /// All boards, most recently changed first.
    pub fn list(&self) -> Result<Vec<BoardSummary>> {
        let def = self.config().default_board;
        let mut out = Vec::new();
        // Which boards show which others.
        let mut shown = std::collections::HashSet::new();
        for entry in fs::read_dir(self.root.join("boards"))? {
            let entry = entry?;
            let id = entry.file_name().to_string_lossy().to_string();
            if id.starts_with('.') || !entry.path().join(BOARD_FILE).exists() {
                continue;
            }
            if let Ok(b) = self.load(&id) {
                shown.extend(b.pins.iter().filter_map(Pin::board_ref).map(|r| (id.clone(), r.to_string())));
                out.push(BoardSummary {
                    default: def.as_deref() == Some(id.as_str()),
                    id,
                    name: b.name,
                    pins: b.pins.iter().filter(|p| !p.inbox).count(),
                    inbox: b.pins.iter().filter(|p| p.inbox).count(),
                    updated: b.updated,
                    ai_share: b.ai_share,
                    sub_of: b.sub_of,
                });
            }
        }
        // Its pin was removed: the board must stay reachable, so it's listed as one of its own.
        for b in &mut out {
            b.sub_of = b.sub_of.take().filter(|p| shown.contains(&(p.clone(), b.id.clone())));
        }
        out.sort_by(|a, b| b.updated.cmp(&a.updated).then(a.name.cmp(&b.name)));
        Ok(out)
    }

    /// A board in miniature.
    pub fn peek(&self, id: &str) -> Result<Peek> {
        let b = self.load(id)?;
        let mut pins = b.on_show();
        pins.truncate(PEEK_MAX);
        let at = |id: &str| pins.iter().position(|p| p.id == id);
        Ok(Peek {
            lines: b.edges.iter().filter_map(|e| Some((at(&e.from)?, at(&e.to)?))).collect(),
            items: pins
                .iter()
                .map(|p| {
                    let r = p.rect();
                    PeekItem { kind: p.kind, x: r.x, y: r.y, w: r.w, h: r.h, color: p.color.clone(), asset: p.asset.clone().filter(|_| p.kind != Kind::File), folded: p.folded }
                })
                .collect(),
            pins: b.pins.iter().filter(|p| !p.inbox).count(),
            id: b.id.clone(),
            name: b.name.clone(),
            sub_of: b.sub_of.clone(),
        })
    }

    /// Makes a board a sub-board of another one, or a board of its own (`None`).
    pub fn set_sub_of(&self, id: &str, parent: Option<&str>) -> Result<Board> {
        let mut up = parent.map(String::from);
        for _ in 0..64 {
            let Some(p) = up else { break };
            if p == id {
                return err("a board can't be inside itself");
            }
            up = self.load(&p)?.sub_of;
        }
        Ok(self.update(id, |b| {
            b.set_sub_of(parent);
            Ok(())
        })?
        .0)
    }

    pub fn load(&self, id: &str) -> Result<Board> {
        Self::check_id(id)?;
        let path = self.board_dir(id).join(BOARD_FILE);
        let bytes = fs::read(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error(format!("no board '{id}'"))
            } else {
                Error(format!("{}: {e}", path.display()))
            }
        })?;
        let mut b: Board = serde_json::from_slice(&bytes)?;
        b.id = id.to_string();
        b.repair();
        Ok(b)
    }

    /// Takes in a copy of a board from another device (syncing): merged into the board with the same
    /// id (`Board::merge`), or stored as a new board when there is none yet. Returns the result.
    pub fn sync_in(&self, incoming: &Board) -> Result<Board> {
        Ok(self.sync_in_changed(incoming)?.0)
    }

    /// `sync_in`, also telling whether the stored board changed. When the merge changes nothing,
    /// nothing is written (no new `rev` / `updated`), so syncing an unchanged board twice is quiet.
    pub fn sync_in_changed(&self, incoming: &Board) -> Result<(Board, bool)> {
        Self::check_id(&incoming.id)?;
        let dir = self.board_dir(&incoming.id);
        // Creating the folder decides who is first when two devices send the same new board at once.
        if fs::create_dir(&dir).is_ok() {
            let mut b = incoming.clone();
            b.rev = b.rev.max(1);
            b.repair();
            fs::create_dir_all(dir.join("assets"))?;
            write_atomic(&dir.join(BOARD_FILE), &serde_json::to_vec_pretty(&b)?)?;
            return Ok((b, true));
        }
        // The folder may exist while its board.json is still being written by the other side.
        for _ in 0..50 {
            if dir.join(BOARD_FILE).exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let lock = fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(".lock"))?;
        lock.lock_exclusive()?;
        let result = (|| {
            let mut board = self.load(&incoming.id)?;
            let before = board.content_key();
            board.merge(incoming);
            board.repair();
            if board.content_key() == before {
                return Ok((board, false));
            }
            board.rev += 1;
            board.updated = now_ms();
            write_atomic(&dir.join(BOARD_FILE), &serde_json::to_vec_pretty(&board)?)?;
            Ok((board, true))
        })();
        let _ = FileExt::unlock(&lock);
        result
    }

    /// Makes a new board (the id comes from the name, made unique).
    pub fn create(&self, name: &str) -> Result<Board> {
        let name = name.trim();
        if name.is_empty() {
            return err("a board needs a name");
        }
        let base = slug(name);
        let mut id = base.clone();
        let mut n = 2;
        while self.board_dir(&id).exists() {
            id = format!("{base}-{n}");
            n += 1;
        }
        fs::create_dir_all(self.assets_dir(&id))?;
        let board = Board::new(&id, name);
        write_atomic(&self.board_dir(&id).join(BOARD_FILE), &serde_json::to_vec_pretty(&board)?)?;
        if self.config().default_board.is_none() {
            self.set_default(&id)?;
        }
        Ok(board)
    }

    pub fn set_default(&self, id: &str) -> Result<()> {
        Self::check_id(id)?;
        let mut c = self.config();
        c.default_board = Some(id.to_string());
        self.save_config(&c)
    }

    /// Finds a board by id or name (`None`: the default board; makes "Project ideas" if there are none).
    pub fn resolve(&self, reference: Option<&str>) -> Result<String> {
        let boards = self.list()?;
        match reference.map(str::trim).filter(|r| !r.is_empty()) {
            Some(r) => {
                if let Some(b) = boards.iter().find(|b| b.id == r) {
                    return Ok(b.id.clone());
                }
                let low = r.to_lowercase();
                let hits: Vec<&BoardSummary> = boards
                    .iter()
                    .filter(|b| b.name.to_lowercase() == low || b.id == slug(r))
                    .collect();
                if hits.len() == 1 {
                    return Ok(hits[0].id.clone());
                }
                let part: Vec<&BoardSummary> =
                    boards.iter().filter(|b| b.name.to_lowercase().contains(&low)).collect();
                match part.len() {
                    1 => Ok(part[0].id.clone()),
                    0 => err(format!("no board '{r}' (boards: {})", names(&boards))),
                    _ => err(format!("'{r}' matches several boards: {}", names(&part.into_iter().cloned().collect::<Vec<_>>()))),
                }
            }
            None => {
                if let Some(d) = self.config().default_board {
                    if boards.iter().any(|b| b.id == d) {
                        return Ok(d);
                    }
                }
                match boards.first() {
                    Some(b) => Ok(b.id.clone()),
                    None => Ok(self.create("Project ideas")?.id),
                }
            }
        }
    }

    /// Loads, changes and saves a board under a lock. Saves only if `f` succeeds.
    pub fn update<T>(&self, id: &str, f: impl FnOnce(&mut Board) -> Result<T>) -> Result<(Board, T)> {
        Self::check_id(id)?;
        let dir = self.board_dir(id);
        if !dir.join(BOARD_FILE).exists() {
            return err(format!("no board '{id}'"));
        }
        let lock = fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(".lock"))?;
        lock.lock_exclusive()?;
        let result = (|| {
            let mut board = self.load(id)?;
            let out = f(&mut board)?;
            board.rev += 1;
            board.updated = now_ms();
            write_atomic(&dir.join(BOARD_FILE), &serde_json::to_vec_pretty(&board)?)?;
            Ok((board, out))
        })();
        let _ = FileExt::unlock(&lock);
        result
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<Board> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return err("a board needs a name");
        }
        Ok(self.update(id, |b| {
            b.set_name(&name);
            Ok(())
        })?
        .0)
    }

    /// Moves a board to `<data>/trash/` (not deleted for good).
    pub fn delete(&self, id: &str) -> Result<()> {
        Self::check_id(id)?;
        let dir = self.board_dir(id);
        if !dir.exists() {
            return err(format!("no board '{id}'"));
        }
        let trash = self.root.join("trash");
        fs::create_dir_all(&trash)?;
        fs::rename(&dir, trash.join(format!("{id}-{}", now_ms())))?;
        let mut c = self.config();
        if c.default_board.as_deref() == Some(id) {
            c.default_board = None;
            self.save_config(&c)?;
        }
        Ok(())
    }

    /// Copies a picture into the board's assets and returns its file name.
    pub fn import_asset(&self, id: &str, name_hint: &str, bytes: &[u8]) -> Result<String> {
        Self::check_id(id)?;
        if bytes.is_empty() {
            return err("the picture is empty");
        }
        let dir = self.assets_dir(id);
        fs::create_dir_all(&dir)?;
        let name = asset_name(name_hint, bytes, &fingerprint(bytes));
        if !dir.join(&name).exists() {
            write_atomic(&dir.join(&name), bytes)?;
        }
        Ok(name)
    }

    /// Reads a picture file from disk into the board's assets.
    pub fn import_asset_file(&self, id: &str, path: &Path) -> Result<String> {
        if picture_ext(&file_head(path)?).is_none() {
            return err(format!("{} isn't a picture (png, jpg, gif, webp, svg, bmp)", path.display()));
        }
        self.import_asset_path(id, &path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), path, false)
    }

    /// `import_asset` for a file on disk of any size: it is never read into memory as a whole.
    /// `take`: the file is ours to move (a finished upload), not to copy.
    pub fn import_asset_path(&self, id: &str, name_hint: &str, path: &Path, take: bool) -> Result<String> {
        Self::check_id(id)?;
        let at = |e: std::io::Error| Error(format!("{}: {e}", path.display()));
        let head = file_head(path)?;
        if head.is_empty() {
            return err(format!("{name_hint} is empty"));
        }
        let name = asset_name(name_hint, &head, &fingerprint_file(path).map_err(at)?);
        let dir = self.assets_dir(id);
        fs::create_dir_all(&dir)?;
        let target = dir.join(&name);
        if !target.exists() {
            // Moved in one step when possible; copied beside it first otherwise (another disk).
            if !(take && fs::rename(path, &target).is_ok()) {
                let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
                fs::copy(path, &tmp).and_then(|_| fs::rename(&tmp, &target)).map_err(|e| {
                    let _ = fs::remove_file(&tmp);
                    at(e)
                })?;
            }
        }
        if take {
            let _ = fs::remove_file(path);
        }
        Ok(name)
    }

    /// Copies a picture or file of one board into another one's assets; returns its name there.
    pub fn copy_asset(&self, from: &str, to: &str, file: &str) -> Result<String> {
        let path = self.asset_path(from, file).ok_or_else(|| Error(format!("the file '{file}' isn't here yet (it may still be syncing)")))?;
        let print = fingerprint_file(&path).map_err(|e| Error(format!("{}: {e}", path.display())))?;
        if name_fingerprint(file) != Some(print.as_str()) {
            return self.import_asset_path(to, file, &path, false);
        }
        // Its name holds the fingerprint of the content (same name, same file), so it stays.
        if self.asset_path(to, file).is_none() {
            let dir = self.assets_dir(to);
            fs::create_dir_all(&dir)?;
            let tmp = dir.join(format!(".{file}.{}.tmp", std::process::id()));
            if let Err(e) = fs::copy(&path, &tmp).and_then(|_| fs::rename(&tmp, dir.join(file))) {
                let _ = fs::remove_file(&tmp);
                return Err(Error(format!("{file}: {e}")));
            }
        }
        Ok(file.into())
    }

    /// Path of a file in a board's assets (a picture or an uploaded file), if it's there.
    pub fn asset_path(&self, id: &str, file: &str) -> Option<PathBuf> {
        if Self::check_id(id).is_err() || file.is_empty() || file.starts_with('.') || file.contains(['/', '\\']) {
            return None;
        }
        let p = self.assets_dir(id).join(file);
        p.is_file().then_some(p)
    }

    /// All pins with a reminder or alarm, on every board.
    pub fn reminders(&self) -> Result<Vec<Found>> {
        let mut out = Vec::new();
        for id in self.list()?.into_iter().map(|b| b.id) {
            let b = self.load(&id)?;
            out.extend(b.pins.iter().filter(|p| p.remind.is_some()).map(|p| Found { board: b.id.clone(), board_name: b.name.clone(), pin: p.clone() }));
        }
        Ok(out)
    }

    /// Pins whose title, text, url or path contain the words (all of them), across boards or in one.
    pub fn search(&self, query: &str, board: Option<&str>) -> Result<Vec<Found>> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let ids: Vec<String> = match board {
            Some(b) => vec![self.resolve(Some(b))?],
            None => self.list()?.into_iter().map(|b| b.id).collect(),
        };
        let mut out = Vec::new();
        for id in ids {
            let b = self.load(&id)?;
            for p in &b.pins {
                let hay = format!(
                    "{} {} {} {} {}",
                    p.title,
                    p.text,
                    p.url.as_deref().unwrap_or(""),
                    p.path.as_deref().unwrap_or(""),
                    p.asset.as_deref().unwrap_or("")
                )
                .to_lowercase();
                if words.iter().all(|w| hay.contains(w)) {
                    out.push(Found { board: b.id.clone(), board_name: b.name.clone(), pin: p.clone() });
                }
            }
        }
        Ok(out)
    }
}

fn names(b: &[BoardSummary]) -> String {
    if b.is_empty() {
        return "none yet".into();
    }
    b.iter().map(|b| b.name.as_str()).collect::<Vec<_>>().join(", ")
}

/// The picture type from its first bytes.
/// How many frames a GIF holds (counting stops at 2: enough to know it moves). `None`: not a GIF.
pub fn gif_frames(b: &[u8]) -> Option<u32> {
    if b.len() < 13 || &b[..3] != b"GIF" {
        return None;
    }
    let table = |packed: u8| if packed & 0x80 != 0 { 3 * (1usize << ((packed & 7) + 1)) } else { 0 };
    let mut i = 13 + table(b[10]);
    let skip_blocks = |i: &mut usize| {
        while *i < b.len() && b[*i] != 0 {
            *i += b[*i] as usize + 1;
        }
        *i += 1;
    };
    let mut frames = 0;
    while i < b.len() {
        let t = b[i];
        i += 1;
        match t {
            0x3b => break,
            0x21 => {
                i += 1;
                skip_blocks(&mut i);
            }
            0x2c => {
                frames += 1;
                if frames > 1 {
                    return Some(frames);
                }
                let packed = *b.get(i + 8)?;
                i += 9 + table(packed) + 1;
                skip_blocks(&mut i);
            }
            _ => break,
        }
    }
    Some(frames)
}

pub fn picture_ext(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if b.starts_with(b"GIF8") {
        Some("gif")
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("webp")
    } else if b.starts_with(b"BM") {
        Some("bmp")
    } else {
        let head = String::from_utf8_lossy(&b[..b.len().min(512)]).to_lowercase();
        if head.contains("<svg") {
            Some("svg")
        } else {
            None
        }
    }
}

/// Writes through a temporary file and renames, so readers never see half a file.
/// 8 hex characters of FNV-1a over the bytes (names, not security).
/// The fingerprint in a picture name, if it has one (`cat-1a2b3c4d.png` → `1a2b3c4d`).
pub fn name_fingerprint(name: &str) -> Option<&str> {
    let stem = name.rsplit_once('.')?.0;
    let fp = stem.rsplit_once('-')?.1;
    (fp.len() == 8 && fp.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())).then_some(fp)
}

/// The name a file gets in a board's assets. It carries a fingerprint of the content: two devices
/// adding different pictures called "photo.png" can't clash when they sync, and the same picture
/// twice is stored once. `head`: the start of the file (its type).
pub(crate) fn asset_name(name_hint: &str, head: &[u8], fingerprint: &str) -> String {
    // Pictures get their real type's extension; other files keep theirs (only letters and digits).
    let ext = picture_ext(head)
        .map(str::to_string)
        .or_else(|| {
            Path::new(name_hint)
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .filter(|e| !e.is_empty() && e.len() <= 10 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        })
        .unwrap_or_else(|| "bin".into());
    let stem = Path::new(name_hint)
        .file_stem()
        .map(|s| slug(&s.to_string_lossy()))
        .filter(|s| !s.is_empty() && s != "board")
        .unwrap_or_else(|| if picture_ext(head).is_some() { "picture".into() } else { "file".into() });
    format!("{stem}-{fingerprint}.{ext}")
}

/// The first bytes of a file (enough for `picture_ext`).
pub fn file_head(path: &Path) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut head = Vec::new();
    fs::File::open(path).and_then(|f| f.take(512).read_to_end(&mut head)).map_err(|e| Error(format!("{}: {e}", path.display())))?;
    Ok(head)
}

const FNV_START: u64 = 0xcbf29ce484222325;

fn fnv(mut h: u64, bytes: &[u8]) -> u64 {
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn fold_fnv(h: u64) -> String {
    format!("{:08x}", (h >> 32) as u32 ^ h as u32)
}

/// The 8-hex-digit content fingerprint that picture names carry (`<stem>-<fingerprint>.<ext>`).
pub fn fingerprint(bytes: &[u8]) -> String {
    fold_fnv(fnv(FNV_START, bytes))
}

/// `fingerprint` of a file, read piece by piece.
pub fn fingerprint_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut f = fs::File::open(path)?;
    let mut buf = vec![0; 1 << 20];
    let mut h = FNV_START;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(fold_fnv(h));
        }
        h = fnv(h, &buf[..n]);
    }
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or_else(|| Error("bad path".into()))?;
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(
        ".{}.{}.tmp",
        path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        std::process::id()
    ));
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        Error(format!("{}: {e}", path.display()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, Store) {
        let d = tempfile::tempdir().unwrap();
        let s = Store::open(d.path()).unwrap();
        (d, s)
    }

    fn note(t: &str) -> NewPin {
        NewPin { kind: Some(Kind::Note), text: t.into(), ..Default::default() }
    }

    #[test]
    fn trash_keeps_removals_and_restores_them() {
        let mut b = Board::new("t", "T");
        let a = b.add_pin(note("alpha")).unwrap();
        let c = b.add_pin(note("gamma")).unwrap();
        let f = b.make_folder("box", &[c.id.clone()], None).unwrap();
        b.connect(&a.id, &f.id, Some("tie".into())).unwrap();
        // Remove the note and the folder in one go: one trash entry, the folder's note stays out.
        b.trash_pins(&[a.id.clone(), f.id.clone()], "app").unwrap();
        assert_eq!(b.trash.len(), 1);
        let t = b.trash[0].clone();
        assert_eq!((t.pins.len(), t.edges.len(), t.by.as_deref()), (2, 1, Some("app")));
        assert!(b.pin(&a.id).is_none() && b.pin(&c.id).unwrap().parent.is_none());
        // Another device syncs before the restore: it gets the entry too.
        let mut other = b.clone();
        b.restore_trash(&t.id).unwrap();
        assert!(b.trash.is_empty());
        assert!(b.pin(&a.id).is_some());
        assert_eq!(b.pin(&c.id).unwrap().parent.as_deref(), Some(f.id.as_str()), "back in its folder");
        assert_eq!(b.edges.len(), 1, "the string came back");
        // The restore wins over the other device's copy of the trash.
        other.merge(&b);
        assert!(other.trash.is_empty() && other.pin(&a.id).is_some());
        // Purge: gone for good, also after syncing.
        b.trash_pins(&[a.id.clone()], "cli").unwrap();
        let mut other = b.clone();
        assert_eq!(b.purge_trash(None), 1);
        other.merge(&b);
        assert!(other.trash.is_empty() && other.pin(&a.id).is_none());
        // Undo (put_back) takes the entry out of the trash; AI never sees the trash.
        b.trash_pins(&[c.id.clone()], "app").unwrap();
        assert!(b.ai_view().trash.is_empty());
        let gone = b.trash[0].pins.clone();
        b.put_back(gone, &[], vec![], &[]);
        assert!(b.trash.is_empty());
        // Ids of trashed pins are never handed out again.
        b.trash_pins(&[c.id.clone()], "app").unwrap();
        let fresh = b.add_pin(note("new")).unwrap();
        assert_ne!(fresh.id, c.id);
    }

    #[test]
    fn default_board_is_made_once() {
        let (_d, s) = store();
        let a = s.resolve(None).unwrap();
        let b = s.resolve(None).unwrap();
        assert_eq!(a, "project-ideas");
        assert_eq!(a, b);
        assert_eq!(s.list().unwrap().len(), 1);
        assert!(s.list().unwrap()[0].default);
    }

    #[test]
    fn pins_do_not_overlap() {
        let (_d, s) = store();
        let id = s.resolve(None).unwrap();
        let (b, _) = s
            .update(&id, |b| {
                for i in 0..6 {
                    b.add_pin(note(&format!("idea {i}")))?;
                }
                Ok(())
            })
            .unwrap();
        for (i, a) in b.pins.iter().enumerate() {
            for c in &b.pins[i + 1..] {
                assert!(!a.rect().overlaps(&c.rect(), 0.0), "{} overlaps {}", a.id, c.id);
            }
        }
        assert_eq!(b.rev, 1);
    }

    #[test]
    fn folders_fold_move_and_dissolve() {
        let (_d, s) = store();
        let id = s.resolve(None).unwrap();
        let (b, _) = s
            .update(&id, |b| {
                let a = b.add_pin(note("rack"))?;
                let c = b.add_pin(NewPin { kind: Some(Kind::Link), url: Some("https://wiki.archlinux.org".into()), ..Default::default() })?;
                let f = b.make_folder("Homelab", &[a.id.clone(), c.id.clone()], None)?;
                assert_eq!(b.descendants(&f.id).len(), 2);
                b.set_folded("Homelab", true)?;
                assert!(b.hidden(&a.id));
                let before = b.pin(&a.id).unwrap().x;
                b.move_pin(&f.id, f.x + 100.0, f.y)?;
                assert_eq!(b.pin(&a.id).unwrap().x, before + 100.0);
                // A new pin into the folder lands inside its frame.
                let n = b.add_pin(NewPin { parent: Some("homelab".into()), ..note("switch") })?;
                let fr = b.pin(&f.id).unwrap().clone();
                assert!(n.x >= fr.x && n.y >= fr.y + FOLDER_BAR);
                b.remove_pin(&f.id)?;
                assert!(b.pins.iter().all(|p| p.parent.is_none()));
                Ok(())
            })
            .unwrap();
        assert_eq!(b.pins.len(), 3);
    }

    #[test]
    fn put_back_undoes_a_change_and_keeps_other_edits() {
        let (_d, s) = store();
        let id = s.resolve(None).unwrap();
        let (before, _) = s
            .update(&id, |b| {
                let a = b.add_pin(note("rack"))?;
                let c = b.add_pin(note("switch"))?;
                b.connect(&a.id, &c.id, Some("same shelf".into()))?;
                Ok(())
            })
            .unwrap();
        let (p1, p2) = (before.pins[0].id.clone(), before.pins[1].id.clone());
        // The app's change: move p1, relabel nothing, remove the line, add a pin.
        let (after, _) = s
            .update(&id, |b| {
                b.move_pin(&p1, 900.0, 900.0)?;
                b.disconnect(&p1, Some(&p2))?;
                b.add_pin(note("new"))?;
                Ok(())
            })
            .unwrap();
        let added = after.pins.iter().find(|p| p.text == "new").unwrap().id.clone();
        // Meanwhile the CLI edits p2.
        s.update(&id, |b| b.update_pin(&p2, PinPatch { text: Some("switch, 24 ports".into()), ..Default::default() }).map(|_| ())).unwrap();
        // Undo: the old p1 and the line back, the new pin gone.
        let (b, _) = s
            .update(&id, |b| {
                b.put_back(vec![before.pin(&p1).unwrap().clone()], std::slice::from_ref(&added), before.edges.clone(), &[]);
                Ok(())
            })
            .unwrap();
        assert_eq!(b.pin(&p1).unwrap().x, before.pin(&p1).unwrap().x);
        // The line is back (stamped with the time of the undo, so syncing treats the undo as new).
        let strip = |es: &[Edge]| es.iter().map(|e| (e.id.clone(), e.from.clone(), e.to.clone(), e.label.clone())).collect::<Vec<_>>();
        assert_eq!(strip(&b.edges), strip(&before.edges));
        assert!(b.pin(&added).is_none());
        assert!(b.deleted.contains_key(&added), "the undone pin is remembered as removed");
        assert_eq!(b.pin(&p2).unwrap().text, "switch, 24 ports");
        // Redo brings the same pin (same id) back.
        let (b, _) = s
            .update(&id, |b| {
                b.put_back(vec![after.pin(&added).unwrap().clone()], &[], vec![], &[before.edges[0].id.clone()]);
                Ok(())
            })
            .unwrap();
        assert!(b.pin(&added).is_some());
        assert!(b.edges.is_empty());
    }

    /// Two copies of the same board, as two devices would have them after syncing once.
    fn twins() -> (Board, Board) {
        let mut a = Board::new("ideas", "Ideas");
        a.add_pin(NewPin { x: Some(0.0), y: Some(0.0), ..note("shared note") }).unwrap();
        (a.clone(), a)
    }

    fn content(b: &Board) -> String {
        let mut b = b.clone();
        b.rev = 0;
        b.updated = 0;
        serde_json::to_string(&b).unwrap()
    }

    #[test]
    fn merge_keeps_pins_added_on_both_devices() {
        let (mut a, mut b) = twins();
        let pa = a.add_pin(NewPin { x: Some(0.0), y: Some(200.0), ..note("from the phone") }).unwrap();
        let pb = b.add_pin(NewPin { x: Some(300.0), y: Some(200.0), ..note("from the PC") }).unwrap();
        assert_ne!(pa.id, pb.id, "pins made offline on two devices get different ids");
        let (mut ab, mut ba) = (a.clone(), b.clone());
        ab.merge(&b);
        ba.merge(&a);
        assert_eq!(ab.pins.len(), 3);
        assert_eq!(content(&ab), content(&ba), "the same result whichever merges into which");
        let again = { let mut x = ab.clone(); x.merge(&ba); x };
        assert_eq!(content(&again), content(&ab), "merging again changes nothing");
    }

    #[test]
    fn merge_newer_edit_wins_and_removals_count() {
        let (mut a, mut b) = twins();
        let id = a.pins[0].id.clone();
        a.update_pin(&id, PinPatch { text: Some("older edit".into()), ..Default::default() }).unwrap();
        a.pins[0].updated = 1_000;
        b.update_pin(&id, PinPatch { text: Some("newer edit".into()), ..Default::default() }).unwrap();
        b.pins[0].updated = 2_000;
        let mut m = a.clone();
        m.merge(&b);
        assert_eq!(m.pin(&id).unwrap().text, "newer edit");

        // Removed on one device after the other device's last edit: gone.
        let (mut a, mut b) = twins();
        let id = a.pins[0].id.clone();
        b.update_pin(&id, PinPatch { text: Some("edited earlier".into()), ..Default::default() }).unwrap();
        b.pins[0].updated = 1_000;
        a.remove_pin(&id).unwrap();
        let mut m = b.clone();
        m.merge(&a);
        assert!(m.pin(&id).is_none(), "a newer removal wins over an older edit");
        // Edited after the removal: it stays.
        let (mut a, mut b) = twins();
        let id = a.pins[0].id.clone();
        a.remove_pin(&id).unwrap();
        a.deleted.insert(id.clone(), 1_000);
        b.update_pin(&id, PinPatch { text: Some("edited later".into()), ..Default::default() }).unwrap();
        let mut m = a.clone();
        m.merge(&b);
        assert_eq!(m.pin(&id).unwrap().text, "edited later", "an edit made after the removal keeps the pin");
    }

    #[test]
    fn merge_lines_names_and_folders() {
        let (mut a, mut b) = twins();
        let first = a.pins[0].id.clone();
        let other = a.add_pin(NewPin { x: Some(400.0), y: Some(0.0), ..note("second") }).unwrap().id;
        b.merge(&a);
        // A line made on one device, removed later on the other.
        let e = a.connect(&first, &other, Some("see also".into())).unwrap();
        b.merge(&a);
        assert_eq!(b.edges.len(), 1);
        b.disconnect(&e.id, None).unwrap();
        a.merge(&b);
        assert!(a.edges.is_empty(), "the removal reaches the other copy");
        // The same line made on both: one line.
        let (mut x, mut y) = (a.clone(), a.clone());
        x.connect(&first, &other, None).unwrap();
        y.connect(&other, &first, None).unwrap();
        x.merge(&y);
        assert_eq!(x.edges.len(), 1);
        // A rename on one device, sharing on the other: the later one wins.
        a.set_name("Old name");
        a.meta_updated = 1_000;
        b.set_name("New name");
        a.merge(&b);
        assert_eq!(a.name, "New name");
        // A folder moved on one device takes its pins along on the other.
        let (mut c, mut d) = twins();
        let f = c.make_folder("Box", &[c.pins[0].id.clone()], None).unwrap();
        d.merge(&c);
        let kid = d.pins.iter().find(|p| p.parent.as_deref() == Some(&f.id)).unwrap().id.clone();
        let kx = d.pin(&kid).unwrap().x;
        c.move_pin(&f.id, f.x + 500.0, f.y).unwrap();
        d.merge(&c);
        assert_eq!(d.pin(&kid).unwrap().x, kx + 500.0, "the folder's pins moved along");
    }

    #[test]
    fn boards_of_the_old_pinboard_folder_move_to_recolo() {
        // The only test that touches the system folders: point them at a temporary place.
        let d = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_DATA_HOME", d.path().join("data"));
        std::env::set_var("XDG_CONFIG_HOME", d.path().join("config"));
        let old = d.path().join("data/pinboard/boards/ideas");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("board.json"), "{}").unwrap();
        let root = Store::system_root().unwrap();
        assert_eq!(root, d.path().join("data/recolo"));
        assert!(root.join("boards/ideas/board.json").exists(), "moved, with the boards");
        assert!(!d.path().join("data/pinboard").exists());
        // A folder chosen in the old app still counts; choosing the default again forgets it.
        fs::create_dir_all(d.path().join("config/pinboard")).unwrap();
        fs::write(d.path().join("config/pinboard/location"), "/somewhere/else\n").unwrap();
        assert_eq!(Store::chosen_location(), Some(PathBuf::from("/somewhere/else")));
        Store::set_location(None).unwrap();
        assert_eq!(Store::chosen_location(), None);
    }

    #[test]
    fn counts_gif_frames() {
        // A 1×1 GIF with one image, and the same with a second image block.
        let one: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff\x21\xf9\x04\x00\x00\x00\x00\x00\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x44\x01\x00\x3b";
        assert_eq!(gif_frames(one), Some(1));
        let mut two = one[..one.len() - 1].to_vec();
        two.extend_from_slice(&one[19..one.len() - 1]);
        two.push(0x3b);
        assert_eq!(gif_frames(&two), Some(2));
        assert_eq!(gif_frames(b"\x89PNG\r\n\x1a\n"), None);
    }

    #[test]
    fn sync_in_creates_then_merges() {
        let (_d, s) = store();
        let (mut a, mut b) = twins();
        let made = s.sync_in(&a).unwrap();
        assert_eq!(made.pins.len(), 1);
        assert!(s.list().unwrap().iter().any(|x| x.id == "ideas"));
        a.add_pin(NewPin { x: Some(0.0), y: Some(300.0), ..note("phone") }).unwrap();
        b.add_pin(NewPin { x: Some(300.0), y: Some(300.0), ..note("pc") }).unwrap();
        s.sync_in(&a).unwrap();
        let both = s.sync_in(&b).unwrap();
        assert_eq!(both.pins.len(), 3, "both devices' new pins are on the server");
        let (again, changed) = s.sync_in_changed(&b).unwrap();
        assert!(!changed, "sending the same copy again changes nothing");
        assert_eq!((again.rev, again.updated), (both.rev, both.updated), "and writes nothing");
        assert!(s.sync_in(&Board::new("../evil", "x")).is_err());
    }

    #[test]
    fn pictures_get_content_based_names() {
        let (_d, s) = store();
        let id = s.resolve(None).unwrap();
        let png = |n: u8| { let mut v = b"\x89PNG\r\n\x1a\n".to_vec(); v.push(n); v };
        let a = s.import_asset(&id, "photo.png", &png(1)).unwrap();
        let b = s.import_asset(&id, "photo.png", &png(2)).unwrap();
        let c = s.import_asset(&id, "copy.png", &png(1)).unwrap();
        assert_ne!(a, b, "different pictures with the same name don't clash");
        assert!(a.starts_with("photo-") && a.ends_with(".png"), "{a}");
        assert_eq!(fs::read_dir(s.assets_dir(&id)).unwrap().count(), 3);
        assert_ne!(a, c);
        assert_eq!(s.import_asset(&id, "photo.png", &png(1)).unwrap(), a, "the same picture again: the same file");
    }

    #[test]
    fn a_line_label_can_be_changed_and_removed() {
        let (_d, s) = store();
        let id = s.resolve(None).unwrap();
        let (b, _) = s
            .update(&id, |b| {
                let (p1, p2) = (b.add_pin(note("a"))?.id, b.add_pin(note("b"))?.id);
                b.connect(&p1, &p2, Some("first".into()))?;
                b.connect(&p1, &p2, None)?; // no label given: kept
                assert_eq!(b.edges[0].label.as_deref(), Some("first"));
                b.connect(&p2, &p1, Some("second".into()))?;
                assert_eq!(b.edges[0].label.as_deref(), Some("second"));
                b.connect(&p1, &p2, Some("  ".into()))?; // empty: removed
                Ok(())
            })
            .unwrap();
        assert_eq!(b.edges.len(), 1);
        assert_eq!(b.edges[0].label, None);
    }

    #[test]
    fn lines_connect_once_and_go_with_their_pins() {
        let (_d, s) = store();
        let id = s.resolve(None).unwrap();
        let (b, _) = s
            .update(&id, |b| {
                b.add_pin(NewPin { title: "TLP".into(), ..note("thresholds") })?;
                b.add_pin(NewPin { kind: Some(Kind::File), path: Some("/home/me/battery-log.csv".into()), ..Default::default() })?;
                let e1 = b.connect("TLP", "battery-log.csv", Some("logs".into()))?;
                let e2 = b.connect("battery-log", "tlp", None)?;
                assert_eq!(e1.id, e2.id);
                assert!(b.connect("TLP", "TLP", None).is_err());
                b.remove_pin(&b.find_id("TLP")?)?;
                Ok(())
            })
            .unwrap();
        assert!(b.edges.is_empty());
    }

    #[test]
    fn claude_pins_wait_in_the_tray() {
        let (_d, s) = store();
        let id = s.resolve(None).unwrap();
        let (b, p) = s
            .update(&id, |b| b.add_pin(NewPin { inbox: true, by: Some("claude".into()), ..note("from claude") }))
            .unwrap();
        assert!(p.inbox);
        assert_eq!(s.list().unwrap()[0].inbox, 1);
        let (b2, _) = s.update(&b.id, |b| b.move_pin(&p.id, 300.0, 200.0)).unwrap();
        assert!(!b2.pin(&p.id).unwrap().inbox);
    }

    #[test]
    fn find_by_title_and_ambiguity() {
        let (_d, s) = store();
        let id = s.resolve(None).unwrap();
        s.update(&id, |b| {
            b.add_pin(note("undervolt test"))?;
            b.add_pin(note("undervolt plan"))?;
            assert!(b.find("undervolt").is_err());
            assert!(b.find("undervolt plan").is_ok());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn assets_and_search() {
        let (_d, s) = store();
        let id = s.resolve(None).unwrap();
        let png = [0x89, b'P', b'N', b'G', 0, 0, 0, 0];
        let a = s.import_asset(&id, "Sky Moodboard.PNG", &png).unwrap();
        assert!(a.starts_with("sky-moodboard-") && a.ends_with(".png"), "{a}");
        let a2 = s.import_asset(&id, "Sky Moodboard.PNG", &png).unwrap();
        assert_eq!(a2, a, "the same picture again is the same file");
        s.update(&id, |b| b.add_pin(NewPin { kind: Some(Kind::Image), asset: Some(a), ..Default::default() })).unwrap();
        assert_eq!(s.search("moodboard", None).unwrap().len(), 1);
        assert!(s.import_asset(&id, "x", &[]).is_err());
    }

    #[test]
    fn boards_rename_delete_and_resolve_by_name() {
        let (_d, s) = store();
        let b = s.create("Homelab").unwrap();
        s.create("ThinkPad mods").unwrap();
        assert_eq!(s.resolve(Some("thinkpad")).unwrap(), "thinkpad-mods");
        s.rename(&b.id, "Home lab").unwrap();
        assert_eq!(s.resolve(Some("home lab")).unwrap(), "homelab");
        s.delete("homelab").unwrap();
        assert!(s.resolve(Some("homelab")).is_err());
        assert!(s.root().join("trash").read_dir().unwrap().count() == 1);
    }
}
