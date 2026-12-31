//! recolo-server: keeps your boards on a server (e.g. in a container on a home server) and syncs
//! them with your devices; also serves the board as a web page.
//!
//!     recolo-server                      serve (RECOLO_LISTEN, RECOLO_WEB, RECOLO_DIR)
//!     recolo-server token add "phone"    make a device token (shown once)
//!     recolo-server token list
//!     recolo-server token rm "phone"
//!     recolo-server token admin "laptop" may look after the server from its settings
//!     recolo-server ai list              AI apps connected over OAuth (claude.ai connector)
//!     recolo-server ai rm <id|all>

use recolo_server::web;

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

#[derive(Parser)]
#[command(name = "recolo-server", version, about = "Keeps your boards on a server and syncs them with your devices")]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
    /// Address to listen on (default: $RECOLO_LISTEN or 0.0.0.0:8787)
    #[arg(long, global = true)]
    listen: Option<String>,
    /// Folder with the built web page (default: $RECOLO_WEB, else none)
    #[arg(long, global = true)]
    web: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the server (the default)
    Serve,
    /// Device tokens: one per device or browser
    Token {
        #[command(subcommand)]
        cmd: TokenCmd,
    },
    /// AI apps connected over OAuth (e.g. the claude.ai connector)
    Ai {
        #[command(subcommand)]
        cmd: AiCmd,
    },
}

#[derive(Subcommand)]
enum AiCmd {
    /// List the connected AI apps
    List,
    /// Disconnect one (by its id from `ai list`), or `all`
    Rm { id: String },
}

#[derive(Subcommand)]
enum TokenCmd {
    /// Make a token for a device (it's shown once; keep it somewhere safe)
    Add {
        name: String,
        /// Let this device look after the server from its settings
        #[arg(long)]
        admin: bool,
        /// It can only hand in notes (POST /api/note): for voice assistants and automations
        #[arg(long, conflicts_with = "admin")]
        notes_only: bool,
    },
    /// Let a device look after the server from its settings (devices, AI apps, limits)
    Admin {
        name: String,
        /// Make it an ordinary device again
        #[arg(long)]
        off: bool,
    },
    /// List the devices that have a token
    List,
    /// Take a device's token away
    Rm { name: String },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let store = match recolo_core::Store::open_default() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("recolo-server: {e}");
            return ExitCode::FAILURE;
        }
    };
    let web_dir = cli.web.or_else(|| recolo_core::env_os("WEB").map(PathBuf::from));
    let mut server = web::Server::new(store, web_dir);
    let result = match cli.cmd.unwrap_or(Cmd::Serve) {
        Cmd::Serve => {
            let listen = cli.listen.or_else(|| recolo_core::env("LISTEN")).unwrap_or_else(|| "0.0.0.0:8787".into());
            // The apps to download, mirrored from GitHub (only while serving).
            server.downloads = recolo_server::downloads::Downloads::from_env(server.store.root());
            if let Some(d) = &server.downloads {
                d.start();
            }
            if recolo_core::env("UPDATE_ON_RESTART").is_some_and(|v| ["1", "on", "true", "yes"].contains(&v.trim().to_lowercase().as_str())) {
                // Not 0, so that Restart=on-failure starts it again too.
                server.restart = Some(|| std::process::exit(75));
            }
            if server.tokens.list().is_empty() {
                eprintln!("No device tokens yet: make one with `recolo-server token add <name>` to log in.");
            }
            web::serve(Arc::new(server), &listen)
        }
        Cmd::Token { cmd: TokenCmd::Add { name, notes_only: true, .. } } => server.tokens.add_notes_only(&name).map(|t| {
            println!("Token for {name} (shown only now):\n\n  {t}\n\nIt can only hand in notes: POST <this server>/api/note with \"Authorization: Bearer <token>\" (see docs/voice.md).");
        }),
        Cmd::Token { cmd: TokenCmd::Add { name, admin, .. } } => server.tokens.add(&name).and_then(|t| if admin { server.tokens.set_admin(&name, true).map(|_| t) } else { Ok(t) }).map(|t| {
            println!("Token for {name} (shown only now):\n\n  {t}\n\nEnter it in Recolo's sync settings or on the web page's login.");
        }),
        Cmd::Token { cmd: TokenCmd::Admin { name, off } } => server.tokens.set_admin(&name, !off).map(|_| {
            println!("{name} {}", if off { "is an ordinary device again." } else { "can look after this server now: Settings → Server." });
        }),
        Cmd::Token { cmd: TokenCmd::List } => {
            let list = server.tokens.list();
            if list.is_empty() {
                println!("No tokens yet. Make one: recolo-server token add <name>");
            }
            for t in list {
                let used = if t.last_used == 0 { "never used".to_string() } else { format!("last used {}", ago(t.last_used)) };
                println!("{:<24} made {}, {used}{}", t.name, ago(t.created), if t.admin { ", admin" } else if t.notes_only { ", only hands in notes" } else { "" });
            }
            Ok(())
        }
        Cmd::Token { cmd: TokenCmd::Rm { name } } => server.tokens.remove(&name).map(|_| println!("Removed the token for {name}.")),
        Cmd::Ai { cmd: AiCmd::List } => {
            let grants = server.oauth.grants();
            if grants.is_empty() {
                println!("No AI apps connected. Open https://claude.ai/customize/connectors → + Add → Add custom connector → <this server's address>/mcp (OAuth, automatic registration)");
            }
            for g in grants {
                let used = if g.last_used == 0 { "never used".to_string() } else { format!("last used {}", ago(g.last_used)) };
                println!("{:<10} {:<24} approved {} with the token '{}', {used}", g.id, g.client_name, ago(g.created), g.device);
            }
            Ok(())
        }
        Cmd::Ai { cmd: AiCmd::Rm { id } } => match server.oauth.revoke(&id) {
            0 => Err(format!("no connected AI app with the id '{id}' (see: recolo-server ai list)")),
            n => {
                println!("Disconnected {n} AI app{}.", if n == 1 { "" } else { "s" });
                Ok(())
            }
        },
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("recolo-server: {e}");
            ExitCode::FAILURE
        }
    }
}

