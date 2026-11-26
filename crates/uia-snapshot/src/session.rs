//! The stateful session: one COM/UIA connection, one snapshot, one handle map.

use std::collections::HashMap;

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Accessibility::*;
use windows::core::BSTR;

use crate::error::{Error, Result};
use crate::snapshot::{Node, Rect, Snapshot, WindowMeta, cap_value};
use crate::uia::{is_structural, probe_actions, read_value, role_name};
use crate::window::{self, WindowInfo};

/// Which UIA tree to walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// Content and control elements only. Far fewer nodes, usually what an agent
    /// wants; this is the default.
    Control,
    /// Every element, including layout-only panes. Use when Control hides
    /// something you need.
    Raw,
}

/// Knobs for tuning the trade-off between completeness and tokens.
#[derive(Debug, Clone)]
pub struct SnapshotOptions {
    /// Hard cap on nodes. The walk stops and `Snapshot::truncated` is set.
    pub max_nodes: usize,
    /// Deepest level to descend from the window element.
    pub max_depth: u32,
    /// Drop zero-sized or off-screen leaves, which agents cannot act on.
    pub skip_offscreen: bool,
    /// Tree view to walk.
    pub view: View,
    /// Read `ValuePattern` text for each node. Turn off to save time.
    pub include_values: bool,
}

impl Default for SnapshotOptions {
    fn default() -> Self {
        Self {
            max_nodes: 500,
            max_depth: 12,
            skip_offscreen: true,
            view: View::Control,
            include_values: true,
        }
    }
}

/// Which window to snapshot.
#[derive(Debug, Clone)]
pub enum Target {
    /// The window with keyboard focus.
    Foreground,
    /// A specific native handle, as returned by [`crate::list_windows`].
    Hwnd(isize),
    /// First visible window of a process.
    Pid(u32),
    /// First visible window whose title contains this text, case-insensitively.
    TitleContains(String),
}

/// Something to do with a node from the last snapshot.
#[derive(Debug, Clone)]
pub enum Action {
    /// Press it: `InvokePattern`, falling back to select and then the legacy
    /// default action.
    Invoke,
    /// Replace its text through `ValuePattern`.
    SetValue(String),
    /// Select it through `SelectionItemPattern`.
    Select,
    /// Flip a checkbox or toggle button.
    Toggle,
    /// Move keyboard focus to it.
    Focus,
    /// Scroll it into view without activating it.
    ScrollIntoView,
}

/// Owns the UIA connection and the node handles of the latest snapshot.
///
/// Create one per worker thread. `Session` is not `Send` because COM
/// apartment-bound interfaces are not.
pub struct Session {
    uia: IUIAutomation,
    handles: HashMap<u32, IUIAutomationElement>,
}

