use crate::{err, now_ms, Error, Remind, Result};
use serde::{Deserialize, Serialize};

/// What a pin is.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Text. Lines starting with `- [ ]` / `- [x]` show as a checklist.
    Note,
    /// A web address.
    Link,
    /// A picture, copied into the board's `assets/` folder.
    Image,
    /// A file on disk (the board keeps its path, not a copy).
    File,
    /// A folder on disk, opened in the file manager.
    Dir,
    /// A board folder: holds other pins and folds them away.
    Folder,
}

impl Kind {
    pub const ALL: [Kind; 6] = [Kind::Note, Kind::Link, Kind::Image, Kind::File, Kind::Dir, Kind::Folder];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Note => "note",
            Kind::Link => "link",
            Kind::Image => "image",
            Kind::File => "file",
            Kind::Dir => "dir",
            Kind::Folder => "folder",
        }
    }

    pub fn parse(s: &str) -> Result<Kind> {
        let s = s.trim().to_ascii_lowercase();
        Kind::ALL
            .into_iter()
            .find(|k| k.name() == s)
            .ok_or_else(|| Error(format!("unknown pin kind '{s}' (use note, link, image, file, dir or folder)")))
    }

    /// Default width on the board.
    pub fn default_w(self) -> f64 {
        match self {
            Kind::Note => 220.0,
            Kind::Link => 260.0,
            Kind::Image => 260.0,
            Kind::File | Kind::Dir => 240.0,
            Kind::Folder => 480.0,
        }
    }

    /// About how tall the app draws it; used to find free space.
    pub fn est_h(self) -> f64 {
        match self {
            Kind::Note => 150.0,
            Kind::Link => 110.0,
            Kind::Image => 210.0,
            Kind::File | Kind::Dir => 80.0,
            Kind::Folder => FOLDED_H,
        }
    }
}

/// Size of a folded folder on the board.
pub const FOLDED_W: f64 = 200.0;
pub const FOLDED_H: f64 = 120.0;
/// Default frame of an unfolded folder.
pub const FOLDER_H: f64 = 320.0;
/// Height of an unfolded folder's title bar.
pub const FOLDER_BAR: f64 = 34.0;
/// How much taller a subpin makes its card (estimated).
const SUB_H: f64 = 34.0;

/// Pushpin colours (also usable as tags).
pub const COLORS: [&str; 6] = ["red", "blue", "green", "yellow", "purple", "grey"];

/// Orders versions of the same thing changed at the same time, so every device picks the same one. The
/// longer one counts as newer: an older Recolo that doesn't know a field yet drops it on its way
/// through, and must not take it away from everyone.
fn tie(v: &impl Serialize) -> (usize, String) {
    let s = serde_json::to_string(v).unwrap_or_default();
    (s.len(), s)
}

/// Of two versions of the same pin, the one changed last (ties: see `tie`).
fn newer_pin<'a>(a: &'a Pin, b: &'a Pin) -> &'a Pin {
    if b.updated != a.updated {
        return if b.updated > a.updated { b } else { a };
    }
    if tie(b) > tie(a) { b } else { a }
}

/// Three random-ish base-36 characters for new ids (no extra dependency: time, process and a counter, hashed).
fn random_tail() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let mut h: u64 = 0xcbf29ce484222325;
    for v in [nanos, u64::from(std::process::id()), COUNTER.fetch_add(1, Ordering::Relaxed)] {
        for b in v.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    (0..3).map(|i| digits[((h >> (i * 8)) % 36) as usize] as char).collect()
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// One thing on the board.
/// What AI assistants (through the MCP server) may do with a pin. Only the user sets this.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum AiRule {
    /// Read and change it (on a board that is shared with AI).
    #[default]
    Open,
    /// Read it, but not change, move, remove or tie strings to it.
    ReadOnly,
    /// As if it weren't there.
    Hidden,
}

impl AiRule {
    pub fn is_open(&self) -> bool {
        *self == AiRule::Open
    }

    pub fn parse(s: &str) -> Result<AiRule> {
        match s.trim().to_lowercase().replace('-', "_").as_str() {
            "open" | "change" | "rw" | "" => Ok(AiRule::Open),
            "read_only" | "readonly" | "ro" | "read" => Ok(AiRule::ReadOnly),
            "hidden" | "hide" | "none" => Ok(AiRule::Hidden),
            other => err(format!("unknown AI rule '{other}' (open, read-only, hidden)")),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Pin {
    pub id: String,
    pub kind: Kind,
    /// Top-left corner, in board units. Pins inside folders keep board
    /// coordinates too, so unfolding puts them back exactly where they were.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    /// Only folders store a height (the frame when unfolded); other pins are as tall as their content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// File or dir on disk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Picture file name in the board's assets folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// Pushpin colour, one of [`COLORS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// The folder this pin is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// A subpin: the pin this one is stuck to. It's drawn on that card and moves, folds and goes
    /// along with it; `x`/`y` only matter to versions that don't know subpins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    /// Folders only: folded away into one card.
    #[serde(default, skip_serializing_if = "is_false")]
    pub folded: bool,
    /// Waiting in the "From Claude" tray until someone places it on the board.
    #[serde(default, skip_serializing_if = "is_false")]
    pub inbox: bool,
    /// Who added it: "app", "cli" or "claude".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// What AI assistants (the MCP server) may do with this pin; a folder's rule covers its pins.
    #[serde(default, skip_serializing_if = "AiRule::is_open")]
    pub ai: AiRule,
    /// Reminds at a time (or is an alarm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remind: Option<Remind>,
    pub created: u64,
    pub updated: u64,
}

/// A pin that shows another board is a link to this + the board's id. (Not a kind of its own: a
/// version of Recolo that doesn't know it still opens and syncs the board, and shows a link.)
pub const BOARD_URL: &str = "recolo://board/";

impl Pin {
    /// The board this pin shows, if it's a board pin.
    pub fn board_ref(&self) -> Option<&str> {
        self.url.as_deref().filter(|_| self.kind == Kind::Link)?.strip_prefix(BOARD_URL).filter(|id| !id.is_empty())
    }

    /// Title, or the first line of text, or the url / path / file name.
    pub fn label(&self) -> String {
        if !self.title.is_empty() {
            return self.title.clone();
        }
        if let Some(line) = self.text.lines().map(str::trim).find(|l| !l.is_empty()) {
            let line = line.trim_start_matches("- [ ]").trim_start_matches("- [x]").trim();
            return line.chars().take(60).collect();
        }
        if self.board_ref().is_some() {
            return "board".into();
        }
        if let Some(u) = &self.url {
            return u.clone();
        }
        if let Some(p) = &self.path {
            return p.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(p).to_string();
        }
        self.asset.clone().unwrap_or_else(|| self.kind.name().to_string())
    }

    /// The space it takes on the board (estimated for content-sized pins).
    pub fn rect(&self) -> Rect {
        if self.kind == Kind::Folder {
            if self.folded {
                return Rect { x: self.x, y: self.y, w: FOLDED_W, h: FOLDED_H };
            }
            return Rect { x: self.x, y: self.y, w: self.w, h: self.h.unwrap_or(FOLDER_H) };
        }
        let h = match self.kind {
            Kind::Note => {
                let lines = self.text.lines().count().max(1) as f64 + if self.title.is_empty() { 0.0 } else { 1.0 };
                (40.0 + lines * 20.0).clamp(90.0, 400.0)
            }
            Kind::Image => self.w * 0.62 + 40.0,
            k => k.est_h(),
        };
        Rect { x: self.x, y: self.y, w: self.w, h }
    }
}

/// A rectangle on the board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn overlaps(&self, o: &Rect, gap: f64) -> bool {
        self.x < o.x + o.w + gap && o.x < self.x + self.w + gap && self.y < o.y + o.h + gap && o.y < self.y + self.h + gap
    }
    pub fn contains(&self, px: f64, py: f64) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

/// A line between two pins.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Edge {
    pub id: String,
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Arrow::is_none")]
    pub arrow: Arrow,
    /// Last change (ms), for syncing between devices.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub updated: u64,
}

/// Which ends of a line have an arrowhead.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Arrow {
    /// Points at `to`.
    To,
    /// Points at `from`.
    From,
    Both,
    /// A plain string (also for kinds of arrows this version doesn't know).
    #[default]
    #[serde(other)]
    None,
}

