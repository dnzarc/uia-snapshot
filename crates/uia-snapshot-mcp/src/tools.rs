//! The six tools this server exposes and the state behind them.

use serde_json::{Value, json};
use uia_snapshot::{Action, Error, Session, Snapshot, SnapshotOptions, Target, View};

/// Process state: one UI Automation session plus the last snapshot, so actions
/// can name the node they touched and reject stale ids.
pub struct State {
    session: Session,
    last: Option<Snapshot>,
}

impl State {
    pub fn new() -> Result<Self, Error> {
        Ok(Self {
            session: Session::new()?,
            last: None,
        })
    }
}

/// Tool catalogue. Order is stable so clients can cache it.
pub fn definitions() -> Value {
    json!([
        {
            "name": "list_windows",
            "title": "List windows",
            "description": "List visible top-level windows with handle, process id, class and title. Use it to find the window to snapshot.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false
            }
        },
        {
            "name": "snapshot_window",
            "title": "Snapshot window",
            "description": "Snapshot a window's accessibility tree as compact numbered text. Every line is `[id] Role \"name\" @x,y wxh [value=\"...\"] [actions=...]`. Ids are valid only until the next snapshot_window call. Without `title` or `hwnd` the focused window is used.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": {
                        "type": "string",
                        "description": "Case-insensitive substring of the window title."
                    },
                    "hwnd": {
                        "type": "string",
                        "description": "Window handle from list_windows: decimal or 0x-prefixed hex."
                    },
                    "max_nodes": {
                        "type": "integer",
                        "minimum": 20,
                        "maximum": 2000,
                        "description": "Node budget. Defaults to 300."
                    },
                    "max_depth": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": 40,
                        "description": "Depth limit. Defaults to 12."
                    },
                    "raw": {
                        "type": "boolean",
                        "description": "Walk the raw tree instead of the control view. Much larger, use when nodes are missing."
                    },
                    "include_values": {
                        "type": "boolean",
                        "description": "Read control values. Defaults to true."
                    }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "click",
            "title": "Click node",
            "description": "Press a node from the last snapshot. Uses InvokePattern, then selection, then the legacy default action.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": {
                        "type": "integer",
                        "description": "Node id from the last snapshot."
                    }
                },
                "required": ["id"],
                "additionalProperties": false
            }
        },
        {
            "name": "set_value",
            "title": "Set text",
            "description": "Replace the text of an editable node from the last snapshot through ValuePattern.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": {
                        "type": "integer",
                        "description": "Node id from the last snapshot."
                    },
                    "text": {
                        "type": "string",
                        "description": "Replacement text."
                    }
                },
                "required": ["id", "text"],
                "additionalProperties": false
            }
        },
        {
            "name": "toggle",
            "title": "Toggle node",
            "description": "Flip a checkbox, radio button or toggle button from the last snapshot.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": {
                        "type": "integer",
                        "description": "Node id from the last snapshot."
                    }
                },
                "required": ["id"],
                "additionalProperties": false
            }
        },
        {
            "name": "focus",
            "title": "Focus node",
            "description": "Give keyboard focus to a node from the last snapshot without activating it.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": {
                        "type": "integer",
                        "description": "Node id from the last snapshot."
                    }
                },
                "required": ["id"],
                "additionalProperties": false
            }
        }
    ])
}

pub fn exists(name: &str) -> bool {
    matches!(
        name,
        "list_windows" | "snapshot_window" | "click" | "set_value" | "toggle" | "focus"
    )
}

/// Runs a tool call. `Err` becomes a tool execution error (`isError: true`), so
/// the model can read it and retry with better arguments.
pub fn call(state: &mut State, name: &str, arguments: &Value) -> Result<String, String> {
    match name {
        "list_windows" => Ok(list_windows()),
        "snapshot_window" => snapshot_window(state, arguments),
        "click" => action(state, arguments, "clicked", Action::Invoke),
        "set_value" => {
            let text = arguments
                .get("text")
                .and_then(Value::as_str)
                .ok_or("missing required argument: text")?;
            action(
                state,
                arguments,
                "typed into",
                Action::SetValue(text.to_string()),
            )
        }
        "toggle" => action(state, arguments, "toggled", Action::Toggle),
        "focus" => action(state, arguments, "focused", Action::Focus),
        other => Err(format!("unknown tool: {other}")),
    }
}

