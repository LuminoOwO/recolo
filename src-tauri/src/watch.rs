//! Watches the data folder and tells the window when a board changes on disk
//! (the `recolo` command, Claude through MCP, a sync tool, or the app itself).

use notify::{RecursiveMode, Watcher};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

/// Which board a changed path belongs to: `<root>/boards/<id>/board.json`.
fn board_of(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root.join("boards")).ok()?;
    let mut parts = rel.components();
    let id = parts.next()?.as_os_str().to_string_lossy().to_string();
    let file = parts.next()?.as_os_str().to_string_lossy().to_string();
    (file == "board.json" && !id.starts_with('.')).then_some(id)
}

pub fn start(app: AppHandle, root: PathBuf) {
    std::thread::spawn(move || {
        let (tx, rx) = mpsc::channel::<notify::Result<notify::Event>>();
        let mut watcher = match notify::recommended_watcher(tx) {
            Ok(w) => w,
            Err(err) => {
                eprintln!("Recolo: can't watch {}: {err}", root.display());
                return;
            }
        };
        let boards = root.join("boards");
        if let Err(err) = watcher.watch(&boards, RecursiveMode::Recursive) {
            eprintln!("Recolo: can't watch {}: {err}", boards.display());
            return;
        }
        // Writes come in bursts (temp file + rename); tell the window once, a moment later.
        let mut pending: HashMap<String, Instant> = HashMap::new();
        let mut list_changed = false;
        loop {
            match rx.recv_timeout(Duration::from_millis(60)) {
                // Reads show up too (notify reports opens/closes): only real changes count, or listing
                // the boards would report "changed", list them again, and loop forever (the Boards
                // panel kept being rebuilt, restarting its close button's hover fade).
                Ok(Ok(ev)) if matches!(ev.kind, notify::EventKind::Access(_)) => {}
                Ok(Ok(ev)) => {
                    for p in &ev.paths {
                        if let Some(id) = board_of(&root, p) {
                            pending.insert(id, Instant::now());
                        } else if p.parent() == Some(boards.as_path()) {
                            list_changed = true;
                        }
                    }
                }
                Ok(Err(_)) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            let now = Instant::now();
            let ready: Vec<String> =
                pending.iter().filter(|(_, t)| now.duration_since(**t) > Duration::from_millis(80)).map(|(k, _)| k.clone()).collect();
            for id in ready {
                pending.remove(&id);
                let _ = app.emit("board-changed", &id);
            }
            if list_changed && pending.is_empty() {
                list_changed = false;
                let _ = app.emit("boards-changed", ());
            }
        }
        drop(watcher);
    });
}

#[cfg(test)]
mod tests {
    use super::board_of;
    use std::path::Path;

    #[test]
    fn finds_the_board() {
        let root = Path::new("/d");
        assert_eq!(board_of(root, Path::new("/d/boards/ideas/board.json")).as_deref(), Some("ideas"));
        assert_eq!(board_of(root, Path::new("/d/boards/ideas/.board.json.1.tmp")), None);
        assert_eq!(board_of(root, Path::new("/d/boards/ideas/assets/a.png")), None);
    }
}