impl Arrow {
    pub fn is_none(&self) -> bool {
        *self == Arrow::None
    }

    pub fn parse(s: &str) -> Result<Arrow> {
        Ok(match s.trim() {
            "to" => Arrow::To,
            "from" => Arrow::From,
            "both" => Arrow::Both,
            "none" | "" => Arrow::None,
            _ => return err(format!("unknown arrow '{s}' (use to, from, both or none)")),
        })
    }

    /// The same arrow seen from the other end.
    pub fn flipped(self) -> Arrow {
        match self {
            Arrow::To => Arrow::From,
            Arrow::From => Arrow::To,
            a => a,
        }
    }
}

/// One board: what `board.json` holds.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Board {
    /// File format version.
    pub format: u32,
    pub id: String,
    pub name: String,
    /// Goes up by one with every saved change (the app uses it to notice outside changes).
    pub rev: u64,
    pub created: u64,
    pub updated: u64,
    #[serde(default)]
    pub pins: Vec<Pin>,
    #[serde(default)]
    pub edges: Vec<Edge>,
    /// Next number for new pin / line ids.
    #[serde(default = "one")]
    pub next: u64,
    /// Whether AI assistants (the MCP server) may see this board at all. Off by default.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ai_share: bool,
    /// The board this one is a part of (a sub-board), shown there by a board pin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_of: Option<String>,
    /// When the name, ai_share or sub_of last changed (ms), for syncing.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub meta_updated: u64,
    /// Removed pins and lines: id -> when (ms). Syncing uses these so a removal on one device
    /// isn't undone by an older copy from another; old ones are dropped after a while.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub deleted: std::collections::BTreeMap<String, u64>,
    /// The trash (deletion history): what was removed, newest last, until it's restored or
    /// purged (or after [`TRASH_DAYS`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trash: Vec<TrashEntry>,
}

/// How long removed pins stay in the trash.
pub const TRASH_DAYS: u64 = 30;
/// At most this many removals are kept in the trash.
const TRASH_MAX: usize = 500;

/// One removal (one press of Delete, one `recolo rm`, ...), kept in the board's trash.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TrashEntry {
    pub id: String,
    /// When (ms).
    pub at: u64,
    /// Who removed it: "app", "cli", "claude", a device name, ...
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// The removed pins as they were.
    pub pins: Vec<Pin>,
    /// The strings that went with them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<Edge>,
    /// Pins that were inside a removed folder (they stayed on the board); restoring the folder
    /// puts them back in if they haven't moved since.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub kids: std::collections::BTreeMap<String, String>,
}

fn one() -> u64 {
    1
}

/// Where pins from another board go.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// The "From Claude" tray, for the user to place.
    Tray,
    /// A free spot on the board.
    Free,
    /// With their top left corner here.
    At(f64, f64),
    /// Into this folder (id).
    Folder(String),
}

/// A new pin: everything optional except the kind.
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct NewPin {
    pub kind: Option<Kind>,
    pub title: String,
    pub text: String,
    pub url: Option<String>,
    pub path: Option<String>,
    pub asset: Option<String>,
    pub color: Option<String>,
    /// Folder id or title to put it in.
    pub parent: Option<String>,
    /// Pin id or title to stick it to, as a subpin.
    pub on: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub w: Option<f64>,
    pub h: Option<f64>,
    /// Put it in the "From Claude" tray instead of on the board.
    pub inbox: bool,
    pub by: Option<String>,
    pub remind: Option<Remind>,
}

/// Changes to a pin; `None` keeps the value. An empty string clears
/// title, text, url, path, asset or color.
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct PinPatch {
    pub title: Option<String>,
    pub text: Option<String>,
    pub url: Option<String>,
    pub path: Option<String>,
    /// A picture in the board's assets folder (links: their preview picture).
    pub asset: Option<String>,
    pub color: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub w: Option<f64>,
    pub h: Option<f64>,
    pub inbox: Option<bool>,
}

fn opt(v: String) -> Option<String> {
    let v = v.trim().to_string();
    if v.is_empty() {
        None
    } else {
        Some(v)
    }
}

fn check_color(c: &Option<String>) -> Result<Option<String>> {
    match c.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(c) => {
            let c = c.to_ascii_lowercase();
            let c = if c == "gray" { "grey".to_string() } else { c };
            if COLORS.contains(&c.as_str()) {
                Ok(Some(c))
            } else {
                err(format!("unknown colour '{c}' (use {})", COLORS.join(", ")))
            }
        }
    }
}

impl Board {
    pub fn new(id: &str, name: &str) -> Board {
        let now = now_ms();
        Board {
            format: 1,
            id: id.to_string(),
            name: name.to_string(),
            rev: 0,
            created: now,
            updated: now,
            pins: Vec::new(),
            edges: Vec::new(),
            next: 1,
            ai_share: false,
            sub_of: None,
            meta_updated: 0,
            deleted: Default::default(),
            trash: Vec::new(),
        }
    }

    /// A new pin / line id: a counter plus a short random tail (`p15k3x`), so pins made on two
    /// devices while they were offline don't get the same id.
    fn next_id(&mut self, prefix: &str) -> String {
        loop {
            let id = format!("{prefix}{}{}", self.next, random_tail());
            self.next += 1;
            if !self.pins.iter().any(|p| p.id == id) && !self.edges.iter().any(|e| e.id == id) && !self.deleted.contains_key(&id) {
                return id;
            }
        }
    }

    /// Renames the board (and notes when, for syncing).
    pub fn set_name(&mut self, name: &str) {
        self.name = name.trim().to_string();
        self.meta_updated = now_ms();
    }

    /// Shares the board with AI assistants or stops sharing it (and notes when, for syncing).
    pub fn set_ai_share(&mut self, share: bool) {
        self.ai_share = share;
        self.meta_updated = now_ms();
    }

    /// Makes it a part of another board, or a board of its own.
    pub fn set_sub_of(&mut self, parent: Option<&str>) {
        self.sub_of = parent.map(String::from);
        self.meta_updated = now_ms();
    }

    pub fn pin(&self, id: &str) -> Option<&Pin> {
        self.pins.iter().find(|p| p.id == id)
    }

    fn pin_mut(&mut self, id: &str) -> Result<&mut Pin> {
        self.pins.iter_mut().find(|p| p.id == id).ok_or_else(|| Error(format!("no pin '{id}' on board '{}'", self.name)))
    }

    /// Finds a pin by id, exact title, or a unique part of its label.
    pub fn find(&self, reference: &str) -> Result<&Pin> {
        let r = reference.trim();
        if let Some(p) = self.pin(r) {
            return Ok(p);
        }
        let low = r.to_lowercase();
        let exact: Vec<&Pin> = self.pins.iter().filter(|p| p.label().to_lowercase() == low).collect();
        if exact.len() == 1 {
            return Ok(exact[0]);
        }
        let part: Vec<&Pin> = if exact.is_empty() {
            self.pins.iter().filter(|p| p.label().to_lowercase().contains(&low)).collect()
        } else {
            exact
        };
        match part.len() {
            1 => Ok(part[0]),
            0 => err(format!("no pin matching '{r}' on board '{}'", self.name)),
            _ => err(format!(
                "'{r}' matches {} pins: {}. Use the id.",
                part.len(),
                part.iter().take(8).map(|p| format!("{} ({})", p.id, p.label())).collect::<Vec<_>>().join(", ")
            )),
        }
    }

    /// Like [`Board::find`] but returns the id.
    pub fn find_id(&self, reference: &str) -> Result<String> {
        self.find(reference).map(|p| p.id.clone())
    }

    fn find_folder(&self, reference: &str) -> Result<String> {
        let p = self.find(reference)?;
        if p.kind != Kind::Folder {
            return err(format!("'{}' is a {}, not a folder", p.label(), p.kind.name()));
        }
        Ok(p.id.clone())
    }

