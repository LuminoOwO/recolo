//! MCP server (stdio) for recolo: Claude can read boards, pin, unpin,
//! move, connect and fold. New pins from Claude wait in the board's
//! "From Claude" tray unless Claude gives a spot or a folder.
//!
//! Claude Code:     claude mcp add recolo -- recolo-mcp
//! Claude Desktop:  { "mcpServers": { "recolo": { "command": "recolo-mcp" } } }

use recolo_mcp::handle;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

fn main() {
    // A person typing `recolo-mcp --help` gets an answer instead of a silent, waiting server.
    if let Some(a) = std::env::args().nth(1) {
        match a.as_str() {
            "-h" | "--help" => {
                let folder = recolo_core::Store::default_root().map(|p| p.display().to_string()).unwrap_or_else(|e| e.to_string());
                println!(
                    "recolo-mcp {}: the Recolo MCP server for AI assistants (Claude Code, Claude Desktop, ...).\n\n\
                     AI apps start it themselves and talk to it over stdin/stdout; you don't run it by hand.\n\
                     Claude Code:  claude mcp add --scope user recolo -- recolo-mcp\n\
                     Board folder: {folder}\n\
                     Only boards shared with AI in Recolo (Boards panel → AI) are visible.\n\
                     More: docs/connect-ai.md in the Recolo repository.",
                    env!("CARGO_PKG_VERSION")
                );
                return;
            }
            "-V" | "--version" => {
                println!("recolo-mcp {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            other => {
                eprintln!("recolo-mcp: unknown option '{other}' (try --help)");
                std::process::exit(2);
            }
        }
    }
    let store = match recolo_core::Store::open_default() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("recolo-mcp: {e}");
            std::process::exit(1);
        }
    };
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Array(batch)) => {
                let r: Vec<Value> = batch.iter().filter_map(|m| handle(&store, m)).collect();
                if r.is_empty() {
                    None
                } else {
                    Some(Value::Array(r))
                }
            }
            Ok(msg) => handle(&store, &msg),
            Err(e) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("parse error: {e}")}})),
        };
        if let Some(r) = reply {
            let _ = writeln!(out, "{r}");
            let _ = out.flush();
        }
    }
}

