//! `recolo`: your boards from the terminal. Works while the app is open; it redraws by itself.

use clap::{Parser, Subcommand};
use recolo_core::{AiRule, Arrow, Board, Kind, NewPin, PinPatch, Remind, Repeat, Store};
use std::path::Path;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "recolo", version, about = "Pin and unpin things on your Recolo boards (no arguments: start the app)", long_about = None)]
struct Cli {
    /// Board name or id (default: the default board)
    #[arg(short, long, global = true)]
    board: Option<String>,
    /// Print JSON instead of text
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List boards
    Boards,
    /// Make, rename, delete or pick the default board
    Board {
        #[command(subcommand)]
        cmd: BoardCmd,
    },
    /// List the pins on a board
    Ls {
        /// Show folders with their pins indented
        #[arg(long)]
        tree: bool,
    },
    /// Add a pin
    Add {
        #[command(subcommand)]
        what: AddCmd,
    },
    /// Remove a pin (a folder's pins stay, out of the folder)
    Rm { pin: String },
    /// Move a pin: to a spot, into a folder or out of it, onto another pin or off it
    Mv {
        pin: String,
        /// x,y on the board
        #[arg(long, value_parser = parse_xy)]
        at: Option<(f64, f64)>,
        /// Folder to put it in
        #[arg(long = "in")]
        into: Option<String>,
        /// Take it out of its folder
        #[arg(long)]
        out: bool,
        /// Pin to stick it to, as a subpin (it moves and goes along with that one)
        #[arg(long, conflicts_with_all = ["at", "into", "out", "off"])]
        on: Option<String>,
        /// Take a subpin off its pin
        #[arg(long)]
        off: bool,
    },
    /// Change a pin's title, text, url, path or colour
    Edit {
        pin: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long, allow_hyphen_values = true)]
        text: Option<String>,
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        path: Option<String>,
        /// red, blue, green, yellow, purple, grey (empty: none)
        #[arg(long)]
        color: Option<String>,
        /// What AI assistants may do with it: open, read-only, hidden (folders pass it on)
        #[arg(long)]
        ai: Option<String>,
    },
    /// Draw a line between two pins
    Connect {
        a: String,
        b: String,
        #[arg(long)]
        label: Option<String>,
        /// Arrowheads: to (points at the second pin), from, both or none
        #[arg(long)]
        arrow: Option<String>,
    },
    /// Remove the line between two pins
    Disconnect { a: String, b: String },
    /// Fold a folder away into one card
    Fold { folder: String },
    /// Unfold a folder
    Unfold { folder: String },
    /// Be reminded of a pin on your devices: at a time ("2027-01-31 08:00"), or --off
    Remind {
        pin: String,
        at: Option<String>,
        /// once, daily, weekdays, weekly, monthly, yearly
        #[arg(long, default_value = "once")]
        repeat: String,
        /// Ring like an alarm clock until someone reacts
        #[arg(long)]
        loud: bool,
        /// Take the reminder away
        #[arg(long, conflicts_with = "at")]
        off: bool,
    },
    /// Find pins on all boards (or the one given with -b)
    Search { words: Vec<String> },
    /// Save a board with its pictures as one file (default: "<name>.recolo" here)
    Export {
        /// The file to write
        file: Option<String>,
        /// Replace the file if it exists
        #[arg(long)]
        force: bool,
    },
    /// Make a new board from an exported file
    Import { file: String },
    /// Show where the boards are saved
    Path,
}

#[derive(Subcommand)]
enum BoardCmd {
    /// Make a board
    New { name: String },
    /// Rename a board
    Rename { board: String, name: String },
    /// Move a board to the trash folder
    Rm { board: String },
    /// Make this the board `recolo` uses without -b
    Default { board: String },
    /// Share a board with AI assistants (the MCP server), or stop sharing it: on / off
    Share { board: String, on_off: String },
}

#[derive(clap::Args)]
struct Common {
    /// Title shown on the pin
    #[arg(long)]
    title: Option<String>,
    /// Folder to put it in
    #[arg(long = "in")]
    into: Option<String>,
    /// Pin to stick it to, as a subpin
    #[arg(long, conflicts_with_all = ["into", "at"])]
    on: Option<String>,
    /// x,y on the board (default: a free spot)
    #[arg(long, value_parser = parse_xy)]
    at: Option<(f64, f64)>,
    /// Pushpin colour: red, blue, green, yellow, purple, grey
    #[arg(long)]
    color: Option<String>,
}