    /// All pins inside a folder, nested ones too.
    pub fn descendants(&self, folder: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![folder.to_string()];
        while let Some(f) = stack.pop() {
            for p in self.pins.iter().filter(|p| p.parent.as_deref() == Some(f.as_str())) {
                out.push(p.id.clone());
                if p.kind == Kind::Folder {
                    stack.push(p.id.clone());
                }
            }
        }
        out
    }

    /// The subpins stuck to a pin, in the order they were made.
    pub fn subs(&self, id: &str) -> Vec<String> {
        self.pins.iter().filter(|p| p.on.as_deref() == Some(id)).map(|p| p.id.clone()).collect()
    }

    /// What moves along with a pin: a folder's pins, a card's subpins.
    fn carried(&self, id: &str) -> Vec<String> {
        match self.pin(id) {
            Some(p) if p.kind == Kind::Folder => self.descendants(id),
            _ => self.subs(id),
        }
    }

    fn shift(&mut self, ids: &[String], dx: f64, dy: f64) {
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        let now = now_ms();
        for p in self.pins.iter_mut().filter(|p| ids.contains(&p.id)) {
            p.x += dx;
            p.y += dy;
            p.updated = now;
        }
    }

    /// The space a pin takes with its subpins (estimated).
    fn space(&self, p: &Pin) -> Rect {
        let mut r = p.rect();
        if p.kind != Kind::Folder {
            r.h += SUB_H * self.subs(&p.id).len() as f64;
        }
        r
    }

    /// The pin a subpin of `reference` would be stuck to (subpins don't have subpins: then it's
    /// the card that one is on).
    fn find_host(&self, reference: &str) -> Result<String> {
        let p = self.find(reference)?;
        if p.kind == Kind::Folder {
            return err(format!("'{}' is a folder: subpins go on the other kinds of pins", p.label()));
        }
        Ok(p.on.clone().unwrap_or_else(|| p.id.clone()))
    }

    /// Sticks a pin to another one as its subpin (its own subpins move over with it), or takes it
    /// off again (`None`: it gets a free spot beside the card).
    pub fn set_on(&mut self, id: &str, host: Option<&str>) -> Result<Pin> {
        let cur = self.pin(id).ok_or_else(|| Error(format!("no pin '{id}'")))?.clone();
        let host = host.map(|h| self.find_host(h)).transpose()?;
        if host == cur.on {
            return Ok(cur);
        }
        let Some(host) = host else {
            let old = cur.on.as_deref().and_then(|h| self.pin(h)).cloned();
            self.pin_mut(id)?.on = None;
            if let Some(h) = old {
                let (hr, r) = (h.rect(), cur.rect());
                let (x, y) = self.free_spot(h.parent.as_deref(), r.w, r.h, hr.x + hr.w + 30.0, hr.y, hr.x + hr.w + 900.0);
                let p = self.pin_mut(id)?;
                (p.x, p.y, p.inbox) = (x.round(), y.round(), h.inbox);
                if let Some(f) = &h.parent {
                    self.grow_folder(f);
                }
            }
            let p = self.pin_mut(id)?;
            p.updated = now_ms();
            return Ok(p.clone());
        };
        if cur.kind == Kind::Folder {
            return err("a folder can't be a subpin");
        }
        if host == id {
            return err("a pin can't be stuck to itself");
        }
        let h = self.pin(&host).cloned().expect("host exists");
        let mut ids = vec![id.to_string()];
        ids.extend(self.subs(id));
        for i in ids {
            let at = self.space(&h);
            let p = self.pin_mut(&i)?;
            p.on = Some(host.clone());
            p.parent = h.parent.clone();
            p.inbox = false;
            (p.x, p.y) = (h.x, (at.y + at.h + 10.0).round());
            p.updated = now_ms();
        }
        if let Some(f) = &h.parent {
            self.grow_folder(f);
        }
        Ok(self.pin(id).cloned().expect("pin exists"))
    }

    /// Whether the pin is hidden inside a folded folder (at any level).
    pub fn hidden(&self, id: &str) -> bool {
        let mut cur = self.pin(id).and_then(|p| p.parent.clone());
        let mut guard = 0;
        while let Some(f) = cur {
            guard += 1;
            if guard > 64 {
                break;
            }
            match self.pin(&f) {
                Some(fp) if fp.folded => return true,
                Some(fp) => cur = fp.parent.clone(),
                None => break,
            }
        }
        false
    }

    /// A free spot for a w×h pin, scanning from (sx, sy) rightwards then down,
    /// among the pins on the same level (top level, or inside `parent`).
    pub fn free_spot(&self, parent: Option<&str>, w: f64, h: f64, sx: f64, sy: f64, max_x: f64) -> (f64, f64) {
        let others: Vec<Rect> = self
            .pins
            .iter()
            .filter(|p| !p.inbox && p.on.is_none() && p.parent.as_deref() == parent && Some(p.id.as_str()) != parent)
            .map(|p| self.space(p))
            .collect();
        let step = 20.0;
        let mut y = sy;
        for _ in 0..400 {
            let mut x = sx;
            while x + w <= max_x.max(sx + w) {
                let r = Rect { x, y, w, h };
                if !others.iter().any(|o| o.overlaps(&r, 16.0)) {
                    return (x, y);
                }
                x += step;
            }
            y += step;
        }
        (sx, y)
    }

    /// The cards someone sees on the board: not the subpins, what's in folded folders or the tray.
    /// Open folders come first, they lie under what's in them.
    pub(crate) fn on_show(&self) -> Vec<&Pin> {
        let shown = |p: &Pin| {
            if p.on.is_some() {
                return false;
            }
            let mut up = p.parent.as_deref().and_then(|f| self.pin(f));
            for _ in 0..64 {
                match up {
                    Some(f) if f.folded => return false,
                    Some(f) => up = f.parent.as_deref().and_then(|f| self.pin(f)),
                    None => break,
                }
            }
            !self.in_tray(&p.id)
        };
        let mut pins: Vec<&Pin> = self.pins.iter().filter(|p| shown(p)).collect();
        pins.sort_by_key(|p| p.kind != Kind::Folder || p.folded);
        pins
    }

    /// Whether a pin waits in the From Claude tray: itself, or inside a folder that does (it then
    /// comes along when the folder is placed).
    pub fn in_tray(&self, id: &str) -> bool {
        let mut cur = self.pin(id);
        for _ in 0..64 {
            match cur {
                Some(p) if p.inbox => return true,
                Some(p) => cur = p.on.as_deref().or(p.parent.as_deref()).and_then(|f| self.pin(f)),
                None => return false,
            }
        }
        false
    }