fn ago(ms: u64) -> String {
    let s = recolo_core::now_ms().saturating_sub(ms) / 1000;
    match s {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", s / 60),
        3600..=86_399 => format!("{} h ago", s / 3600),
        _ => format!("{} days ago", s / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use recolo_core::{Board, NewPin, Kind};
    use serde_json::{json, Value};
    use std::io::{Read, Write};
    use std::net::TcpStream;

    /// A minimal HTTP/1.1 client for the tests: (status, headers, body).
    fn http(addr: &str, method: &str, path: &str, token: Option<&str>, body: &[u8]) -> (u16, String, Vec<u8>) {
        http_with(addr, method, path, token, "", body)
    }

    /// `http` with extra header lines (each ending in \r\n).
    fn http_with(addr: &str, method: &str, path: &str, token: Option<&str>, extra: &str, body: &[u8]) -> (u16, String, Vec<u8>) {
        let mut s = TcpStream::connect(addr).unwrap();
        let auth = token.map(|t| format!("Authorization: Bearer {t}\r\n")).unwrap_or_default();
        write!(s, "{method} {path} HTTP/1.1\r\nHost: x\r\n{auth}{extra}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
        s.write_all(body).unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        let split = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&out[..split]).to_string();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        let mut body = out[split + 4..].to_vec();
        if head.to_lowercase().contains("transfer-encoding: chunked") {
            body = unchunk(&body);
        }
        (status, head, body)
    }

    fn unchunk(b: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut i = 0;
        while let Some(nl) = b[i..].windows(2).position(|w| w == b"\r\n") {
            let n = usize::from_str_radix(std::str::from_utf8(&b[i..i + nl]).unwrap().trim(), 16).unwrap_or(0);
            if n == 0 {
                break;
            }
            out.extend_from_slice(&b[i + nl + 2..i + nl + 2 + n]);
            i += nl + 2 + n + 2;
        }
        out
    }

    fn json_of(b: &[u8]) -> Value {
        serde_json::from_slice(b).unwrap()
    }

    fn start() -> (tempfile::TempDir, String, String) {
        let d = tempfile::tempdir().unwrap();
        let store = recolo_core::Store::open(d.path()).unwrap();
        let server = web::Server::new(store, None);
        let token = server.tokens.add("test laptop").unwrap();
        let addr = web::spawn(Arc::new(server));
        (d, addr, token)
    }

    #[test]
    fn needs_a_token() {
        let (_d, addr, token) = start();
        assert_eq!(http(&addr, "GET", "/api/ping", None, b"").0, 200);
        assert_eq!(http(&addr, "GET", "/api/boards", None, b"").0, 401);
        assert_eq!(http(&addr, "GET", "/api/boards", Some("pb_wrong"), b"").0, 401);
        assert_eq!(http(&addr, "GET", "/api/boards", Some(&token), b"").0, 200);
        let (code, head, _) = http(&addr, "POST", "/api/login", None, json!({"token": token}).to_string().as_bytes());
        assert_eq!(code, 200);
        assert!(head.contains("pb_session=") && head.contains("HttpOnly"), "{head}");
    }

    #[test]
    fn a_token_removed_from_the_command_line_stops_working_at_once() {
        let (d, addr, token) = start();
        assert_eq!(http(&addr, "GET", "/api/boards", Some(&token), b"").0, 200);
        // `recolo-server token rm` runs as another process with its own copy of the list.
        recolo_server::auth::Tokens::open(d.path()).remove("test laptop").unwrap();
        assert_eq!(http(&addr, "GET", "/api/boards", Some(&token), b"").0, 401);
        let new = recolo_server::auth::Tokens::open(d.path()).add("test laptop").unwrap();
        assert_eq!(http(&addr, "GET", "/api/boards", Some(&new), b"").0, 200, "a new one works right away too");
    }

    #[test]
    fn a_notes_only_token_hands_in_notes_and_nothing_else() {
        let (d, addr, laptop) = start();
        let tokens = recolo_server::auth::Tokens::open(d.path());
        let siri = tokens.add_notes_only("Assistant").unwrap();
        assert!(tokens.set_admin("Assistant", true).is_err(), "never an admin");
        let store = recolo_core::Store::open(d.path()).unwrap();
        store.create("Home").unwrap(); // the default board
        let shop = store.create("Shopping").unwrap();
        let post = |t: Option<&str>, kind: &str, body: &str| {
            let (code, _, b) = http_with(&addr, "POST", "/api/note", t, &format!("Content-Type: {kind}\r\n"), body.as_bytes());
            (code, json_of(&b))
        };
        let js = "application/json";
        assert_eq!(post(Some(&siri), js, r#"{"text": "milk", "board": "shopping"}"#).0, 200);
        assert_eq!(post(Some(&siri), "application/x-www-form-urlencoded", "text=eggs+%26+bread&board=Shopping").0, 200);
        assert_eq!(post(Some(&laptop), "text/plain", "to the default board").0, 200, "an ordinary token may too");
        let pins = store.load(&shop.id).unwrap().pins;
        assert_eq!(pins.iter().map(|p| (p.text.as_str(), p.inbox)).collect::<Vec<_>>(), [("milk", true), ("eggs & bread", true)]);
        assert_eq!(post(Some(&siri), js, r#"{"text": " "}"#).0, 400);
        assert_eq!(post(Some(&siri), js, r#"{"text": "x", "board": "nope"}"#).0, 404);
        assert_eq!(post(Some(&siri), js, &json!({"text": "x".repeat(20_001)}).to_string()).0, 413);
        assert_eq!(post(None, js, r#"{"text": "x"}"#).0, 401);
        assert_eq!(post(Some("pb_wrong"), js, r#"{"text": "x"}"#).0, 401);
        // Nothing else opens with it.
        for (m, p) in [("GET", "/api/boards"), ("GET", "/api/admin"), ("GET", "/api/changes"), ("POST", "/api/cmd/list_boards"), ("POST", "/mcp"), ("DELETE", "/api/boards/shopping")] {
            assert_eq!(http(&addr, m, p, Some(&siri), b"{}").0, 401, "{m} {p}");
        }
        assert_eq!(http(&addr, "POST", "/api/login", None, json!({"token": siri}).to_string().as_bytes()).0, 401);
        assert!(json_of(&http(&addr, "GET", "/api/ping", Some(&siri), b"").2)["device"].is_null());
    }

    #[test]
    fn only_admins_look_after_the_server() {
        let (d, addr, phone) = start();
        let get = |t: &str| json_of(&http(&addr, "GET", "/api/admin", Some(t), b"").2);
        let act = |t: &str, a: &str, v: Value| {
            let (code, _, b) = http(&addr, "POST", &format!("/api/admin/{a}"), Some(t), v.to_string().as_bytes());
            (code, json_of(&b))
        };
        // Nobody is an admin by itself, not even the first device; such a device learns nothing.
        assert_eq!(get(&phone), json!({"admin": false, "device": "test laptop", "version": env!("CARGO_PKG_VERSION")}));
        for a in ["add-device", "remove-device", "remove-ai", "max-file", "check-downloads", "update", "nonsense"] {
            assert_eq!(act(&phone, a, json!({"name": "x", "id": "all", "mb": 1})).0, 403, "{a}");
        }
        assert_eq!(http(&addr, "GET", "/api/admin", None, b"").0, 401);
        // Made one on the server (another process): works at once.
        let cli = || recolo_server::auth::Tokens::open(d.path());
        let boss = cli().add("Desktop").unwrap();
        cli().set_admin("desktop", true).unwrap();
        let info = get(&boss);
        assert_eq!((info["admin"].as_bool(), info["devices"].as_array().unwrap().len(), info["max_file_mb"].as_u64()), (Some(true), 2, Some(4096)));
        assert!(!info.to_string().contains("hash"), "no hashes: {info}");
        // Add a device: its token works, and it isn't an admin whatever was asked for.
        let (code, v) = act(&boss, "add-device", json!({"name": " Tablet ", "admin": true}));
        assert_eq!((code, v["name"].as_str()), (200, Some("Tablet")));
        let tablet = v["token"].as_str().unwrap().to_string();
        assert_eq!(http(&addr, "GET", "/api/boards", Some(&tablet), b"").0, 200);
        assert_eq!(act(&tablet, "add-device", json!({"name": "more"})).0, 403);
        assert_eq!(act(&boss, "add-device", json!({"name": "tablet"})).0, 400, "names are unique");
        assert_eq!(act(&boss, "add-device", json!({"name": " "})).0, 400);
        assert_eq!(act(&boss, "add-device", json!({"name": "a\nb"})).0, 400);
        // Remove it: locked out right away, and it stays removed. Admins only go on the server.
        assert_eq!(act(&boss, "remove-device", json!({"name": "Tablet"})).0, 200);
        assert_eq!(http(&addr, "GET", "/api/boards", Some(&tablet), b"").0, 401);
        assert_eq!(act(&boss, "remove-device", json!({"name": "Desktop"})).0, 403);
        assert_eq!(cli().list().len(), 2);
        // A token removed on the server doesn't come back with the next change from the settings.
        cli().remove("test laptop").unwrap();
        assert_eq!(act(&boss, "add-device", json!({"name": "TV"})).0, 200);
        assert_eq!(http(&addr, "GET", "/api/boards", Some(&phone), b"").0, 401);
        // The file limit: used at once, kept for the next start.
        assert_eq!(act(&boss, "max-file", json!({"mb": 1})).0, 200);
        assert_eq!(act(&boss, "max-file", json!({"mb": "lots"})).0, 400);
        let store = recolo_core::Store::open(d.path()).unwrap();
        let b = store.create("Files").unwrap();
        let two = vec![7u8; 2 << 20];
        assert_eq!(http_with(&addr, "POST", &format!("/api/boards/{}/upload", b.id), Some(&boss), "x-name: big.bin\r\n", &two).0, 413);
        assert_eq!(web::Server::new(store, None).max_file_mb(), 1);
        assert_eq!(act(&boss, "max-file", json!({"mb": 0})).0, 200);
        assert_eq!(http_with(&addr, "POST", &format!("/api/boards/{}/upload", b.id), Some(&boss), "x-name: big.bin\r\n", &two).0, 200);
        assert_eq!(act(&boss, "remove-ai", json!({"id": "nope"})).0, 400);
        assert_eq!(act(&boss, "check-downloads", json!({})).0, 400, "no downloads on this server");
        // Not set up to come back after a restart: stays on.
        assert_eq!(info["updates"].as_bool(), Some(false));
        assert_eq!(act(&boss, "update", json!({})).0, 409);
        // An ordinary device again.
        cli().set_admin("Desktop", false).unwrap();
        assert_eq!(act(&boss, "add-device", json!({"name": "late"})).0, 403);
    }

    #[test]
    fn admins_can_update_the_server() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static RESTARTS: AtomicUsize = AtomicUsize::new(0);
        let d = tempfile::tempdir().unwrap();
        let mut server = web::Server::new(recolo_core::Store::open(d.path()).unwrap(), None);
        server.restart = Some(|| {
            RESTARTS.fetch_add(1, Ordering::SeqCst);
        });
        let (phone, boss) = (server.tokens.add("Phone").unwrap(), server.tokens.add("Desktop").unwrap());
        server.tokens.set_admin("Desktop", true).unwrap();
        let addr = web::spawn(Arc::new(server));
        let info = json_of(&http(&addr, "GET", "/api/admin", Some(&boss), b"").2);
        assert!(info["updates"] == true && info["started"].as_u64().unwrap() > 0, "{info}");
        assert_eq!(http(&addr, "POST", "/api/admin/update", Some(&phone), b"{}").0, 403);
        assert_eq!(http(&addr, "POST", "/api/admin/update", None, b"{}").0, 401);
        std::thread::sleep(std::time::Duration::from_millis(1300));
        assert_eq!(RESTARTS.load(Ordering::SeqCst), 0);
        // Answered first, then restarted.
        assert_eq!(http(&addr, "POST", "/api/admin/update", Some(&boss), b"{}").0, 200);
        assert_eq!(RESTARTS.load(Ordering::SeqCst), 0);
        std::thread::sleep(std::time::Duration::from_millis(1500));
        assert_eq!(RESTARTS.load(Ordering::SeqCst), 1);
    }

    /// (status, head, body) with extra header lines.
    fn req(addr: &str, method: &str, path: &str, headers: &str, body: &[u8]) -> (u16, String, String) {
        let mut s = TcpStream::connect(addr).unwrap();
        write!(s, "{method} {path} HTTP/1.1\r\nHost: pb.example.com\r\nX-Forwarded-Proto: https\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
        s.write_all(body).unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        let split = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&out[..split]).to_string();
        let mut body = out[split + 4..].to_vec();
        if head.to_lowercase().contains("transfer-encoding: chunked") {
            body = unchunk(&body);
        }
        (head.split(' ').nth(1).unwrap().parse().unwrap(), head, String::from_utf8_lossy(&body).to_string())
    }

    fn location(head: &str) -> String {
        head.lines().find_map(|l| l.strip_prefix("Location: ")).unwrap_or("").to_string()
    }

    fn query(url: &str, key: &str) -> Option<String> {
        recolo_server::oauth::parse_form(url.split_once('?')?.1).get(key).cloned()
    }

    #[test]
    fn claude_ai_connector_oauth_and_mcp() {
        use base64::Engine;
        use sha2::{Digest, Sha256};
        let (d, addr, token) = start();
        // One board shared with AI, one private.
        let store = recolo_core::Store::open(d.path()).unwrap();
        let shared = store.create("Ideas for Claude").unwrap();
        store.update(&shared.id, |b| { b.set_ai_share(true); Ok(()) }).unwrap();
        store.create("Diary").unwrap();
        let form = "Content-Type: application/x-www-form-urlencoded\r\n";
        let jsonh = "Content-Type: application/json\r\n";

        // 1. claude.ai tries /mcp, gets pointed at the OAuth documents.
        let (code, head, _) = req(&addr, "POST", "/mcp", jsonh, br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#);
        assert_eq!(code, 401);
        assert!(head.contains(r#"resource_metadata="https://pb.example.com/.well-known/oauth-protected-resource""#), "{head}");
        let prm: Value = serde_json::from_str(&req(&addr, "GET", "/.well-known/oauth-protected-resource/mcp", "", b"").2).unwrap();
        assert_eq!(prm["resource"], "https://pb.example.com/mcp");
        let asm: Value = serde_json::from_str(&req(&addr, "GET", "/.well-known/oauth-authorization-server", "", b"").2).unwrap();
        assert_eq!(asm["code_challenge_methods_supported"], json!(["S256"]));
        assert_eq!(asm["registration_endpoint"], "https://pb.example.com/oauth/register");

        // 2. It registers itself.
        let cb = "https://claude.ai/api/mcp/auth_callback";
        let (code, _, body) = req(&addr, "POST", "/oauth/register", jsonh, json!({"client_name": "Claude", "redirect_uris": [cb], "token_endpoint_auth_method": "none"}).to_string().as_bytes());
        assert_eq!(code, 201, "{body}");
        let client_id = serde_json::from_str::<Value>(&body).unwrap()["client_id"].as_str().unwrap().to_string();
        assert_eq!(req(&addr, "POST", "/oauth/register", jsonh, br#"{"redirect_uris":["http://evil.example/cb"]}"#).0, 400, "plain http only for localhost");

        // 3. The user sees the approval page and allows it with a device token.
        let verifier = "a-long-random-verifier-string-that-is-at-least-43-characters-long";
        let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let auth_url = recolo_server::oauth::with_query("/oauth/authorize", &[("response_type", "code"), ("client_id", &client_id), ("redirect_uri", cb), ("code_challenge", &challenge), ("code_challenge_method", "S256"), ("state", "xyz"), ("scope", "boards")]);
        let (code, head, page) = req(&addr, "GET", &auth_url, "", b"");
        assert_eq!(code, 200);
        assert!(page.contains("Connect Claude to your Recolo?") && page.contains("claude.ai"), "{page}");
        assert!(head.contains("X-Frame-Options: DENY"));
        let rid = page.split("name=request value=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
        let (code, _, page) = req(&addr, "POST", "/oauth/authorize", form, format!("request={rid}&token=pb_wrong&answer=allow").as_bytes());
        assert_eq!(code, 200);
        assert!(page.contains("valid here"), "a wrong token is refused, the page stays");
        let (code, head, _) = req(&addr, "POST", "/oauth/authorize", form, format!("request={rid}&token={token}&answer=allow").as_bytes());
        assert_eq!(code, 302);
        let back = location(&head);
        assert!(back.starts_with(cb) && query(&back, "state").as_deref() == Some("xyz"), "{back}");
        let auth_code = query(&back, "code").unwrap();
        assert_eq!(req(&addr, "POST", "/oauth/authorize", form, format!("request={rid}&token={token}&answer=allow").as_bytes()).0, 400, "a request is answered once");

        // 4. It swaps the code for tokens (PKCE checked; the code works once).
        let tok = |body: String| req(&addr, "POST", "/oauth/token", form, body.as_bytes());
        let (code, _, body) = tok(format!("grant_type=authorization_code&code={auth_code}&redirect_uri={}&client_id={client_id}&code_verifier={verifier}", "https%3A%2F%2Fclaude.ai%2Fapi%2Fmcp%2Fauth_callback"));
        assert_eq!(code, 200, "{body}");
        let t: Value = serde_json::from_str(&body).unwrap();
        let access = t["access_token"].as_str().unwrap().to_string();
        let refresh = t["refresh_token"].as_str().unwrap().to_string();
        assert_eq!(tok(format!("grant_type=authorization_code&code={auth_code}&client_id={client_id}&code_verifier={verifier}")).0, 400, "a code works once");

        // 5. MCP with the access token: only the shared board, no disk access.
        let bearer = format!("Authorization: Bearer {access}\r\n{jsonh}");
        let mcp = |b: Value| { let (c, _, body) = req(&addr, "POST", "/mcp", &bearer, b.to_string().as_bytes()); (c, serde_json::from_str::<Value>(&body).unwrap_or(Value::Null)) };
        let (c, v) = mcp(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "claude-ai", "version": "1"}}}));
        assert_eq!(c, 200);
        assert_eq!(v["result"]["serverInfo"]["name"], "recolo");
        assert_eq!(req(&addr, "POST", "/mcp", &bearer, br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).0, 202);
        let (_, v) = mcp(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
        let pin = v["result"]["tools"].as_array().unwrap().iter().find(|t| t["name"] == "pin").unwrap().clone();
        assert!(pin["inputSchema"]["properties"].get("image_path").is_none());
        let (_, v) = mcp(json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "list_boards", "arguments": {}}}));
        let names: Vec<String> = v["result"]["structuredContent"]["boards"].as_array().unwrap().iter().map(|b| b["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, ["Ideas for Claude"], "the private board stays private");
        let (_, v) = mcp(json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "pin", "arguments": {"board": shared.id, "kind": "note", "text": "from claude.ai"}}}));
        assert!(v["result"]["isError"].is_null(), "{v}");
        assert!(store.load(&shared.id).unwrap().pins.iter().any(|p| p.text == "from claude.ai" && p.inbox), "lands in the From Claude tray");
        assert_eq!(req(&addr, "GET", "/api/boards", &format!("Authorization: Bearer {access}\r\n"), b"").0, 401, "an AI token can't use the sync API");
        assert_eq!(req(&addr, "POST", "/mcp", &format!("Authorization: Bearer {token}\r\n{jsonh}"), br#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#).0, 200, "a device token works for /mcp too");

        // 6. Refresh gives new tokens; the old refresh token is spent.
        let (code, _, body) = tok(format!("grant_type=refresh_token&refresh_token={refresh}&client_id={client_id}"));
        assert_eq!(code, 200, "{body}");
        let access2 = serde_json::from_str::<Value>(&body).unwrap()["access_token"].as_str().unwrap().to_string();
        assert_eq!(tok(format!("grant_type=refresh_token&refresh_token={refresh}&client_id={client_id}")).0, 400);
        let ping = |a: &str| req(&addr, "POST", "/mcp", &format!("Authorization: Bearer {a}\r\n{jsonh}"), br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#).0;
        assert_eq!((ping(&access), ping(&access2)), (401, 200), "only the newest access token works");

        // 7. Saying no, a wrong verifier, revoking.
        let (_, _, page) = req(&addr, "GET", &auth_url, "", b"");
        let rid = page.split("name=request value=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
        let (code, head, _) = req(&addr, "POST", "/oauth/authorize", form, format!("request={rid}&answer=deny").as_bytes());
        assert_eq!(code, 302);
        assert_eq!(query(&location(&head), "error").as_deref(), Some("access_denied"));
        let (_, _, page) = req(&addr, "GET", &auth_url, "", b"");
        let rid = page.split("name=request value=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
        let (_, head, _) = req(&addr, "POST", "/oauth/authorize", form, format!("request={rid}&token={token}&answer=allow").as_bytes());
        let c2 = query(&location(&head), "code").unwrap();
        assert_eq!(tok(format!("grant_type=authorization_code&code={c2}&client_id={client_id}&code_verifier=wrong-verifier-wrong-verifier-wrong-verifier")).0, 400, "PKCE");
        let server_oauth = recolo_server::oauth::OAuth::open(d.path());
        assert_eq!(server_oauth.grants().len(), 1);
        assert_eq!(server_oauth.revoke("all"), 1);
        assert_eq!(ping(&access2), 401, "revoked with `recolo-server ai rm` (another process): locked out");
    }

    /// A fake GitHub: GET /repos/o/r/releases/tags/dev answers `release`, /files/<name> the bytes.
    fn fake_github(release: Arc<std::sync::Mutex<Value>>, files: Arc<std::sync::Mutex<std::collections::HashMap<String, Vec<u8>>>>, hits: Arc<std::sync::atomic::AtomicUsize>) -> String {
        let http = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", http.server_addr().to_ip().unwrap());
        std::thread::spawn(move || {
            for req in http.incoming_requests() {
                let url = req.url().to_string();
                if url.ends_with("/releases/tags/latest") {
                    // GitHub has no release tagged "latest": the newest one is at /releases/latest.
                    let _ = req.respond(tiny_http::Response::empty(404));
                } else if url.starts_with("/repos/") {
                    let _ = req.respond(tiny_http::Response::from_string(release.lock().unwrap().to_string()));
                } else if let Some(n) = url.strip_prefix("/files/") {
                    hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let b = files.lock().unwrap().get(n).cloned().unwrap_or_default();
                    let _ = req.respond(tiny_http::Response::from_data(b));
                } else {
                    let _ = req.respond(tiny_http::Response::empty(404));
                }
            }
        });
        addr
    }

    #[test]
    fn downloads_mirror_the_release_and_serve_it() {
        use recolo_server::downloads::Downloads;
        let d = tempfile::tempdir().unwrap();
        let deb = vec![7u8; 300_000];
        let apk = b"PK\x03\x04 android".to_vec();
        let files = Arc::new(std::sync::Mutex::new(std::collections::HashMap::from([("recolo_0.1.0_amd64.deb".to_string(), deb.clone()), ("recolo_0.1.0_android.apk".to_string(), apk.clone())])));
        let release = Arc::new(std::sync::Mutex::new(Value::Null));
        let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let gh = fake_github(release.clone(), files.clone(), hits.clone());
        let asset = |n: &str, size: usize, upd: &str| json!({"name": n, "size": size, "updated_at": upd, "browser_download_url": format!("{gh}/files/{n}")});
        *release.lock().unwrap() = json!({"name": "Dev build", "target_commitish": "45de760abcdef", "assets": [asset("recolo_0.1.0_amd64.deb", deb.len(), "t1"), asset("recolo_0.1.0_android.apk", apk.len(), "t1"), asset("../evil", 1, "t1")]});
        let latest = Downloads::new(&d.path().join("other"), &gh, "o/r", "latest");
        assert!(latest.check().is_ok(), "\"latest\" asks for the newest release (/releases/latest)");
        let dl = Arc::new(Downloads::new(d.path(), &gh, "o/r", "dev"));
        assert_eq!(dl.check().unwrap(), 2, "both files fetched, the bad name skipped");
        let store = recolo_core::Store::open(d.path()).unwrap();
        let mut server = web::Server::new(store, None);
        server.downloads = Some(dl.clone());
        let addr = web::spawn(Arc::new(server));
        let (code, _, page) = http(&addr, "GET", "/downloads/", None, b"");
        let page = String::from_utf8_lossy(&page).to_string();
        assert_eq!(code, 200, "no login needed");
        assert!(page.contains("recolo_0.1.0_amd64.deb") && page.contains("Android") && page.contains("45de760"), "{page}");
        let (code, head, body) = http(&addr, "GET", "/downloads/recolo_0.1.0_amd64.deb", None, b"");
        assert_eq!((code, body.len()), (200, deb.len()));
        assert!(head.contains("application/vnd.debian.binary-package") && head.contains("attachment"), "{head}");
        assert_eq!(http(&addr, "GET", "/downloads/..%2Fmirror.json", None, b"").0, 404);
        assert_eq!(http(&addr, "GET", "/downloads/mirror.json", None, b"").0, 404, "only files of the release");
        // Nothing new: nothing fetched again.
        let before = hits.load(std::sync::atomic::Ordering::SeqCst);
        assert_eq!(dl.check().unwrap(), 0);
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), before);
        // A new build of the .deb, the .apk gone from the release.
        let deb2 = vec![9u8; 250_000];
        files.lock().unwrap().insert("recolo_0.1.0_amd64.deb".into(), deb2.clone());
        *release.lock().unwrap() = json!({"name": "Dev build", "target_commitish": "abc", "assets": [asset("recolo_0.1.0_amd64.deb", deb2.len(), "t2")]});
        assert_eq!(dl.check().unwrap(), 1);
        assert_eq!(http(&addr, "GET", "/downloads/recolo_0.1.0_amd64.deb", None, b"").2, deb2);
        assert_eq!(http(&addr, "GET", "/downloads/recolo_0.1.0_android.apk", None, b"").0, 404, "gone from the release, gone here");
        // A cut-off download isn't served.
        files.lock().unwrap().insert("recolo_0.1.0_amd64.deb".into(), vec![1u8; 10]);
        *release.lock().unwrap() = json!({"assets": [asset("recolo_0.1.0_amd64.deb", 250_001, "t3")]});
        assert!(dl.check().is_err());
        assert_eq!(http(&addr, "GET", "/downloads/recolo_0.1.0_amd64.deb", None, b"").2, deb2, "the old good file stays");
    }

    #[test]
    fn plain_http_behind_a_proxy_goes_to_https() {
        let (_d, addr, token) = start();
        let send = |extra: &str, method: &str| {
            let mut s = TcpStream::connect(&addr).unwrap();
            write!(s, "{method} /api/boards?x=1 HTTP/1.1\r\nHost: pb.example.com\r\n{extra}Content-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        };
        let r = send("X-Forwarded-Proto: http\r\n", "GET");
        assert!(r.starts_with("HTTP/1.1 301") && r.contains("Location: https://pb.example.com/api/boards?x=1"), "{r}");
        let r = send(&format!("X-Forwarded-Proto: http\r\nAuthorization: Bearer {token}\r\n"), "POST");
        assert!(r.starts_with("HTTP/1.1 403"), "{r}");
        let r = send(&format!("X-Forwarded-Proto: https\r\nAuthorization: Bearer {token}\r\n"), "GET");
        assert!(r.starts_with("HTTP/1.1 200"), "https through the proxy works: {r}");
    }

    #[test]
    fn two_devices_sync_through_the_server() {
        let (_d, addr, token) = start();
        let t = Some(token.as_str());
        // The phone makes a board offline and syncs it up.
        let mut phone = Board::new("trip", "Trip");
        phone.add_pin(NewPin { kind: Some(Kind::Note), text: "packing list".into(), x: Some(0.0), y: Some(0.0), ..Default::default() }).unwrap();
        let (code, _, body) = http(&addr, "POST", "/api/boards/trip/sync", t, &serde_json::to_vec(&phone).unwrap());
        assert_eq!(code, 200, "{}", String::from_utf8_lossy(&body));
        // The PC gets it, both add a pin offline, both sync: everyone ends up with everything.
        let (_, _, body) = http(&addr, "GET", "/api/boards/trip", t, b"");
        let mut pc: Board = serde_json::from_slice(&body).unwrap();
        pc.add_pin(NewPin { kind: Some(Kind::Note), text: "from the PC".into(), x: Some(300.0), y: Some(0.0), ..Default::default() }).unwrap();
        phone.add_pin(NewPin { kind: Some(Kind::Note), text: "from the phone".into(), x: Some(0.0), y: Some(300.0), ..Default::default() }).unwrap();
        http(&addr, "POST", "/api/boards/trip/sync", t, &serde_json::to_vec(&pc).unwrap());
        let (_, _, body) = http(&addr, "POST", "/api/boards/trip/sync", t, &serde_json::to_vec(&phone).unwrap());
        let merged: Board = serde_json::from_slice(&body).unwrap();
        assert_eq!(merged.pins.len(), 3);
        // The board list shows it; deleting it reaches the other devices as "gone".
        let list = json_of(&http(&addr, "GET", "/api/boards", t, b"").2);
        assert!(list["boards"].as_array().unwrap().iter().any(|b| b["id"] == "trip"));
        assert_eq!(http(&addr, "DELETE", "/api/boards/trip", t, b"").0, 200);
        let (code, _, body) = http(&addr, "POST", "/api/boards/trip/sync", t, &serde_json::to_vec(&merged).unwrap());
        assert_eq!(code, 410, "an old copy doesn't bring a deleted board back: {}", String::from_utf8_lossy(&body));
        assert!(json_of(&http(&addr, "GET", "/api/boards", t, b"").2)["deleted"]["trip"].is_number());
    }

    #[test]
    fn changes_wake_up_a_waiting_client() {
        let (_d, addr, token) = start();
        let t = token.clone();
        let seq = json_of(&http(&addr, "GET", "/api/changes", Some(&token), b"").2)["seq"].as_u64().unwrap();
        let a2 = addr.clone();
        let waiter = std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let v = json_of(&http(&a2, "GET", &format!("/api/changes?since={seq}"), Some(&t), b"").2);
            (v, started.elapsed())
        });
        std::thread::sleep(std::time::Duration::from_millis(300));
        let b = json_of(&http(&addr, "POST", "/api/cmd/open_board", Some(&token), b"{}").2);
        http(&addr, "POST", "/api/cmd/add_pin", Some(&token), json!({"board": b["id"], "pin": {"kind": "note", "text": "x", "x": 0, "y": 0}}).to_string().as_bytes());
        let (v, took) = waiter.join().unwrap();
        assert!(took < std::time::Duration::from_secs(5), "answered right after the change, not at the timeout ({took:?})");
        assert!(v["events"].as_array().unwrap().iter().any(|e| e["type"] == "board" && e["id"] == b["id"]), "{v}");
        let stale = json_of(&http(&addr, "GET", "/api/changes?since=999999", Some(&token), b"").2);
        assert_eq!(stale["reset"], json!(true), "a client from before a restart is told to reload");
    }

    #[test]
    fn web_page_commands_and_pictures() {
        let (_d, addr, token) = start();
        let t = Some(token.as_str());
        let b = json_of(&http(&addr, "POST", "/api/cmd/open_board", t, b"{}").2);
        let id = b["id"].as_str().unwrap().to_string();
        let r = json_of(&http(&addr, "POST", "/api/cmd/add_pin", t, json!({"board": id, "pin": {"kind": "note", "text": "from the browser", "x": 5, "y": 5}}).to_string().as_bytes()).2);
        assert_eq!(r["pin"]["by"], "web");
        let (code, _, body) = http(&addr, "POST", "/api/cmd/add_paths", t, json!({"board": id, "paths": ["/etc"], "x": 0, "y": 0}).to_string().as_bytes());
        assert_eq!(code, 400, "the server never pins its own files: {}", String::from_utf8_lossy(&body));
        let png = b"\x89PNG\r\n\x1a\nfake";
        let name = format!("cat-{}.png", recolo_core::fingerprint(png));
        assert_eq!(http(&addr, "PUT", &format!("/api/boards/{id}/assets/{name}"), t, &png[..10]).0, 400, "a cut-off upload is refused");
        assert_eq!(http(&addr, "PUT", &format!("/api/boards/{id}/assets/{name}"), t, png).0, 201);
        let (code, head, body) = http(&addr, "GET", &format!("/api/boards/{id}/assets/{name}"), t, b"");
        assert_eq!((code, body.as_slice()), (200, &png[..]));
        assert!(head.contains("image/png"));
        let list = json_of(&http(&addr, "GET", &format!("/api/boards/{id}/assets"), t, b"").2);
        assert_eq!(list["files"], json!([name]));
        assert!(matches!(http(&addr, "GET", &format!("/api/boards/{id}/assets/..%2Fboard.json"), t, b"").0, 400 | 404));
        // Uploading any file: it becomes a file pin, and downloads as an attachment (never runs in the page).
        let (code, _, body) = http_with(&addr, "POST", &format!("/api/boards/{id}/upload"), t, "X-Name: my%20notes.html\r\nX-X: 40\r\nX-Y: 60\r\n", b"<script>alert(1)</script>");
        assert_eq!(code, 200, "{}", String::from_utf8_lossy(&body));
        let pin = &json_of(&body)["pin"];
        assert_eq!((pin["kind"].as_str(), pin["title"].as_str(), pin["by"].as_str()), (Some("file"), Some("my notes.html"), Some("web")));
        let asset = pin["asset"].as_str().unwrap();
        assert!(asset.ends_with(".html"), "{asset}");
        let (code, head, _) = http(&addr, "GET", &format!("/api/boards/{id}/assets/{asset}"), t, b"");
        assert_eq!(code, 200);
        let head = head.to_lowercase();
        assert!(head.contains("application/octet-stream") && head.contains("attachment") && head.contains("nosniff"), "{head}");
        assert_eq!(http_with(&addr, "POST", &format!("/api/boards/{id}/upload"), None, "X-Name: x.txt\r\n", b"hi").0, 401);
        assert_eq!(http(&addr, "PUT", "/api/boards/..%2F..%2Fetc/assets/x.png", t, png).0, 400);
    }
}