#[derive(Subcommand)]
enum AddCmd {
    /// A pin that shows another board: one that exists, or a new sub-board
    Board {
        name: String,
        /// Make a new board as a part of this one
        #[arg(long)]
        new: bool,
        #[command(flatten)]
        c: Common,
    },
    /// A note (use "- [ ] thing" lines for a checklist)
    Note {
        #[arg(allow_hyphen_values = true)]
        text: String,
        #[command(flatten)]
        c: Common,
    },
    /// A web link
    Link {
        url: String,
        #[command(flatten)]
        c: Common,
    },
    /// A picture (copied into the board)
    Image {
        file: String,
        #[command(flatten)]
        c: Common,
    },
    /// A file on disk (the board keeps its path)
    File {
        file: String,
        #[command(flatten)]
        c: Common,
    },
    /// A folder on disk, opened in your file manager
    Dir {
        dir: String,
        #[command(flatten)]
        c: Common,
    },
    /// A board folder that pins can go into
    Folder {
        name: String,
        /// Pins to put in it right away
        pins: Vec<String>,
        #[arg(long, value_parser = parse_xy)]
        at: Option<(f64, f64)>,
    },
}

fn parse_xy(s: &str) -> Result<(f64, f64), String> {
    let (x, y) = s.split_once(',').ok_or("use x,y")?;
    Ok((x.trim().parse().map_err(|_| "bad x")?, y.trim().parse().map_err(|_| "bad y")?))
}

fn abs(p: &str) -> Result<String, String> {
    let path = Path::new(p);
    let full = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map_err(|e| e.to_string())?.join(path)
    };
    let full = full.canonicalize().unwrap_or(full);
    Ok(full.to_string_lossy().to_string())
}

/// Starts the Recolo app if it's installed: `recolo-app` beside this program, else on the PATH.
/// `None`: there's no app here (only the command line), so show the help instead.
fn start_app() -> Option<ExitCode> {
    let name = if cfg!(windows) { "recolo-app.exe" } else { "recolo-app" };
    let beside = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(name))).filter(|p| p.is_file());
    let on_path = || std::env::var_os("PATH").and_then(|paths| std::env::split_paths(&paths).map(|d| d.join(name)).find(|p| p.is_file()));
    let app = beside.or_else(on_path)?;
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = std::process::Command::new(&app).exec();
        eprintln!("recolo: can't start {}: {err}", app.display());
        Some(ExitCode::FAILURE)
    }
    #[cfg(not(unix))]
    {
        match std::process::Command::new(&app).spawn() {
            Ok(_) => Some(ExitCode::SUCCESS),
            Err(e) => {
                eprintln!("recolo: can't start {}: {e}", app.display());
                Some(ExitCode::FAILURE)
            }
        }
    }
}

/// A line between two pins as text.
fn dash(a: Arrow) -> &'static str {
    match a {
        Arrow::To => "→",
        Arrow::From => "←",
        Arrow::Both => "↔",
        Arrow::None => "—",
    }
}

fn main() -> ExitCode {
    // Like other Unix tools, end quietly when the reader goes away (`recolo ls | head`)
    // instead of panicking on "Broken pipe".
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    // Plain `recolo`: start the app (installed next to this command as `recolo-app`).
    if std::env::args_os().len() == 1 {
        if let Some(code) = start_app() {
            return code;
        }
    }
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("recolo: {e}");
            ExitCode::FAILURE
        }
    }
}

fn print_pin(json: bool, b: &Board, id: &str, verb: &str) {
    let Some(p) = b.pin(id) else { return };
    if json {
        println!("{}", serde_json::to_string_pretty(p).unwrap_or_default());
    } else {
        println!("{verb} {} {} \"{}\" on {}", p.kind.name(), p.id, p.label(), b.name);
    }
}