impl Session {
    /// Initializes COM (multithreaded apartment) and connects to UI Automation.
    ///
    /// Safe to call when COM is already initialized with another model; the
    /// resulting error is ignored on purpose.
    pub fn new() -> Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            Ok(Self {
                uia,
                handles: HashMap::new(),
            })
        }
    }

    /// Walks the tree and replaces the handle map.
    ///
    /// Ids from any previous snapshot become invalid.
    pub fn snapshot(&mut self, target: &Target, options: &SnapshotOptions) -> Result<Snapshot> {
        let info = self.resolve(target)?;
        let root = unsafe { self.uia.ElementFromHandle(info.hwnd) }?;
        let walker = unsafe {
            match options.view {
                View::Control => self.uia.ControlViewWalker(),
                View::Raw => self.uia.RawViewWalker(),
            }
        }?;

        let mut builder = Builder {
            walker: &walker,
            options,
            built: 0,
            truncated: false,
        };
        let raw = builder.build(&root, 0);

        let mut nodes = Vec::new();
        let mut handles = HashMap::new();
        let mut next_id = 1;
        if let Some(raw) = raw {
            flatten(raw, 0, &mut next_id, &mut nodes, &mut handles);
        }
        self.handles = handles;

        Ok(Snapshot {
            window: WindowMeta {
                hwnd: format!("0x{:X}", info.hwnd_value() as usize),
                pid: info.pid,
                title: info.title,
                class: info.class,
            },
            nodes,
            truncated: builder.truncated,
        })
    }

    /// Performs an action on a node from the last snapshot.
    pub fn act(&mut self, id: u32, action: &Action) -> Result<()> {
        let element = self.handles.get(&id).ok_or(Error::UnknownNode(id))?.clone();

        match action {
            Action::Invoke => invoke(&element, id),
            Action::SetValue(text) => {
                let pattern = unsafe {
                    element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                }
                .map_err(|_| Error::Unsupported {
                    id,
                    action: "set_value",
                })?;
                unsafe { pattern.SetValue(&BSTR::from(text.as_str())) }?;
                Ok(())
            }
            Action::Select => {
                let pattern = unsafe {
                    element.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                        UIA_SelectionItemPatternId,
                    )
                }
                .map_err(|_| Error::Unsupported {
                    id,
                    action: "select",
                })?;
                unsafe { pattern.Select() }?;
                Ok(())
            }
            Action::Toggle => {
                let pattern = unsafe {
                    element.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                }
                .map_err(|_| Error::Unsupported {
                    id,
                    action: "toggle",
                })?;
                unsafe { pattern.Toggle() }?;
                Ok(())
            }
            Action::Focus => {
                unsafe { element.SetFocus() }?;
                Ok(())
            }
            Action::ScrollIntoView => {
                let pattern = unsafe {
                    element.GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(
                        UIA_ScrollItemPatternId,
                    )
                }
                .map_err(|_| Error::Unsupported {
                    id,
                    action: "scroll_into_view",
                })?;
                unsafe { pattern.ScrollIntoView() }?;
                Ok(())
            }
        }
    }

    /// Shorthand for [`Action::Invoke`].
    pub fn invoke(&mut self, id: u32) -> Result<()> {
        self.act(id, &Action::Invoke)
    }

    /// Shorthand for [`Action::SetValue`].
    pub fn set_value(&mut self, id: u32, text: impl Into<String>) -> Result<()> {
        self.act(id, &Action::SetValue(text.into()))
    }

    /// Shorthand for [`Action::Focus`].
    pub fn focus(&mut self, id: u32) -> Result<()> {
        self.act(id, &Action::Focus)
    }

    fn resolve(&self, target: &Target) -> Result<WindowInfo> {
        match target {
            Target::Foreground => window::foreground(),
            Target::Hwnd(hwnd) => window::from_hwnd(*hwnd),
            Target::Pid(pid) => window::find_by_pid(*pid),
            Target::TitleContains(title) => window::find_by_title(title),
        }
    }
}

/// `InvokePattern` first, then the two patterns apps use instead of it.
fn invoke(element: &IUIAutomationElement, id: u32) -> Result<()> {
    unsafe {
        if let Ok(pattern) =
            element.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            && pattern.Invoke().is_ok()
        {
            return Ok(());
        }
        if let Ok(pattern) = element
            .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
            && pattern.Select().is_ok()
        {
            return Ok(());
        }
        if let Ok(pattern) = element.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
            UIA_LegacyIAccessiblePatternId,
        ) && pattern.DoDefaultAction().is_ok()
        {
            return Ok(());
        }
    }
    Err(Error::Unsupported {
        id,
        action: "invoke",
    })
}

struct RawNode {
    node: Node,
    children: Vec<RawNode>,
}

struct Builder<'a> {
    walker: &'a IUIAutomationTreeWalker,
    options: &'a SnapshotOptions,
    built: usize,
    truncated: bool,
}

