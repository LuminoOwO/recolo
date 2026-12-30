//! The Recolo MCP server as a library: `handle` answers one JSON-RPC message. Used by the
//! `recolo-mcp` stdio program and by recolo-server (MCP over HTTP, the claude.ai connector).

mod picture;
pub mod tools;

use serde_json::{json, Value};

pub const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// One JSON-RPC message; notifications get no reply.
pub fn handle(store: &recolo_core::Store, msg: &Value) -> Option<Value> {
    handle_as(store, msg, true)
}

/// `handle`, saying whether files on this computer may be read (`image_path`): yes for the local
/// stdio server, no on recolo-server (an AI must not read the server's disk).
pub fn handle_as(store: &recolo_core::Store, msg: &Value, local_files: bool) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    let id = id?; // notifications (no id): nothing to answer
    let result = match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or(VERSIONS[1]);
            let version = if VERSIONS.contains(&asked) { asked } else { VERSIONS[1] };
            Ok(json!({
                "protocolVersion": version,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "recolo", "title": "Recolo", "version": env!("CARGO_PKG_VERSION")},
                "instructions": tools::INSTRUCTIONS,
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tools::list_as(local_files)})),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            Ok(match tools::call_as(store, name, &args, local_files) {
                Ok(mut v) => {
                    // A picture goes into the answer as an image, not as text (see tools::IMAGE).
                    let image = v.as_object_mut().and_then(|m| m.remove(tools::IMAGE));
                    let mut content = vec![json!({"type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default()})];
                    content.extend(image);
                    json!({"content": content, "structuredContent": v})
                }
                Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
            })
        }
        "resources/list" => Ok(json!({"resources": []})),
        "prompts/list" => Ok(json!({"prompts": []})),
        _ => Err(json!({"code": -32601, "message": format!("method not found: {method}")})),
    };
    Some(match result {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": e}),
    })
}