fn run(cli: Cli) -> Result<(), String> {
    let store = Store::open_default().map_err(|e| e.to_string())?;
    let s = &store;
    let json = cli.json;
    let board = || s.resolve(cli.board.as_deref()).map_err(|e| e.to_string());
    let update = |f: &mut dyn FnMut(&mut Board) -> recolo_core::Result<String>| -> Result<(Board, String), String> {
        let id = board()?;
        s.update(&id, |b| f(b)).map_err(|e| e.to_string())
    };
    match cli.cmd {
        Cmd::Boards => {
            let list = s.list().map_err(|e| e.to_string())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&list).unwrap_or_default());
            } else if list.is_empty() {
                println!("No boards yet. `recolo add note \"...\"` makes one.");
            } else {
                for b in list {
                    let tray = if b.inbox > 0 { format!(", {} waiting from Claude", b.inbox) } else { String::new() };
                    let ai = if b.ai_share { ", shared with AI" } else { "" };
                    let sub = b.sub_of.map(|p| format!(", part of {p}")).unwrap_or_default();
                    println!("{} {:<24} {} pins{tray}{ai}{sub}   ({})", if b.default { "*" } else { " " }, b.name, b.pins, b.id);
                }
            }
        }
        Cmd::Board { cmd } => match cmd {
            BoardCmd::New { name } => {
                let b = s.create(&name).map_err(|e| e.to_string())?;
                println!("Made board \"{}\" ({})", b.name, b.id);
            }
            BoardCmd::Rename { board, name } => {
                let id = s.resolve(Some(&board)).map_err(|e| e.to_string())?;
                let b = s.rename(&id, &name).map_err(|e| e.to_string())?;
                println!("Renamed to \"{}\"", b.name);
            }
            BoardCmd::Rm { board } => {
                let id = s.resolve(Some(&board)).map_err(|e| e.to_string())?;
                s.delete(&id).map_err(|e| e.to_string())?;
                println!("Moved board {id} to {}", s.root().join("trash").display());
            }
            BoardCmd::Default { board } => {
                let id = s.resolve(Some(&board)).map_err(|e| e.to_string())?;
                s.set_default(&id).map_err(|e| e.to_string())?;
                println!("Default board: {id}");
            }
            BoardCmd::Share { board, on_off } => {
                let share = match on_off.to_lowercase().as_str() {
                    "on" | "yes" | "true" | "1" => true,
                    "off" | "no" | "false" | "0" => false,
                    other => return Err(format!("say on or off, not '{other}'")),
                };
                let id = s.resolve(Some(&board)).map_err(|e| e.to_string())?;
                let (b, _) = s
                    .update(&id, |b| {
                        b.set_ai_share(share);
                        Ok(())
                    })
                    .map_err(|e| e.to_string())?;
                println!("{} is {} AI assistants", b.name, if share { "shared with" } else { "no longer shared with" });
            }
        },
        Cmd::Ls { tree } => {
            let b = s.load(&board()?).map_err(|e| e.to_string())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&b).unwrap_or_default());
                return Ok(());
            }
            println!("{} ({} pins, {} lines{})", b.name, b.pins.len(), b.edges.len(), if b.ai_share { ", shared with AI" } else { ", not shared with AI" });
            let line = |p: &recolo_core::Pin, indent: usize| {
                let extra = p.url.as_deref().or(p.path.as_deref()).map(|u| format!("  {u}")).unwrap_or_default();
                let state = match (p.kind, p.folded, p.inbox) {
                    (Kind::Folder, true, _) => " [folded]",
                    (_, _, true) => " [from Claude, not placed yet]",
                    _ => "",
                };
                let ai = match p.ai {
                    AiRule::Open => "",
                    AiRule::ReadOnly => " [read-only for AI]",
                    AiRule::Hidden => " [hidden from AI]",
                };
                let extra = match p.on.as_deref().and_then(|h| b.pin(h)) {
                    Some(h) if !tree => format!("{extra}  [on {}]", h.label()),
                    _ => extra,
                };
                let extra = match &p.remind {
                    Some(r) => format!("{extra}  [reminder: {}]", r.describe()),
                    None => extra,
                };
                println!("{}{:<5} {:<6} {}{state}{ai}{extra}", "  ".repeat(indent), p.id, p.kind.name(), p.label());
            };
            if tree {
                fn walk(b: &Board, parent: Option<&str>, depth: usize, line: &dyn Fn(&recolo_core::Pin, usize)) {
                    for p in b.pins.iter().filter(|p| p.parent.as_deref() == parent && p.on.is_none()) {
                        line(p, depth);
                        for s in b.pins.iter().filter(|s| s.on.as_ref() == Some(&p.id)) {
                            line(s, depth + 1);
                        }
                        if p.kind == Kind::Folder {
                            walk(b, Some(&p.id), depth + 1, line);
                        }
                    }
                }
                walk(&b, None, 0, &line);
            } else {
                for p in &b.pins {
                    line(p, 0);
                }
            }
            for e in &b.edges {
                let l = |id: &str| b.pin(id).map(|p| p.label()).unwrap_or_default();
                let label = e.label.as_deref().map(|l| format!(" ({l})")).unwrap_or_default();
                println!("  line {}: {} {} {}{label}", e.id, l(&e.from), dash(e.arrow), l(&e.to));
            }
        }
        Cmd::Add { what } => {
            let (mut new, common) = match what {
                AddCmd::Note { text, c } => (NewPin { kind: Some(Kind::Note), text: text.replace("\\n", "\n"), ..Default::default() }, Some(c)),
                AddCmd::Board { name, new, c } => {
                    let here = board()?;
                    let id = if new {
                        let made = s.create(&name).map_err(|e| e.to_string())?;
                        s.set_sub_of(&made.id, Some(&here)).map_err(|e| e.to_string())?;
                        made.id
                    } else {
                        s.resolve(Some(&name)).map_err(|e| e.to_string())?
                    };
                    if id == here {
                        return Err("a board can't show itself".into());
                    }
                    (NewPin { kind: Some(Kind::Link), url: Some(format!("{}{id}", recolo_core::BOARD_URL)), ..Default::default() }, Some(c))
                }
                AddCmd::Link { url, c } => {
                    let url = if url.contains("://") { url } else { format!("https://{url}") };
                    (NewPin { kind: Some(Kind::Link), url: Some(url), ..Default::default() }, Some(c))
                }
                AddCmd::Image { file, c } => {
                    let id = board()?;
                    let asset = s.import_asset_file(&id, Path::new(&file)).map_err(|e| e.to_string())?;
                    (NewPin { kind: Some(Kind::Image), asset: Some(asset), ..Default::default() }, Some(c))
                }
                AddCmd::File { file, c } => {
                    let p = abs(&file)?;
                    if Path::new(&p).is_dir() {
                        return Err(format!("{p} is a folder: use `recolo add dir`"));
                    }
                    (NewPin { kind: Some(Kind::File), path: Some(p), ..Default::default() }, Some(c))
                }
                AddCmd::Dir { dir, c } => (NewPin { kind: Some(Kind::Dir), path: Some(abs(&dir)?), ..Default::default() }, Some(c)),
                AddCmd::Folder { name, pins, at } => {
                    let (b, id) = update(&mut |b| {
                        let f = b.make_folder(&name, &pins, Some("cli".into()))?;
                        if let Some((x, y)) = at {
                            b.move_pin(&f.id, x, y)?;
                        }
                        Ok(f.id)
                    })?;
                    print_pin(json, &b, &id, "Added");
                    return Ok(());
                }
            };
            if let Some(c) = common {
                new.title = c.title.unwrap_or_default();
                new.parent = c.into;
                new.on = c.on;
                new.color = c.color;
                if let Some((x, y)) = c.at {
                    new.x = Some(x);
                    new.y = Some(y);
                }
            }
            new.by = Some("cli".into());
            let (b, id) = update(&mut |b| Ok(b.add_pin(new.clone())?.id))?;
            print_pin(json, &b, &id, "Added");
        }
        Cmd::Rm { pin } => {
            let (b, label) = update(&mut |b| {
                let id = b.find_id(&pin)?;
                let label = b.find(&id)?.label();
                b.trash_pins(&[id], "cli")?;
                Ok(label)
            })?;
            println!("Removed \"{label}\" from {}", b.name);
        }
        Cmd::Mv { pin, at, into, out, on, off } => {
            let (b, id) = update(&mut |b| {
                let id = b.find_id(&pin)?;
                if off {
                    b.set_on(&id, None)?;
                }
                if let Some(h) = &on {
                    b.set_on(&id, Some(h))?;
                }
                if out {
                    b.set_parent(&id, None)?;
                }
                if let Some(f) = &into {
                    b.set_parent(&id, Some(f))?;
                }
                if let Some((x, y)) = at {
                    b.move_pin(&id, x, y)?;
                }
                Ok(id)
            })?;
            print_pin(json, &b, &id, "Moved");
        }
        Cmd::Edit { pin, title, text, url, path, color, ai } => {
            let ai = ai.as_deref().map(AiRule::parse).transpose().map_err(|e| e.to_string())?;
            let path = match path {
                Some(p) if !p.is_empty() => Some(abs(&p)?),
                p => p,
            };
            let (b, id) = update(&mut |b| {
                let id = b.find_id(&pin)?;
                b.update_pin(
                    &id,
                    PinPatch {
                        title: title.clone(),
                        text: text.clone().map(|t| t.replace("\\n", "\n")),
                        url: url.clone(),
                        path: path.clone(),
                        color: color.clone(),
                        ..Default::default()
                    },
                )?;
                if let Some(rule) = ai {
                    b.set_ai(&id, rule)?;
                }
                Ok(id)
            })?;
            print_pin(json, &b, &id, "Changed");
        }
        Cmd::Connect { a, b: other, label, arrow } => {
            let arrow = arrow.as_deref().map(Arrow::parse).transpose().map_err(|e| e.to_string())?;
            let (b, eid) = update(&mut |b| {
                let id = b.connect(&a, &other, label.clone())?.id;
                if let Some(w) = arrow {
                    b.set_arrow(&a, &other, w)?;
                }
                Ok(id)
            })?;
            let e = b.edges.iter().find(|e| e.id == eid).cloned();
            if let Some(e) = e {
                let l = |id: &str| b.pin(id).map(|p| p.label()).unwrap_or_default();
                println!("Connected \"{}\" {} \"{}\" ({})", l(&e.from), dash(e.arrow), l(&e.to), e.id);
            }
        }
        Cmd::Disconnect { a, b: other } => {
            update(&mut |b| Ok(b.disconnect(&a, Some(&other))?.id))?;
            println!("Removed the line");
        }
        Cmd::Remind { pin, at, repeat, loud, off } => {
            let r = match at {
                Some(at) => Some(Remind { at, repeat: Repeat::parse(&repeat).map_err(|e| e.to_string())?, loud, ..Default::default() }.checked().map_err(|e| e.to_string())?),
                None if off => None,
                None => return Err("say when, like \"2027-01-31 08:00\" (or --off)".into()),
            };
            let (b, id) = update(&mut |b| {
                let id = b.find_id(&pin)?;
                b.set_reminder(&id, r.clone())?;
                Ok(id)
            })?;
            print_pin(json, &b, &id, "Changed");
        }
        Cmd::Fold { folder } => {
            let (b, id) = update(&mut |b| Ok(b.set_folded(&folder, true)?.id))?;
            print_pin(json, &b, &id, "Folded");
        }
        Cmd::Unfold { folder } => {
            let (b, id) = update(&mut |b| Ok(b.set_folded(&folder, false)?.id))?;
            print_pin(json, &b, &id, "Unfolded");
        }
        Cmd::Search { words } => {
            let found = s.search(&words.join(" "), cli.board.as_deref()).map_err(|e| e.to_string())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&found).unwrap_or_default());
            } else if found.is_empty() {
                println!("Nothing found.");
            } else {
                for f in found {
                    println!("{:<20} {:<5} {:<6} {}", f.board_name, f.pin.id, f.pin.kind.name(), f.pin.label());
                }
            }
        }
        Cmd::Export { file, force } => {
            let id = board()?;
            let name = s.load(&id).map_err(|e| e.to_string())?.name;
            let to = match file {
                Some(f) if Path::new(&f).is_dir() => Path::new(&f).join(recolo_core::bundle_name(&name)),
                Some(f) => f.into(),
                None => recolo_core::bundle_name(&name).into(),
            };
            if to.exists() && !force {
                return Err(format!("{} exists already (--force replaces it)", to.display()));
            }
            let done = s.export(&id, &to).map_err(|e| e.to_string())?;
            println!("Saved \"{name}\" to {}", to.display());
            if done.missing > 0 {
                eprintln!("{} of its pictures or files aren't on this computer and are left out.", done.missing);
            }
        }
        Cmd::Import { file } => {
            let b = s.import(Path::new(&file), u64::MAX).map_err(|e| e.to_string())?;
            println!("Made board \"{}\" ({}) with {} pins", b.name, b.id, b.pins.len());
        }
        Cmd::Path => println!("{}", s.root().display()),
    }
    Ok(())
}
