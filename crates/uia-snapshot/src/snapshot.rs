//! The snapshot data model and its LLM-friendly renderer.

use serde::Serialize;
use windows::Win32::UI::Accessibility::IUIAutomationElement;

/// Maximum number of characters kept when rendering a name or value.
const RENDER_LIMIT: usize = 120;

/// Maximum number of characters captured for a value in the first place.
///
/// Guards against a `Document` control dumping an entire web page into memory.
const VALUE_CAPTURE_LIMIT: usize = 400;

/// What you can do with a node, derived from the UIA patterns it supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    /// `InvokePattern`: press the control.
    Invoke,
    /// `ValuePattern`: replace its text.
    SetValue,
    /// `SelectionItemPattern`: select it.
    Select,
    /// `TogglePattern`: flip its checked state.
    Toggle,
    /// `ExpandCollapsePattern`: expand or collapse it.
    ExpandCollapse,
    /// `ScrollItemPattern`: scroll it into view.
    ScrollIntoView,
}

impl ActionKind {
    /// Lowercase name used in rendered output and JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            ActionKind::Invoke => "invoke",
            ActionKind::SetValue => "set_value",
            ActionKind::Select => "select",
            ActionKind::Toggle => "toggle",
            ActionKind::ExpandCollapse => "expand_collapse",
            ActionKind::ScrollIntoView => "scroll_into_view",
        }
    }
}

/// Screen rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Rect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width in pixels.
    pub width: i32,
    /// Height in pixels.
    pub height: i32,
}

impl Rect {
    /// Center point, used for mouse fallbacks.
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.width / 2, self.y + self.height / 2)
    }

    fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }
}

/// Identity of the window the snapshot was taken from.
#[derive(Debug, Clone, Serialize)]
pub struct WindowMeta {
    /// Window handle, formatted as `0x...`.
    pub hwnd: String,
    /// Owning process id.
    pub pid: u32,
    /// Window title.
    pub title: String,
    /// Win32 window class.
    pub class: String,
}

/// One element of the automation tree.
#[derive(Debug, Serialize)]
pub struct Node {
    /// Handle for this snapshot only, assigned in depth-first order.
    pub id: u32,
    /// Depth below the window element; the window itself is 0.
    pub depth: u32,
    /// Stable English control type, e.g. `Button`, `Edit`, `ListItem`.
    pub role: String,
    /// Accessible name. Often the visible label.
    pub name: String,
    /// Current `ValuePattern` text, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// `AutomationId`, the most stable app-provided identifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub automation_id: Option<String>,
    /// Bounding rectangle. Absent for virtual or zero-sized elements.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rect: Option<Rect>,
    /// Whether the control accepts input right now.
    pub enabled: bool,
    /// Actions this node supports. Empty means read-only.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<ActionKind>,
    /// Live COM element, kept so [`crate::Session::act`] can dispatch without a
    /// second tree walk. Not serialized.
    #[serde(skip)]
    pub(crate) element: Option<IUIAutomationElement>,
}

impl Node {
    fn truncated_name(&self) -> String {
        truncate(&self.name, RENDER_LIMIT)
    }
}

/// A pruned view of one window's automation tree.
#[derive(Debug, Serialize)]
pub struct Snapshot {
    /// Which window this came from.
    pub window: WindowMeta,
    /// Nodes in depth-first order, ids ascending.
    pub nodes: Vec<Node>,
    /// True when `max_nodes` or `max_depth` cut the walk short.
    pub truncated: bool,
}

impl Snapshot {
    /// Number of nodes in the snapshot.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether the snapshot contains no nodes.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Renders the tree as compact text, roughly one line per node.
    ///
    /// ```text
    /// # Notepad "Untitled - Notepad" (hwnd=0x00010A2C, pid=1234, class=Notepad)
    /// [1] Window "Untitled - Notepad" @0,0 1280x800
    ///   [2] Document "Text editor" @0,120 1280x660 value="hello" actions=set_value
    ///   [3] MenuBar "" @0,0 1280x120
    /// ```
    pub fn render(&self) -> String {
        let mut out = String::with_capacity(64 + self.nodes.len() * 72);
        // Title bars are empty on shell windows such as the taskbar; the root
        // element name is the better label there.
        let title = if self.window.title.is_empty() {
            self.nodes
                .first()
                .map(|node| node.name.as_str())
                .unwrap_or("")
        } else {
            self.window.title.as_str()
        };
        out.push_str(&format!(
            "# {} {:?} (hwnd={}, pid={}, class={})\n",
            self.nodes
                .first()
                .map(|n| n.role.as_str())
                .unwrap_or("Window"),
            title,
            self.window.hwnd,
            self.window.pid,
            self.window.class
        ));

        for node in &self.nodes {
            for _ in 0..node.depth {
                out.push_str("  ");
            }
            out.push('[');
            out.push_str(&node.id.to_string());
            out.push_str("] ");
            out.push_str(&node.role);

            let name = node.truncated_name();
            if !name.is_empty() {
                out.push(' ');
                out.push_str(&format!("{:?}", name));
            }

            if let Some(rect) = node.rect.filter(|r| !r.is_empty()) {
                out.push_str(&format!(
                    " @{},{} {}x{}",
                    rect.x, rect.y, rect.width, rect.height
                ));
            }
            if !node.enabled {
                out.push_str(" disabled");
            }
            if let Some(value) = &node.value {
                out.push_str(" value=");
                out.push_str(&format!("{:?}", truncate(value, RENDER_LIMIT)));
            }
            if let Some(automation_id) = &node.automation_id {
                out.push_str(&format!(" id={:?}", truncate(automation_id, 64)));
            }
            if !node.actions.is_empty() {
                out.push_str(" actions=");
                for (i, action) in node.actions.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(action.as_str());
                }
            }
            out.push('\n');
        }

        if self.truncated {
            out.push_str("# truncated: raise max_nodes or max_depth to see more\n");
        }
        out
    }
}

/// Clips a string to `limit` characters, appending an ellipsis when cut.
pub(crate) fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out: String = text.chars().take(limit.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Caps captured value length so huge documents do not blow up memory.
pub(crate) fn cap_value(value: String) -> String {
    truncate(&value, VALUE_CAPTURE_LIMIT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot_with_one_node() -> Snapshot {
        Snapshot {
            window: WindowMeta {
                hwnd: "0x0000000000001234".into(),
                pid: 42,
                title: "Untitled - Notepad".into(),
                class: "Notepad".into(),
            },
            nodes: vec![Node {
                id: 1,
                depth: 0,
                role: "Window".into(),
                name: "Untitled - Notepad".into(),
                value: None,
                automation_id: None,
                rect: Some(Rect {
                    x: 0,
                    y: 0,
                    width: 800,
                    height: 600,
                }),
                enabled: true,
                actions: vec![ActionKind::Invoke],
                element: None,
            }],
            truncated: false,
        }
    }

    #[test]
    fn renders_header_and_node() {
        let text = snapshot_with_one_node().render();
        assert!(text.contains("hwnd=0x0000000000001234"));
        assert!(text.contains("[1] Window \"Untitled - Notepad\" @0,0 800x600 actions=invoke"));
    }

    #[test]
    fn truncates_long_text() {
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("abc", 4), "abc");
    }

    #[test]
    fn rect_center() {
        assert_eq!(
            Rect {
                x: 10,
                y: 20,
                width: 100,
                height: 50
            }
            .center(),
            (60, 45)
        );
    }
}
