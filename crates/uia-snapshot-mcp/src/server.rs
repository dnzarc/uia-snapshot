//! The stdio loop and JSON-RPC dispatch.

use std::io::{BufRead, Write};

use serde_json::{Value, json};

use crate::protocol::{
    MODERN_VERSION, McpError, complete, discover_result, legacy_initialize_result, tool_error,
    tool_text,
};
use crate::tools::{self, State};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Era {
    /// Per-request `_meta` (2026-07-28).
    Modern,
    /// `initialize` handshake (2025-11-25 and earlier).
    Legacy,
}

pub struct Server {
    state: State,
    era: Era,
}

impl Server {
    pub fn new() -> Result<Self, uia_snapshot::Error> {
        Ok(Self {
            state: State::new()?,
            era: Era::Modern,
        })
    }

    /// Reads newline-delimited JSON-RPC from stdin until EOF.
    ///
    /// Deliberately synchronous: the UI Automation session is apartment-bound
    /// and not `Send`, and one desktop action at a time is the only ordering
    /// that makes sense anyway.
    pub fn serve(&mut self) -> std::io::Result<()> {
        let stdin = std::io::stdin();
        let mut reader = std::io::BufReader::new(stdin.lock());
        let mut stdout = std::io::stdout().lock();
        let mut line = String::new();

        loop {
            line.clear();
            if reader.read_line(&mut line)? == 0 {
                return Ok(());
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            let message: Value = match serde_json::from_str(trimmed) {
                Ok(message) => message,
                Err(error) => {
                    let response = McpError::new(-32700, format!("parse error: {error}"))
                        .to_response(Value::Null);
                    write_message(&mut stdout, &response)?;
                    continue;
                }
            };

            if let Some(response) = self.handle(message) {
                write_message(&mut stdout, &response)?;
            }
        }
    }

    fn handle(&mut self, message: Value) -> Option<Value> {
        let id = message.get("id").cloned();
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            // Not a request: either a response to something we never send, or junk.
            return id.map(|id| McpError::new(-32600, "expected a request").to_response(id));
        };
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let is_notification = id.is_none();
        let id = id.unwrap_or(Value::Null);

        match method {
            // Legacy era opener. A dual-era server answers it and keeps serving
            // that client without `_meta` requirements.
            "initialize" => {
                self.era = Era::Legacy;
                let requested = params.get("protocolVersion").and_then(Value::as_str);
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": legacy_initialize_result(requested),
                }))
            }
            "notifications/initialized" | "notifications/cancelled" => None,

            "server/discover" => match check_version(self.era, &params) {
                Some(error) => Some(error.to_response(id)),
                None => Some(complete(id, discover_result())),
            },

            "tools/list" => match check_version(self.era, &params) {
                Some(error) => Some(error.to_response(id)),
                None => Some(complete(id, json!({ "tools": tools::definitions() }))),
            },

            "tools/call" => match check_version(self.era, &params) {
                Some(error) => Some(error.to_response(id)),
                None => Some(self.call_tool(id, &params)),
            },

            "ping" => Some(complete(id, json!({}))),

            other if is_notification => {
                eprintln!("uia-snapshot-mcp: ignoring notification {other}");
                None
            }
            other => {
                Some(McpError::new(-32601, format!("method not found: {other}")).to_response(id))
            }
        }
    }

    fn call_tool(&mut self, id: Value, params: &Value) -> Value {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return McpError::invalid_params("missing tool name").to_response(id);
        };
        if !tools::exists(name) {
            return McpError::invalid_params(format!("unknown tool: {name}")).to_response(id);
        }

        let arguments = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));

        match tools::call(&mut self.state, name, &arguments) {
            Ok(text) => tool_text(id, text),
            Err(message) => tool_error(id, message),
        }
    }
}

/// Modern requests must declare their version on every call. Legacy clients that
/// already said hello are exempt.
fn check_version(era: Era, params: &Value) -> Option<McpError> {
    if era == Era::Legacy {
        return None;
    }
    // Not a JSON pointer: the key itself contains a slash.
    let version = params
        .get("_meta")
        .and_then(|meta| meta.get("io.modelcontextprotocol/protocolVersion"))
        .and_then(Value::as_str);

    match version {
        None => Some(McpError::invalid_params(
            "missing io.modelcontextprotocol/protocolVersion in params._meta",
        )),
        Some(version) if version != MODERN_VERSION => Some(
            McpError::new(-32022, "Unsupported protocol version").with_data(json!({
                "supported": [MODERN_VERSION],
                "requested": version,
            })),
        ),
        Some(_) => None,
    }
}

fn write_message(stdout: &mut impl Write, message: &Value) -> std::io::Result<()> {
    let text = serde_json::to_string(message).unwrap_or_else(|_| "{}".to_string());
    writeln!(stdout, "{text}")?;
    stdout.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modern(version: &str) -> Value {
        json!({
            "_meta": { "io.modelcontextprotocol/protocolVersion": version }
        })
    }

    #[test]
    fn modern_requests_need_a_version() {
        let error = check_version(Era::Modern, &json!({})).expect("should reject");
        assert_eq!(error.code, -32602);
    }

    #[test]
    fn modern_requests_reject_unknown_versions() {
        let error = check_version(Era::Modern, &modern("1900-01-01")).expect("should reject");
        assert_eq!(error.code, -32022);
        assert_eq!(error.data.unwrap()["requested"], "1900-01-01");
    }

    #[test]
    fn modern_requests_accept_the_current_version() {
        assert!(check_version(Era::Modern, &modern(MODERN_VERSION)).is_none());
    }

    #[test]
    fn legacy_clients_skip_meta() {
        assert!(check_version(Era::Legacy, &json!({})).is_none());
    }
}