fn list_windows() -> String {
    let windows = uia_snapshot::list_windows();
    if windows.is_empty() {
        return "no visible top-level windows".to_string();
    }

    let mut out = String::new();
    for window in windows.iter().take(40) {
        out.push_str(&format!(
            "hwnd=0x{:X} pid={} class={} {:?}\n",
            window.hwnd_value() as usize,
            window.pid,
            window.class,
            window.title
        ));
    }
    if windows.len() > 40 {
        out.push_str(&format!("... {} more windows\n", windows.len() - 40));
    }
    out
}

fn snapshot_window(state: &mut State, arguments: &Value) -> Result<String, String> {
    let target = if let Some(hwnd) = arguments.get("hwnd") {
        Target::Hwnd(handle_value(hwnd)?)
    } else if let Some(title) = arguments.get("title").and_then(Value::as_str) {
        Target::TitleContains(title.to_string())
    } else {
        Target::Foreground
    };

    let mut options = SnapshotOptions {
        max_nodes: 300,
        ..SnapshotOptions::default()
    };
    if let Some(max_nodes) = arguments.get("max_nodes").and_then(Value::as_u64) {
        options.max_nodes = max_nodes.clamp(20, 2000) as usize;
    }
    if let Some(max_depth) = arguments.get("max_depth").and_then(Value::as_u64) {
        options.max_depth = max_depth.clamp(1, 40) as u32;
    }
    if arguments
        .get("raw")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        options.view = View::Raw;
    }
    if let Some(include) = arguments.get("include_values").and_then(Value::as_bool) {
        options.include_values = include;
    }

    let snapshot = state
        .session
        .snapshot(&target, &options)
        .map_err(friendly)?;
    let rendered = snapshot.render();
    let empty = snapshot.is_empty();
    state.last = Some(snapshot);

    if empty {
        return Ok(format!(
            "{rendered}\nno nodes matched; retry with raw=true or a higher max_depth"
        ));
    }
    Ok(rendered)
}

fn action(
    state: &mut State,
    arguments: &Value,
    verb: &str,
    action: Action,
) -> Result<String, String> {
    let id = arguments
        .get("id")
        .and_then(Value::as_u64)
        .ok_or("missing required argument: id")? as u32;

    let label = state
        .last
        .as_ref()
        .and_then(|snapshot| snapshot.nodes.iter().find(|node| node.id == id))
        .map(|node| format!("{} {:?}", node.role, node.name))
        .unwrap_or_else(|| "unknown node".to_string());

    state.session.act(id, &action).map_err(friendly)?;
    Ok(format!(
        "{verb} [{id}] {label}\nids may be stale now; call snapshot_window again to continue"
    ))
}

fn handle_value(value: &Value) -> Result<isize, String> {
    match value {
        Value::String(text) => {
            let text = text.trim();
            let parsed = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
                Some(hex) => isize::from_str_radix(hex, 16),
                None => text.parse::<isize>(),
            };
            parsed.map_err(|_| format!("invalid hwnd: {text}"))
        }
        Value::Number(number) => number
            .as_i64()
            .map(|number| number as isize)
            .ok_or_else(|| "invalid hwnd".to_string()),
        _ => Err("hwnd must be a string or an integer".to_string()),
    }
}

/// Turns crate errors into advice the model can act on.
fn friendly(error: Error) -> String {
    match error {
        Error::UnknownNode(id) => {
            format!("no node with id {id} in the last snapshot; call snapshot_window again")
        }
        Error::NoWindow => "no matching window; call list_windows to see what is open".to_string(),
        other => other.to_string(),
    }
}
