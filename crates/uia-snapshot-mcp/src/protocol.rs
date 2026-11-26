//! Protocol constants and response builders.
//!
//! The 2026-07-28 revision is stateless: every request carries its version and
//! capabilities in `_meta`, and every result carries a `resultType`. Clients on
//! the older `initialize` handshake are still served, because that is what most
//! desktop hosts still speak.

use serde_json::{Value, json};

pub const SERVER_NAME: &str = "uia-snapshot-mcp";
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The modern revision this server implements.
pub const MODERN_VERSION: &str = "2026-07-28";

/// Revisions we answer when a client opens with `initialize`.
pub const LEGACY_VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2024-11-05"];

pub const INSTRUCTIONS: &str = "\
Drives one native Windows window at a time through UI Automation.

Call snapshot_window first: it returns a numbered tree where every line is
`[id] Role \"name\" @x,y wxh value=\"...\" actions=...`. Pass those ids to click,
set_value, toggle or focus.

Ids belong to the most recent snapshot only. Every new snapshot invalidates the
previous ids, so snapshot again after an action changed the window.";

/// A JSON-RPC error that maps onto a protocol error response.
#[derive(Debug, Clone)]
pub struct McpError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl McpError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }

    pub fn invalid_params(message: impl Into<String>) -> Self {
        Self::new(-32602, message)
    }

    pub fn to_response(&self, id: Value) -> Value {
        let mut error = json!({
            "code": self.code,
            "message": self.message,
        });
        if let Some(data) = &self.data {
            error["data"] = data.clone();
        }
        json!({ "jsonrpc": "2.0", "id": id, "error": error })
    }
}

/// A successful result. `resultType` is required by the modern revision and
/// ignored by legacy clients.
pub fn complete(id: Value, mut result: Value) -> Value {
    result["resultType"] = json!("complete");
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

pub fn tool_text(id: Value, text: impl Into<String>) -> Value {
    complete(
        id,
        json!({
            "content": [{ "type": "text", "text": text.into() }],
            "isError": false,
        }),
    )
}

pub fn tool_error(id: Value, message: impl Into<String>) -> Value {
    complete(
        id,
        json!({
            "content": [{ "type": "text", "text": message.into() }],
            "isError": true,
        }),
    )
}

pub fn server_info() -> Value {
    json!({ "name": SERVER_NAME, "version": SERVER_VERSION })
}

pub fn discover_result() -> Value {
    json!({
        "supportedVersions": [MODERN_VERSION],
        "capabilities": { "tools": {} },
        "_meta": { "io.modelcontextprotocol/serverInfo": server_info() },
        "instructions": INSTRUCTIONS,
    })
}

/// Reply to a legacy `initialize` request.
pub fn legacy_initialize_result(requested: Option<&str>) -> Value {
    let version = requested
        .filter(|requested| LEGACY_VERSIONS.contains(requested))
        .unwrap_or(LEGACY_VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": server_info(),
        "instructions": INSTRUCTIONS,
    })
}