impl Builder<'_> {
    fn build(&mut self, element: &IUIAutomationElement, depth: u32) -> Option<RawNode> {
        if depth > self.options.max_depth {
            return None;
        }
        if self.built >= self.options.max_nodes {
            self.truncated = true;
            return None;
        }

        let mut children = Vec::new();
        if depth < self.options.max_depth {
            let mut cursor = unsafe { self.walker.GetFirstChildElement(element) }.ok();
            while let Some(child) = cursor {
                if self.built >= self.options.max_nodes {
                    self.truncated = true;
                    break;
                }
                if let Some(node) = self.build(&child, depth + 1) {
                    children.push(node);
                }
                cursor = unsafe { self.walker.GetNextSiblingElement(&child) }.ok();
            }
        }

        let (mut node, offscreen) = self.read(element, depth)?;
        if offscreen && self.options.skip_offscreen && children.is_empty() {
            return None;
        }

        // A nameless wrapper with a single child is pure layout: Chrome and
        // Electron stack five of them around every control. Promote the child
        // instead of spending a line per wrapper.
        if is_structural(&node.role)
            && node.name.trim().is_empty()
            && node.value.is_none()
            && node.actions.is_empty()
            && children.len() == 1
        {
            return children.pop();
        }

        let informative = !node.name.trim().is_empty()
            || node.value.is_some()
            || !node.actions.is_empty()
            || !children.is_empty();
        if !informative && is_structural(&node.role) {
            return None;
        }
        if node.role == "Text" && node.name.trim().is_empty() && children.is_empty() {
            return None;
        }

        node.element = Some(element.clone());
        self.built += 1;
        Some(RawNode { node, children })
    }

    fn read(&self, element: &IUIAutomationElement, depth: u32) -> Option<(Node, bool)> {
        let control_type = unsafe { element.CurrentControlType() }.ok()?;
        let role = role_name(control_type.0);

        let name = unsafe { element.CurrentName() }
            .map(|name| name.to_string())
            .unwrap_or_default();
        let automation_id = unsafe { element.CurrentAutomationId() }
            .ok()
            .map(|id| id.to_string())
            .filter(|id| !id.is_empty());
        let enabled = unsafe { element.CurrentIsEnabled() }
            .map(|value| value.as_bool())
            .unwrap_or(true);
        let offscreen = unsafe { element.CurrentIsOffscreen() }
            .map(|value| value.as_bool())
            .unwrap_or(false);
        let rect = unsafe { element.CurrentBoundingRectangle() }
            .ok()
            .map(|rect| Rect {
                x: rect.left,
                y: rect.top,
                width: rect.right - rect.left,
                height: rect.bottom - rect.top,
            })
            .filter(|rect| rect.width > 0 && rect.height > 0);
        let value = if self.options.include_values {
            read_value(element).map(cap_value)
        } else {
            None
        };

        Some((
            Node {
                id: 0,
                depth,
                role: role.to_string(),
                name,
                value,
                automation_id,
                rect,
                enabled,
                actions: probe_actions(element),
                element: None,
            },
            offscreen,
        ))
    }
}

/// Assigns ids in depth-first/pre-order order and records live elements.
fn flatten(
    raw: RawNode,
    depth: u32,
    next_id: &mut u32,
    nodes: &mut Vec<Node>,
    handles: &mut HashMap<u32, IUIAutomationElement>,
) {
    let RawNode { mut node, children } = raw;
    node.id = *next_id;
    node.depth = depth;
    *next_id += 1;

    if let Some(element) = node.element.take() {
        handles.insert(node.id, element);
    }
    nodes.push(node);

    for child in children {
        flatten(child, depth + 1, next_id, nodes, handles);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_options_are_agent_sized() {
        let options = SnapshotOptions::default();
        assert_eq!(options.view, View::Control);
        assert!(options.max_nodes >= 100);
        assert!(options.max_depth >= 8);
    }

    #[test]
    fn unknown_id_is_reported() {
        let mut session = Session::new().expect("uia");
        let error = session.invoke(9999).unwrap_err();
        assert!(matches!(error, Error::UnknownNode(9999)));
    }
}