    /// Adds a pin and returns it. Without x/y it goes to a free spot (inside its folder if it has one).
    pub fn add_pin(&mut self, new: NewPin) -> Result<Pin> {
        let kind = new.kind.ok_or_else(|| Error("a new pin needs a kind".into()))?;
        let color = check_color(&new.color)?;
        let remind = new.remind.clone().map(Remind::checked).transpose()?;
        let on = match new.on.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(_) if kind == Kind::Folder => return err("a folder can't be a subpin"),
            Some(r) => Some(self.find_host(r)?),
        };
        let host = on.as_deref().and_then(|h| self.pin(h)).cloned();
        let parent = match (&host, new.parent.as_deref().map(str::trim)) {
            (Some(h), _) => h.parent.clone(),
            (None, None | Some("")) => None,
            (None, Some(r)) => Some(self.find_folder(r)?),
        };
        match kind {
            Kind::Link if new.url.as_deref().map(str::trim).unwrap_or("").is_empty() => return err("a link pin needs a url"),
            // A file pin points to a file on some computer (path) or carries the file itself (asset).
            Kind::File if new.asset.is_some() => {}
            Kind::File | Kind::Dir if new.path.as_deref().map(str::trim).unwrap_or("").is_empty() => {
                return err(format!("a {} pin needs a path", kind.name()))
            }
            Kind::Image if new.asset.is_none() && new.url.is_none() => return err("an image pin needs a picture"),
            Kind::Folder if new.title.trim().is_empty() => return err("a folder needs a name"),
            _ => {}
        }
        let w = new.w.unwrap_or(kind.default_w()).clamp(60.0, 4000.0);
        let h = if kind == Kind::Folder { Some(new.h.unwrap_or(FOLDER_H).clamp(80.0, 4000.0)) } else { None };
        let inbox = new.inbox && on.is_none() && parent.is_none() && new.x.is_none() && new.y.is_none();
        let (x, y) = match (new.x, new.y) {
            _ if host.is_some() => {
                let r = self.space(host.as_ref().expect("host"));
                (r.x, r.y + r.h + 10.0)
            }
            (Some(x), Some(y)) => (x, y),
            _ if inbox => (0.0, 0.0),
            _ => {
                let est = Pin {
                    id: String::new(),
                    kind,
                    x: 0.0,
                    y: 0.0,
                    w,
                    h,
                    title: new.title.clone(),
                    text: new.text.clone(),
                    url: None,
                    path: None,
                    asset: None,
                    color: None,
                    parent: None,
                    on: None,
                    folded: false,
                    inbox: false,
                    by: None,
                    ai: AiRule::Open,
                    remind: None,
                    created: 0,
                    updated: 0,
                }
                .rect();
                match parent.as_deref().and_then(|f| self.pin(f)) {
                    Some(f) => {
                        let fr = Rect { x: f.x, y: f.y, w: f.w, h: f.h.unwrap_or(FOLDER_H) };
                        self.free_spot(parent.as_deref(), w, est.h, fr.x + 16.0, fr.y + FOLDER_BAR + 16.0, fr.x + fr.w - 16.0)
                    }
                    None => {
                        let sx = new.x.unwrap_or(60.0);
                        let sy = new.y.unwrap_or(60.0);
                        self.free_spot(None, w, est.h, sx, sy, sx + 1600.0)
                    }
                }
            }
        };
        let now = now_ms();
        let pin = Pin {
            id: self.next_id("p"),
            kind,
            x: x.round(),
            y: y.round(),
            w: w.round(),
            h,
            title: new.title.trim().to_string(),
            text: new.text.trim_end().to_string(),
            url: new.url.and_then(opt),
            path: new.path.and_then(opt),
            asset: new.asset.and_then(opt),
            color,
            parent,
            on,
            folded: false,
            inbox,
            by: new.by.and_then(opt),
            ai: AiRule::Open,
            remind,
            created: now,
            updated: now,
        };
        self.pins.push(pin.clone());
        if let Some(f) = pin.parent.clone() {
            self.grow_folder(&f);
        }
        Ok(pin)
    }

    /// Pins with everything that belongs to them: a folder's pins (nested ones too), a card's subpins.
    pub fn with_contents(&self, ids: &[String]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for id in ids.iter().filter(|i| self.pin(i).is_some()) {
            for i in std::iter::once(id.clone()).chain(self.descendants(id)).chain(self.subs(id)) {
                if !out.contains(&i) {
                    out.push(i);
                }
            }
        }
        out
    }

    /// Takes in pins of another board (or copies of its own) with the lines between them, under new
    /// ids: old id -> new id. They keep their arrangement unless they'd lie on top of each other.
    pub fn take_in(&mut self, mut pins: Vec<Pin>, edges: Vec<Edge>, place: &Place) -> Result<std::collections::BTreeMap<String, String>> {
        let folder = match place {
            Place::Folder(f) => Some(self.find_folder(f)?),
            _ => None,
        };
        let now = now_ms();
        let ids: std::collections::BTreeMap<String, String> = pins.iter().map(|p| (p.id.clone(), self.next_id("p"))).collect();
        for p in &mut pins {
            p.id = ids[&p.id].clone();
            p.on = p.on.as_ref().and_then(|h| ids.get(h)).cloned();
            p.parent = p.parent.as_ref().and_then(|f| ids.get(f)).cloned();
            p.updated = now;
        }
        // The ones that aren't in or on another one of them are placed; the rest goes along.
        let mut group = Board::new("", "");
        group.pins = pins;
        let tops: Vec<String> = group.pins.iter().filter(|p| p.on.is_none() && p.parent.is_none()).map(|p| p.id.clone()).collect();
        let rects: Vec<Rect> = tops.iter().filter_map(|t| group.pin(t)).map(|p| group.space(p)).collect();
        let waiting = group.pins.iter().any(|p| p.inbox);
        let apart = tops.len() < 2 || (!waiting && rects.iter().enumerate().all(|(i, r)| rects[..i].iter().all(|o| !o.overlaps(r, 0.0))));
        for p in group.pins.iter_mut() {
            p.inbox = matches!(place, Place::Tray) && tops.contains(&p.id);
        }
        let (sx, sy, max_x) = match (place, folder.as_deref().and_then(|f| self.pin(f))) {
            (_, Some(f)) => (f.x + 16.0, f.y + FOLDER_BAR + 16.0, f.x + f.w - 16.0),
            (Place::At(x, y), _) => (*x, *y, x + 1600.0),
            _ => (60.0, 60.0, 1660.0),
        };
        if !matches!(place, Place::Tray) && apart && !rects.is_empty() {
            let (x0, y0) = (rects.iter().map(|r| r.x).fold(f64::MAX, f64::min), rects.iter().map(|r| r.y).fold(f64::MAX, f64::min));
            let (x1, y1) = (rects.iter().map(|r| r.x + r.w).fold(f64::MIN, f64::max), rects.iter().map(|r| r.y + r.h).fold(f64::MIN, f64::max));
            let (x, y) = match place {
                Place::At(x, y) => (*x, *y),
                _ => self.free_spot(folder.as_deref(), x1 - x0, y1 - y0, sx, sy, max_x),
            };
            let all: Vec<String> = group.pins.iter().map(|p| p.id.clone()).collect();
            group.shift(&all, (x - x0).round(), (y - y0).round());
        }
        for (t, r) in tops.iter().zip(&rects) {
            let along = group.with_contents(std::slice::from_ref(t));
            if !matches!(place, Place::Tray) && !apart {
                let (x, y) = self.free_spot(folder.as_deref(), r.w, r.h, sx, sy, max_x);
                group.shift(&along, (x - r.x).round(), (y - r.y).round());
            }
            // Into the folder: the card, and its subpins with it.
            let subs = group.subs(t);
            for p in group.pins.iter_mut().filter(|p| &p.id == t || subs.contains(&p.id)) {
                p.parent = folder.clone();
            }
            let (go, stay) = std::mem::take(&mut group.pins).into_iter().partition(|p| along.contains(&p.id));
            group.pins = stay;
            let go: Vec<Pin> = go;
            self.pins.extend(go);
        }
        for mut e in edges {
            if let (Some(a), Some(b)) = (ids.get(&e.from), ids.get(&e.to)) {
                (e.from, e.to, e.id, e.updated) = (a.clone(), b.clone(), self.next_id("e"), now);
                self.edges.push(e);
            }
        }
        if let Some(f) = folder {
            self.grow_folder(&f);
        }
        self.repair();
        Ok(ids)
    }

    /// Makes an unfolded folder's frame big enough for its pins.
    fn grow_folder(&mut self, folder: &str) {
        let kids: Vec<Rect> = self.pins.iter().filter(|p| p.parent.as_deref() == Some(folder) && p.on.is_none()).map(|p| self.space(p)).collect();
        if let Ok(f) = self.pin_mut(folder) {
            let (w0, h0) = (f.w, f.h);
            let mut h = f.h.unwrap_or(FOLDER_H);
            for k in &kids {
                f.w = f.w.max(k.x + k.w + 16.0 - f.x);
                h = h.max(k.y + k.h + 16.0 - f.y);
            }
            f.h = Some(h);
            if f.w != w0 || f.h != h0 {
                f.updated = now_ms();
            }
        }
    }

    /// Changes a pin.
    pub fn update_pin(&mut self, id: &str, patch: PinPatch) -> Result<Pin> {
        let color = match &patch.color {
            Some(c) => Some(check_color(&Some(c.clone()))?),
            None => None,
        };
        if patch.asset.as_deref().is_some_and(|a| a.starts_with('.') || a.contains(['/', '\\'])) {
            return err("that isn't the name of a picture in this board");
        }
        let (dx, dy);
        {
            let p = self.pin_mut(id)?;
            if let Some(t) = patch.title {
                p.title = t.trim().to_string();
            }
            if let Some(t) = patch.text {
                p.text = t.trim_end().to_string();
            }
            if let Some(u) = patch.url {
                p.url = opt(u);
            }
            if let Some(u) = patch.path {
                p.path = opt(u);
            }
            if let Some(a) = patch.asset {
                p.asset = opt(a);
            }
            if let Some(c) = color {
                p.color = c;
            }
            if let Some(w) = patch.w {
                p.w = w.clamp(60.0, 4000.0).round();
            }
            if let Some(h) = patch.h {
                if p.kind == Kind::Folder {
                    p.h = Some(h.clamp(80.0, 4000.0).round());
                }
            }
            if let Some(i) = patch.inbox {
                p.inbox = i && p.parent.is_none();
            }
            let nx = patch.x.map(f64::round).unwrap_or(p.x);
            let ny = patch.y.map(f64::round).unwrap_or(p.y);
            dx = nx - p.x;
            dy = ny - p.y;
            p.x = nx;
            p.y = ny;
            p.updated = now_ms();
            if p.kind == Kind::Folder && p.title.is_empty() {
                p.title = "Folder".into();
            }
        }
        self.shift(&self.carried(id), dx, dy);
        Ok(self.pin(id).cloned().expect("pin exists"))
    }

    /// Moves a pin (and, for a folder, everything in it). A subpin comes off its card.
    pub fn move_pin(&mut self, id: &str, x: f64, y: f64) -> Result<Pin> {
        self.pin_mut(id)?.on = None;
        self.update_pin(id, PinPatch { x: Some(x), y: Some(y), inbox: Some(false), ..Default::default() })
    }

    /// Puts a pin into a folder (`None`: out onto the board).
    pub fn set_parent(&mut self, id: &str, folder: Option<&str>) -> Result<Pin> {
        let folder = match folder {
            Some(f) => {
                let f = self.find_folder(f)?;
                if f == id || self.descendants(id).contains(&f) {
                    return err("a folder can't go inside itself");
                }
                Some(f)
            }
            None => None,
        };
        // Putting a subpin somewhere takes it off its card.
        self.set_on(id, None)?;
        let cur = self.pin(id).ok_or_else(|| Error(format!("no pin '{id}'")))?.clone();
        if cur.parent == folder {
            return Ok(cur);
        }
        // Into a folder: if it doesn't sit inside the frame yet, find room there.
        let mut pos = None;
        if let Some(f) = folder.as_deref().and_then(|f| self.pin(f)) {
            let frame = Rect { x: f.x, y: f.y + FOLDER_BAR, w: f.w, h: f.h.unwrap_or(FOLDER_H) - FOLDER_BAR };
            let r = cur.rect();
            if !(frame.contains(r.x, r.y) && frame.contains(r.x + r.w.min(frame.w), r.y + 10.0)) {
                pos = Some(self.free_spot(folder.as_deref(), r.w, r.h, f.x + 16.0, f.y + FOLDER_BAR + 16.0, f.x + f.w - 16.0));
            }
        }
        // Out of a folded folder: put it next to the folder.
        if folder.is_none() {
            if let Some(old) = cur.parent.as_deref().and_then(|f| self.pin(f)) {
                if self.hidden(id) || old.folded {
                    let r = cur.rect();
                    pos = Some(self.free_spot(None, r.w, r.h, old.x + FOLDED_W + 30.0, old.y, old.x + FOLDED_W + 1200.0));
                }
            }
        }
        let (dx, dy) = match pos {
            Some((x, y)) => (x - cur.x, y - cur.y),
            None => (0.0, 0.0),
        };
        {
            let p = self.pin_mut(id)?;
            p.parent = folder.clone();
            p.inbox = false;
            p.x += dx;
            p.y += dy;
            p.updated = now_ms();
        }
        self.shift(&self.carried(id), dx, dy);
        for k in self.subs(id) {
            let k = self.pin_mut(&k)?;
            k.parent = folder.clone();
            k.updated = now_ms();
        }
        if let Some(f) = folder {
            self.grow_folder(&f);
        }
        Ok(self.pin(id).cloned().expect("pin exists"))
    }

    /// Folds or unfolds a folder.
    pub fn set_folded(&mut self, folder: &str, folded: bool) -> Result<Pin> {
        let id = self.find_folder(folder)?;
        let p = self.pin_mut(&id)?;
        p.folded = folded;
        p.updated = now_ms();
        Ok(p.clone())
    }

    /// Makes a folder around existing pins (or an empty one at a free spot).
    pub fn make_folder(&mut self, name: &str, pins: &[String], by: Option<String>) -> Result<Pin> {
        let mut ids: Vec<String> = pins.iter().map(|r| self.find_id(r)).collect::<Result<_>>()?;
        // Subpins go in with their card; one picked without it comes off.
        let picked = ids.clone();
        ids.retain(|i| !self.pin(i).and_then(|p| p.on.as_ref()).is_some_and(|h| picked.contains(h)));
        for id in &ids {
            self.set_on(id, None)?;
        }
        if ids.is_empty() {
            return self.add_pin(NewPin { kind: Some(Kind::Folder), title: name.into(), by, ..Default::default() });
        }
        let rects: Vec<Rect> = ids.iter().filter_map(|i| self.pin(i)).map(|p| self.space(p)).collect();
        let x0 = rects.iter().map(|r| r.x).fold(f64::MAX, f64::min) - 16.0;
        let y0 = rects.iter().map(|r| r.y).fold(f64::MAX, f64::min) - 16.0 - FOLDER_BAR;
        let x1 = rects.iter().map(|r| r.x + r.w).fold(f64::MIN, f64::max) + 16.0;
        let y1 = rects.iter().map(|r| r.y + r.h).fold(f64::MIN, f64::max) + 16.0;
        // The new folder sits where the pins' common parent is.
        let parent = self.pin(&ids[0]).and_then(|p| p.parent.clone());
        let folder = self.add_pin(NewPin {
            kind: Some(Kind::Folder),
            title: name.into(),
            parent: parent.clone(),
            x: Some(x0),
            y: Some(y0),
            w: Some(x1 - x0),
            h: Some(y1 - y0),
            by,
            ..Default::default()
        })?;
        let subs: Vec<String> = ids.iter().flat_map(|i| self.subs(i)).collect();
        for id in ids.iter().chain(&subs) {
            let p = self.pin_mut(id)?;
            p.parent = Some(folder.id.clone());
            p.inbox = false;
            p.updated = now_ms();
        }
        Ok(self.pin(&folder.id).cloned().expect("folder exists"))
    }

    /// Removes a pin and its lines. A folder's pins move out to where the folder was, a card's
    /// subpins become ordinary pins (`trash_pins` takes them along).
    pub fn remove_pin(&mut self, id: &str) -> Result<Pin> {
        let idx = self.pins.iter().position(|p| p.id == id).ok_or_else(|| Error(format!("no pin '{id}'")))?;
        let gone = self.pins.remove(idx);
        let now = now_ms();
        if gone.kind == Kind::Folder {
            for p in self.pins.iter_mut().filter(|p| p.parent.as_deref() == Some(id)) {
                p.parent = gone.parent.clone();
                p.updated = now;
            }
        }
        for p in self.pins.iter_mut().filter(|p| p.on.as_deref() == Some(id)) {
            p.on = None;
            p.updated = now;
        }
        self.deleted.insert(gone.id.clone(), now);
        for e in self.edges.iter().filter(|e| e.from == id || e.to == id) {
            self.deleted.insert(e.id.clone(), now);
        }
        self.edges.retain(|e| e.from != id && e.to != id);
        Ok(gone)
    }

    /// Removes pins with their subpins (a folder's pins move out to where it was) and keeps them in the trash as one
    /// entry. Returns what went, with the folders' pins as they were inside (for undo).
    pub fn trash_pins(&mut self, ids: &[String], by: &str) -> Result<(Vec<Pin>, Vec<Edge>)> {
        let mut pins = Vec::new();
        let mut edges: Vec<Edge> = Vec::new();
        let mut kids_inside = Vec::new();
        let mut kids = std::collections::BTreeMap::new();
        // Subpins first, while they're still on their card.
        let mut all: Vec<String> = Vec::new();
        for id in ids {
            for i in self.subs(id).into_iter().chain([id.clone()]) {
                if !all.contains(&i) {
                    all.push(i);
                }
            }
        }
        for id in &all {
            if self.pin(id).is_none() {
                continue;
            }
            for e in self.edges.iter().filter(|x| &x.from == id || &x.to == id) {
                if !edges.iter().any(|k| k.id == e.id) {
                    edges.push(e.clone());
                }
            }
            let inside: Vec<String> = self.pins.iter().filter(|p| p.parent.as_deref() == Some(id)).map(|p| p.id.clone()).collect();
            let p = self.remove_pin(id)?;
            for k in inside {
                if let Some(kp) = self.pin(&k) {
                    let mut kp = kp.clone();
                    kp.parent = Some(p.id.clone());
                    kids_inside.push(kp);
                    kids.insert(k, p.id.clone());
                }
            }
            pins.push(p);
        }
        edges.sort_by(|a, b| a.id.cmp(&b.id));
        if !pins.is_empty() {
            let entry = TrashEntry { id: self.next_id("t"), at: now_ms(), by: opt(by.to_string()), pins: pins.clone(), edges: edges.clone(), kids };
            self.trash.push(entry);
            self.prune_trash();
        }
        // Undo needs the folders' pins as they were inside.
        let mut undo = kids_inside;
        undo.extend(pins);
        Ok((undo, edges))
    }

    /// Puts a removal from the trash back on the board: its pins (where they were), its strings
    /// (where both ends exist) and the pins that were in its folders (if they haven't moved
    /// into another folder since).
    pub fn restore_trash(&mut self, entry: &str) -> Result<Vec<String>> {
        let i = self.trash.iter().position(|t| t.id == entry).ok_or_else(|| Error(format!("'{entry}' isn't in the trash")))?;
        let t = self.trash.remove(i);
        let now = now_ms();
        self.deleted.insert(t.id.clone(), now);
        let mut back = Vec::new();
        for mut p in t.pins {
            if self.pin(&p.id).is_some() {
                continue;
            }
            // Newer than the removal, or syncing would take the removal as the latest change.
            p.updated = now.max(self.deleted.remove(&p.id).unwrap_or(0) + 1);
            back.push(p.id.clone());
            self.pins.push(p);
        }
        for (kid, folder) in &t.kids {
            let outer = self.pin(folder).and_then(|f| f.parent.clone());
            if let Some(k) = self.pins.iter_mut().find(|p| &p.id == kid) {
                if k.parent == outer {
                    k.parent = Some(folder.clone());
                    k.updated = now;
                }
            }
        }
        for mut e in t.edges {
            if self.edges.iter().any(|x| x.id == e.id) || self.pin(&e.from).is_none() || self.pin(&e.to).is_none() {
                continue;
            }
            e.updated = now.max(self.deleted.remove(&e.id).unwrap_or(0) + 1);
            self.edges.push(e);
        }
        self.repair();
        Ok(back)
    }

    /// Deletes trash entries for good (`None`: empties the trash). Returns how many went.
    pub fn purge_trash(&mut self, entries: Option<&[String]>) -> usize {
        let now = now_ms();
        let before = self.trash.len();
        let deleted = &mut self.deleted;
        self.trash.retain(|t| {
            let go = entries.is_none_or(|ids| ids.contains(&t.id));
            if go {
                deleted.insert(t.id.clone(), now);
            }
            !go
        });
        before - self.trash.len()
    }

    /// Drops removals older than [`TRASH_DAYS`] and the oldest beyond [`TRASH_MAX`].
    fn prune_trash(&mut self) {
        let cutoff = now_ms().saturating_sub(TRASH_DAYS * 24 * 3600 * 1000);
        self.trash.retain(|t| t.at >= cutoff);
        if self.trash.len() > TRASH_MAX {
            let extra = self.trash.len() - TRASH_MAX;
            self.trash.drain(..extra);
        }
    }

    /// Draws a line between two pins (no duplicates; returns the existing one).
    /// On an existing line, a label replaces the old one and an empty label removes it;
    /// `None` leaves it as it is.
    pub fn connect(&mut self, a: &str, b: &str, label: Option<String>) -> Result<Edge> {
        let a = self.find_id(a)?;
        let b = self.find_id(b)?;
        if a == b {
            return err("a pin can't connect to itself");
        }
        let given = label.is_some();
        let label = label.and_then(opt);
        if let Some(e) = self.edges.iter_mut().find(|e| (e.from == a && e.to == b) || (e.from == b && e.to == a)) {
            if given && e.label != label {
                e.label = label;
                e.updated = now_ms();
            }
            return Ok(e.clone());
        }
        let edge = Edge { id: self.next_id("e"), from: a, to: b, label, arrow: Arrow::None, updated: now_ms() };
        self.edges.push(edge.clone());
        Ok(edge)
    }

    /// Gives the line between two pins arrowheads (`To`: pointing at `b`), or takes them away.
    pub fn set_arrow(&mut self, a: &str, b: &str, arrow: Arrow) -> Result<Edge> {
        let (a, b) = (self.find_id(a)?, self.find_id(b)?);
        for e in &mut self.edges {
            let arrow = match (e.from == a && e.to == b, e.from == b && e.to == a) {
                (true, _) => arrow,
                (_, true) => arrow.flipped(),
                _ => continue,
            };
            if e.arrow != arrow {
                e.arrow = arrow;
                e.updated = now_ms();
            }
            return Ok(e.clone());
        }
        err("these pins aren't connected")
    }

    /// Removes the line between two pins, or a line by id.
    pub fn disconnect(&mut self, a: &str, b: Option<&str>) -> Result<Edge> {
        let idx = match b {
            None => self.edges.iter().position(|e| e.id == a),
            Some(b) => {
                let a = self.find_id(a)?;
                let b = self.find_id(b)?;
                self.edges.iter().position(|e| (e.from == a && e.to == b) || (e.from == b && e.to == a))
            }
        };
        match idx {
            Some(i) => {
                let e = self.edges.remove(i);
                self.deleted.insert(e.id.clone(), now_ms());
                Ok(e)
            }
            None => err("no such line"),
        }
    }

    /// Puts exact versions of pins and lines back (undo / redo in the app): `pins` and `edges`
    /// replace the ones with the same id (or come back if they're gone), `drop_pins` and
    /// `drop_edges` are removed. Only the named ids are touched, so changes made meanwhile to
    /// other pins (by the CLI or Claude) stay.
    pub fn put_back(&mut self, pins: Vec<Pin>, drop_pins: &[String], edges: Vec<Edge>, drop_edges: &[String]) {
        // An undo is a new change: stamp it now, or syncing would take the older copy elsewhere as newer.
        let now = now_ms();
        for e in self.edges.iter().filter(|e| drop_edges.contains(&e.id) || drop_pins.contains(&e.from) || drop_pins.contains(&e.to)) {
            self.deleted.insert(e.id.clone(), now);
        }
        for p in self.pins.iter().filter(|p| drop_pins.contains(&p.id)) {
            self.deleted.insert(p.id.clone(), now);
        }
        self.pins.retain(|p| !drop_pins.contains(&p.id));
        self.edges.retain(|e| !drop_edges.contains(&e.id) && !drop_pins.contains(&e.from) && !drop_pins.contains(&e.to));
        // Undoing a removal takes it out of the trash too.
        let back: std::collections::HashSet<&str> = pins.iter().map(|p| p.id.as_str()).collect();
        let deleted = &mut self.deleted;
        self.trash.retain(|t| {
            let undone = t.pins.iter().any(|p| back.contains(p.id.as_str()));
            if undone {
                deleted.insert(t.id.clone(), now);
            }
            !undone
        });
        for mut p in pins {
            p.updated = now;
            self.deleted.remove(&p.id);
            match self.pins.iter_mut().find(|x| x.id == p.id) {
                Some(x) => *x = p,
                None => self.pins.push(p),
            }
        }
        for mut e in edges {
            e.updated = now;
            self.deleted.remove(&e.id);
            match self.edges.iter_mut().find(|x| x.id == e.id) {
                Some(x) => *x = e,
                None => self.edges.push(e),
            }
        }
        self.repair();
    }

    /// Takes in another copy of this board (from the server or another device): for every pin and
    /// line the newer change wins, a removal counts as a change, and the result is the same whichever
    /// copy merges into which. Device clocks decide "newer", so they should be roughly right.
    /// The board's content without its save counters (`rev`, `updated`): equal keys mean nothing
    /// worth saving or syncing changed.
    pub fn content_key(&self) -> String {
        let mut v = serde_json::to_value(self).unwrap_or_default();
        if let Some(o) = v.as_object_mut() {
            o.remove("rev");
            o.remove("updated");
        }
        v.to_string()
    }

    pub fn merge(&mut self, other: &Board) {
        // Removals: keep the latest time each id was removed.
        for (id, t) in &other.deleted {
            let e = self.deleted.entry(id.clone()).or_insert(0);
            *e = (*e).max(*t);
        }
        let mine: std::collections::HashMap<String, Pin> = self.pins.drain(..).map(|p| (p.id.clone(), p)).collect();
        let theirs: std::collections::HashMap<&str, &Pin> = other.pins.iter().map(|p| (p.id.as_str(), p)).collect();
        let mut ids: Vec<&str> = mine.keys().map(String::as_str).chain(theirs.keys().copied()).collect();
        ids.sort_unstable();
        ids.dedup();
        let mut pins = Vec::with_capacity(ids.len());
        for id in ids {
            let pick = match (mine.get(id), theirs.get(id)) {
                (Some(a), Some(b)) => newer_pin(a, b).clone(),
                (Some(a), None) => a.clone(),
                (None, Some(b)) => (*b).clone(),
                (None, None) => continue,
            };
            if self.deleted.get(id).is_some_and(|&t| t >= pick.updated) {
                continue;
            }
            self.deleted.remove(id);
            pins.push(pick);
        }
        // Keep the usual order (by creation), so files and rendering stay stable.
        pins.sort_by(|a, b| a.created.cmp(&b.created).then_with(|| a.id.cmp(&b.id)));
        self.pins = pins;

        let mine: std::collections::HashMap<String, Edge> = self.edges.drain(..).map(|e| (e.id.clone(), e)).collect();
        let theirs: std::collections::HashMap<&str, &Edge> = other.edges.iter().map(|e| (e.id.as_str(), e)).collect();
        let mut ids: Vec<&str> = mine.keys().map(String::as_str).chain(theirs.keys().copied()).collect();
        ids.sort_unstable();
        ids.dedup();
        let mut edges = Vec::with_capacity(ids.len());
        for id in ids {
            let pick = match (mine.get(id), theirs.get(id)) {
                (Some(a), Some(b)) => {
                    if (b.updated, tie(*b)) > (a.updated, tie(a)) { (*b).clone() } else { a.clone() }
                }
                (Some(a), None) => a.clone(),
                (None, Some(b)) => (*b).clone(),
                (None, None) => continue,
            };
            if self.deleted.get(id).is_some_and(|&t| t >= pick.updated) {
                continue;
            }
            self.deleted.remove(id);
            edges.push(pick);
        }
        self.edges = edges;
        // The same line twice (made on two devices): keep one.
        let mut seen = std::collections::HashSet::new();
        self.edges.retain(|e| {
            let key = if e.from < e.to { (e.from.clone(), e.to.clone()) } else { (e.to.clone(), e.from.clone()) };
            seen.insert(key)
        });

        // Trash: both copies' removals, minus the ones restored or purged anywhere.
        for t in &other.trash {
            if !self.trash.iter().any(|x| x.id == t.id) {
                self.trash.push(t.clone());
            }
        }
        let deleted = &self.deleted;
        self.trash.retain(|t| !deleted.contains_key(&t.id));
        self.trash.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.id.cmp(&b.id)));
        self.prune_trash();

        if (other.meta_updated, &other.name) > (self.meta_updated, &self.name) {
            self.name = other.name.clone();
            self.ai_share = other.ai_share;
            self.sub_of = other.sub_of.clone();
            self.meta_updated = other.meta_updated;
        }
        self.next = self.next.max(other.next);
        self.created = self.created.min(other.created);
        self.updated = self.updated.max(other.updated);
        self.repair();
    }

    /// Forgets removals older than `max_age_ms` (a device offline for longer than that could bring
    /// such a pin back).
    pub fn prune_deleted(&mut self, max_age_ms: u64) {
        let cutoff = now_ms().saturating_sub(max_age_ms);
        self.deleted.retain(|_, t| *t >= cutoff);
    }

    /// Sets what AI assistants may do with a pin (the user's choice; the MCP server never calls this).
    pub fn set_ai(&mut self, id: &str, rule: AiRule) -> Result<Pin> {
        let p = self.pin_mut(id)?;
        p.ai = rule;
        p.updated = now_ms();
        Ok(p.clone())
    }

    /// Sets, changes or takes away a pin's reminder.
    pub fn set_reminder(&mut self, id: &str, remind: Option<Remind>) -> Result<Pin> {
        let remind = remind.map(Remind::checked).transpose()?;
        let p = self.pin_mut(id)?;
        p.remind = remind;
        p.updated = now_ms();
        Ok(p.clone())
    }

    /// The strictest AI rule on a pin, the card it's stuck to and the folders around it.
    pub fn ai_rule(&self, id: &str) -> AiRule {
        let mut rule = AiRule::Open;
        let mut cur = self.pin(id);
        for _ in 0..64 {
            let Some(p) = cur else { break };
            rule = rule.max(p.ai);
            cur = p.on.as_deref().or(p.parent.as_deref()).and_then(|f| self.pin(f));
        }
        rule
    }

    /// The board as an AI assistant may see it: hidden pins (and their strings) left out.
    pub fn ai_view(&self) -> Board {
        let mut b = self.clone();
        let gone: std::collections::HashSet<String> =
            self.pins.iter().filter(|p| self.ai_rule(&p.id) == AiRule::Hidden).map(|p| p.id.clone()).collect();
        b.pins.retain(|p| !gone.contains(&p.id));
        b.edges.retain(|e| !gone.contains(&e.from) && !gone.contains(&e.to));
        // The trash isn't for AI: it can hold pins hidden from it.
        b.trash.clear();
        b
    }

    /// Sanity fixes after loading a file someone edited by hand.
    pub fn repair(&mut self) {
        let ids: std::collections::HashSet<String> = self.pins.iter().map(|p| p.id.clone()).collect();
        let folders: std::collections::HashSet<String> =
            self.pins.iter().filter(|p| p.kind == Kind::Folder).map(|p| p.id.clone()).collect();
        for p in self.pins.iter_mut() {
            if p.parent.as_ref().is_some_and(|f| !folders.contains(f) || *f == p.id) {
                p.parent = None;
            }
        }
        // Subpins: on a card that exists and isn't one itself, and wherever that card is.
        if self.pins.iter().any(|p| p.on.is_some()) {
            let on: std::collections::HashMap<String, String> = self
                .pins
                .iter()
                .filter(|p| p.kind != Kind::Folder)
                .filter_map(|p| Some((p.id.clone(), p.on.clone().filter(|h| ids.contains(h) && !folders.contains(h))?)))
                .collect();
            let root = |id: &str| {
                let mut cur = on.get(id)?;
                for _ in 0..64 {
                    match on.get(cur) {
                        Some(up) => cur = up,
                        None => return Some(cur.clone()),
                    }
                }
                None // stuck to each other in a circle
            };
            let parents: std::collections::HashMap<String, Option<String>> = self.pins.iter().map(|p| (p.id.clone(), p.parent.clone())).collect();
            for p in self.pins.iter_mut().filter(|p| p.on.is_some()) {
                p.on = root(&p.id);
                if let Some(h) = &p.on {
                    p.parent = parents.get(h).cloned().flatten();
                    p.inbox = false;
                }
            }
        }
        self.edges.retain(|e| ids.contains(&e.from) && ids.contains(&e.to) && e.from != e.to);
        let max = self
            .pins
            .iter()
            .map(|p| p.id.as_str())
            .chain(self.edges.iter().map(|e| e.id.as_str()))
            .chain(self.trash.iter().map(|t| t.id.as_str()))
            .chain(self.trash.iter().flat_map(|t| t.pins.iter().map(|p| p.id.as_str())))
            .filter_map(|i| i.get(1..).and_then(|n| n.parse::<u64>().ok()))
            .max()
            .unwrap_or(0);
        self.next = self.next.max(max + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_follow_the_pins_and_survive_old_versions() {
        let mut b = Board::new("b", "B");
        let mut pin = |t: &str| b.add_pin(NewPin { kind: Some(Kind::Note), text: t.into(), ..Default::default() }).unwrap().id;
        let (x, y) = (pin("x"), pin("y"));
        b.connect(&x, &y, None).unwrap();
        assert!(!serde_json::to_string(&b).unwrap().contains("arrow"), "plain strings are saved as before");
        assert_eq!(b.set_arrow(&x, &y, Arrow::To).unwrap().arrow, Arrow::To);
        assert_eq!(b.set_arrow(&y, &x, Arrow::To).unwrap().arrow, Arrow::From, "seen from the other pin");
        assert_eq!(b.connect(&y, &x, Some("l".into())).unwrap().arrow, Arrow::From, "a label keeps the arrow");
        // A version without arrows hands the same line back without its arrow: it stays.
        let mut old = b.clone();
        old.edges[0].arrow = Arrow::None;
        let (mut m, mut n) = (b.clone(), old.clone());
        m.merge(&old);
        n.merge(&b);
        assert_eq!((m.edges[0].arrow, n.edges[0].arrow), (Arrow::From, Arrow::From));
        // An arrow from the future is a plain string, not a broken board.
        let e: Edge = serde_json::from_str(r#"{"id":"e1","from":"a","to":"b","arrow":"wavy"}"#).unwrap();
        assert!(e.arrow.is_none());
    }

    fn note(b: &mut Board, t: &str, on: Option<&str>) -> String {
        b.add_pin(NewPin { kind: Some(Kind::Note), text: t.into(), on: on.map(String::from), ..Default::default() }).unwrap().id
    }

    #[test]
    fn subpins_go_where_their_card_goes() {
        let mut b = Board::new("b", "B");
        let card = note(&mut b, "card", None);
        assert!(!serde_json::to_string(&b).unwrap().contains("\"on\""), "boards without subpins are saved as before");
        let (s1, s2) = (note(&mut b, "one", Some("card")), note(&mut b, "two", Some("one")));
        assert_eq!(b.pin(&s2).unwrap().on.as_deref(), Some(card.as_str()), "on a subpin means on its card");
        let was = b.pin(&s1).unwrap().clone();
        let c = b.pin(&card).unwrap().clone();
        assert!(was.y > c.y && was.x == c.x, "older versions show it below the card");
        b.move_pin(&card, c.x + 100.0, c.y + 50.0).unwrap();
        assert_eq!((b.pin(&s1).unwrap().x, b.pin(&s1).unwrap().y), (was.x + 100.0, was.y + 50.0));
        // Into a folder, and moved with it (once, not twice).
        let f = b.make_folder("F", &[card.clone(), s1.clone()], None).unwrap();
        assert!([&card, &s1, &s2].iter().all(|i| b.pin(i).unwrap().parent.as_ref() == Some(&f.id)));
        assert_eq!(b.pin(&s1).unwrap().on.as_ref(), Some(&card), "picked together, it stays on");
        let y = b.pin(&s1).unwrap().y;
        b.move_pin(&f.id, f.x, f.y + 10.0).unwrap();
        assert_eq!(b.pin(&s1).unwrap().y, y + 10.0);
        b.set_folded(&f.id, true).unwrap();
        assert!(b.hidden(&s1));
        b.set_parent(&card, None).unwrap();
        assert!(!b.hidden(&s1) && b.pin(&s2).unwrap().parent.is_none());
        // A folder makes room for them.
        let (g, h0) = { let g = b.make_folder("G", &[card.clone()], None).unwrap(); (g.id, g.h.unwrap()) };
        for t in ["3", "4", "5"] { note(&mut b, t, Some(&card)); }
        assert!(b.pin(&g).unwrap().h.unwrap() > h0 + 60.0);
        b.remove_pin(&g).unwrap();
        // Off the card: by hand, by moving it, by putting it in a folder.
        let off = b.set_on(&s1, None).unwrap();
        assert!(off.on.is_none() && !b.space(b.pin(&card).unwrap()).overlaps(&off.rect(), 0.0));
        b.set_on(&s1, Some(&card)).unwrap();
        assert!(b.move_pin(&s1, 5.0, 6.0).unwrap().on.is_none());
        b.set_on(&s1, Some(&card)).unwrap();
        let p = b.set_parent(&s1, Some(&f.id)).unwrap();
        assert!(p.on.is_none() && p.parent == Some(f.id.clone()));
        // Sticking a card with subpins to another takes them over; folders don't take part.
        let other = note(&mut b, "other", None);
        b.set_on(&card, Some(&other)).unwrap();
        assert!(b.subs(&other).starts_with(&[card.clone(), s2.clone()]) && b.subs(&card).is_empty());
        assert!(b.set_on(&f.id, Some(&other)).is_err() && b.set_on(&other, Some(&f.id)).is_err() && b.set_on(&other, Some(&other)).is_err());
        assert!(b.set_on(&other, Some(&card)).is_err(), "not on its own subpin");
    }

    #[test]
    fn subpins_are_trashed_and_restored_with_their_card() {
        let mut b = Board::new("b", "B");
        let card = note(&mut b, "card", None);
        let sub = note(&mut b, "sub", Some(&card));
        let other = note(&mut b, "other", None);
        b.connect(&sub, &other, None).unwrap();
        let before = b.clone();
        let (gone, edges) = b.trash_pins(&[card.clone()], "app").unwrap();
        assert_eq!((gone.len(), edges.len(), b.pins.len(), b.trash.len()), (2, 1, 1, 1));
        assert!(gone.iter().any(|p| p.id == sub && p.on.as_ref() == Some(&card)));
        let entry = b.trash[0].id.clone();
        b.restore_trash(&entry).unwrap();
        assert_eq!(b.subs(&card), vec![sub.clone()]);
        assert_eq!(b.edges.len(), 1);
        // Undo in the app.
        let (gone, edges) = b.trash_pins(&[card.clone(), sub.clone()], "app").unwrap();
        assert_eq!(gone.len(), 2);
        b.put_back(gone, &[], edges, &[]);
        assert_eq!((b.subs(&card), b.pins.len(), b.trash.len()), (vec![sub.clone()], before.pins.len(), 0));
        // A version without subpins removes only the card: the subpin stays, as an ordinary pin.
        b.remove_pin(&card).unwrap();
        assert!(b.pin(&sub).unwrap().on.is_none());
    }

    #[test]
    fn subpins_survive_syncing_and_nonsense() {
        let mut a = Board::new("b", "B");
        let (x, y, z) = (note(&mut a, "x", None), note(&mut a, "y", None), note(&mut a, "z", None));
        let mut b = a.clone();
        // At the same time: y onto x here, x onto z there.
        a.set_on(&y, Some(&x)).unwrap();
        b.set_on(&x, Some(&z)).unwrap();
        let (mut m, mut n) = (a.clone(), b.clone());
        m.merge(&b);
        n.merge(&a);
        assert_eq!(m.pins, n.pins, "both devices end up the same");
        let mut subs = m.subs(&z);
        subs.sort();
        let mut want = vec![x.clone(), y.clone()];
        want.sort();
        assert_eq!(subs, want);
        // Onto each other: neither, rather than both lost.
        for p in m.pins.iter_mut() {
            p.on = if p.id == x { Some(y.clone()) } else if p.id == y { Some(x.clone()) } else { Some("gone".into()) };
        }
        m.repair();
        assert!(m.pins.iter().all(|p| p.on.is_none()));
    }

    #[test]
    fn a_cards_ai_rule_covers_its_subpins() {
        let mut b = Board::new("b", "B");
        let card = note(&mut b, "card", None);
        let sub = note(&mut b, "secret", Some(&card));
        b.set_ai(&card, AiRule::Hidden).unwrap();
        assert_eq!(b.ai_rule(&sub), AiRule::Hidden);
        assert!(b.ai_view().pins.is_empty());
        b.set_ai(&card, AiRule::Open).unwrap();
        b.set_ai(&sub, AiRule::Hidden).unwrap();
        assert_eq!(b.ai_view().pins.len(), 1);
    }
}
