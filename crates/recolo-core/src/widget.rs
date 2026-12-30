//! What the homescreen widgets (packaging/android/Widgets.kt) show and change.

use crate::{err, Board, Kind, Pin, PinPatch, Result, Store};
use serde::Serialize;

/// A board as a widget draws it: whole cards, those in folded folders and the tray left out.
#[derive(Serialize, Debug)]
pub struct Scene {
    pub name: String,
    /// Folders first (they lie under what's in them).
    pub cards: Vec<Card>,
    /// Strings, as pairs of indexes into `cards`.
    pub lines: Vec<(usize, usize)>,
}

#[derive(Serialize, Debug, Default)]
pub struct Card {
    pub id: String,
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    /// Estimated; notes are measured where they're drawn.
    pub h: f64,
    pub title: String,
    pub text: String,
    pub color: String,
    pub url: String,
    /// Its picture, as a path on this device ("" when there is none, or it isn't here yet).
    pub picture: String,
    pub folded: bool,
    /// An alarm's time ("6:30"), else "".
    pub clock: String,
}

/// A pin to choose for a widget.
#[derive(Serialize, Debug)]
pub struct Choice {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub checklist: bool,
}

/// `- [x] Milk` → (true, "Milk"), as the page reads it.
pub fn check_box(line: &str) -> Option<(bool, &str)> {
    let l = line.trim_start();
    let l = l.strip_prefix("- [").or_else(|| l.strip_prefix("* ["))?;
    let on = match l.chars().next()? {
        ' ' => false,
        'x' | 'X' => true,
        _ => return None,
    };
    Some((on, l[1..].strip_prefix(']')?.trim()))
}

fn card(store: &Store, board: &str, p: &Pin) -> Card {
    let r = p.rect();
    let picture = p.asset.as_deref().filter(|_| matches!(p.kind, Kind::Image | Kind::Link)).and_then(|a| store.asset_path(board, a));
    Card {
        id: p.id.clone(),
        kind: p.kind.name().into(),
        x: r.x,
        y: r.y,
        w: r.w,
        h: r.h,
        title: if p.kind == Kind::Note { p.title.clone() } else { p.label() },
        text: p.text.clone(),
        color: p.color.clone().unwrap_or_default(),
        url: p.url.clone().unwrap_or_default(),
        picture: picture.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
        folded: p.folded,
        clock: p.remind.as_ref().filter(|r| r.clock).and_then(|r| r.at.split('T').nth(1)).map(|t| t.strip_prefix('0').unwrap_or(t).to_string()).unwrap_or_default(),
    }
}

pub fn scene(store: &Store, board: &str) -> Result<Scene> {
    let b = store.load(board)?;
    let pins = b.on_show();
    let at = |id: &str| pins.iter().position(|p| p.id == id);
    Ok(Scene {
        lines: b.edges.iter().filter_map(|e| Some((at(&e.from)?, at(&e.to)?))).collect(),
        cards: pins.iter().map(|p| card(store, board, p)).collect(),
        name: b.name.clone(),
    })
}

/// The pins a widget can show: notes, links and pictures, the ones changed last first.
pub fn choices(store: &Store, board: &str) -> Result<Vec<Choice>> {
    let b: Board = store.load(board)?;
    let mut pins: Vec<&Pin> = b
        .pins
        .iter()
        .filter(|p| matches!(p.kind, Kind::Note | Kind::Link | Kind::Image) && !b.in_tray(&p.id) && !p.remind.as_ref().is_some_and(|r| r.clock) && p.board_ref().is_none())
        .collect();
    pins.sort_by_key(|p| std::cmp::Reverse(p.updated));
    Ok(pins.iter().map(|p| Choice { id: p.id.clone(), kind: p.kind.name().into(), label: p.label(), checklist: p.text.lines().any(|l| check_box(l).is_some()) }).collect())
}

pub fn pin(store: &Store, board: &str, id: &str) -> Result<Card> {
    match store.load(board)?.pin(id) {
        Some(p) => Ok(card(store, board, p)),
        None => err(format!("no pin '{id}'")),
    }
}

/// Ticks a box of a checklist. `line` and `said` are what the widget showed; when the note changed
/// since, the box with the same words is ticked, and none if they're gone.
pub fn tick(store: &Store, board: &str, id: &str, line: usize, said: &str, on: bool) -> Result<()> {
    store.update(board, |b| {
        let Some(p) = b.pin(id) else { return err(format!("no pin '{id}'")) };
        let mut lines: Vec<String> = p.text.split('\n').map(String::from).collect();
        let is = |l: &String| check_box(l).is_some_and(|(_, t)| t == said);
        let n = if lines.get(line).is_some_and(is) { Some(line) } else { lines.iter().position(is) };
        let Some(n) = n else { return err("that line isn't there any more") };
        let l = &mut lines[n];
        let at = l.find('[').unwrap_or(0) + 1;
        l.replace_range(at..at + 1, if on { "x" } else { " " });
        b.update_pin(id, PinPatch { text: Some(lines.join("\n")), ..Default::default() })?;
        Ok(())
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ops, NewPin};

    #[test]
    fn boxes() {
        assert_eq!(check_box("- [ ] Milk"), Some((false, "Milk")));
        assert_eq!(check_box("  * [X]  Ünï "), Some((true, "Ünï")));
        assert_eq!(check_box("- [?] no"), None);
        assert_eq!(check_box("- [é"), None);
        assert_eq!(check_box("Milk"), None);
    }

    #[test]
    fn ticks_the_line_that_was_shown() {
        let dir = std::env::temp_dir().join(format!("recolo-widget-{}", std::process::id()));
        let s = Store::open(&dir).unwrap();
        let b = s.create("Kitchen").unwrap().id;
        let new = |text: &str| serde_json::from_value::<NewPin>(serde_json::json!({ "kind": "note", "text": text, "x": 0, "y": 0 })).unwrap();
        let id = ops::add_pin(&s, &b, new("Shopping\n- [ ] Milk\n- [ ] Bread"), "app").unwrap().pin.unwrap().id;
        let text = || s.load(&b).unwrap().pin(&id).unwrap().text.clone();
        tick(&s, &b, &id, 1, "Milk", true).unwrap();
        assert_eq!(text(), "Shopping\n- [x] Milk\n- [ ] Bread");
        tick(&s, &b, &id, 1, "Bread", true).unwrap(); // moved since
        assert_eq!(text(), "Shopping\n- [x] Milk\n- [x] Bread");
        tick(&s, &b, &id, 1, "Milk", false).unwrap();
        assert_eq!(text(), "Shopping\n- [ ] Milk\n- [x] Bread");
        assert!(tick(&s, &b, &id, 1, "Eggs", true).is_err());
        assert_eq!(choices(&s, &b).unwrap().iter().map(|c| (c.label.as_str(), c.checklist)).collect::<Vec<_>>(), [("Shopping", true)]);
        let sc = scene(&s, &b).unwrap();
        assert_eq!((sc.name.as_str(), sc.cards.len()), ("Kitchen", 1));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
