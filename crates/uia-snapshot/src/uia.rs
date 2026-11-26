//! Small UIA helpers: control-type naming and pattern probing.

use windows::Win32::UI::Accessibility::*;

/// Maps a `UIA_CONTROLTYPE_ID` value to a short, English, stable name.
///
/// The localized control type is what a screen reader announces, but it changes
/// with the OS language; agents need something stable, so we use the raw ids.
pub fn role_name(control_type: i32) -> &'static str {
    match control_type {
        50000 => "Button",
        50001 => "Calendar",
        50002 => "CheckBox",
        50003 => "ComboBox",
        50004 => "Edit",
        50005 => "Hyperlink",
        50006 => "Image",
        50007 => "ListItem",
        50008 => "List",
        50009 => "Menu",
        50010 => "MenuBar",
        50011 => "MenuItem",
        50012 => "ProgressBar",
        50013 => "RadioButton",
        50014 => "ScrollBar",
        50015 => "Slider",
        50016 => "Spinner",
        50017 => "StatusBar",
        50018 => "Tab",
        50019 => "TabItem",
        50020 => "Text",
        50021 => "ToolBar",
        50022 => "ToolTip",
        50023 => "Tree",
        50024 => "TreeItem",
        50025 => "Custom",
        50026 => "Group",
        50027 => "Thumb",
        50028 => "DataGrid",
        50029 => "DataItem",
        50030 => "Document",
        50031 => "SplitButton",
        50032 => "Window",
        50033 => "Pane",
        50034 => "Header",
        50035 => "HeaderItem",
        50036 => "Table",
        50037 => "TitleBar",
        50038 => "Separator",
        50039 => "SemanticZoom",
        50040 => "AppBar",
        _ => "Unknown",
    }
}

/// Roles that carry no information on their own; they are only kept when they
/// have children worth showing.
pub fn is_structural(role: &str) -> bool {
    matches!(role, "Pane" | "Group" | "Custom" | "Unknown")
}

/// Which UIA patterns the element supports, in the order we report them.
pub(crate) fn probe_actions(element: &IUIAutomationElement) -> Vec<crate::ActionKind> {
    use crate::ActionKind;

    let mut actions = Vec::new();
    // Each `GetCurrentPatternAs` is one COM round trip, so only probe the
    // patterns we can actually dispatch. See `session::Session::act`.
    unsafe {
        if element
            .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            .is_ok()
        {
            actions.push(ActionKind::Invoke);
        }
        if element
            .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .is_ok()
        {
            actions.push(ActionKind::SetValue);
        }
        if element
            .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
            .is_ok()
        {
            actions.push(ActionKind::Select);
        }
        if element
            .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
            .is_ok()
        {
            actions.push(ActionKind::Toggle);
        }
        if element
            .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
            .is_ok()
        {
            actions.push(ActionKind::ExpandCollapse);
        }
    }
    actions
}

/// Reads the `ValuePattern` text of an element, if it has one.
pub(crate) fn read_value(element: &IUIAutomationElement) -> Option<String> {
    unsafe {
        let pattern = element
            .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .ok()?;
        let value = pattern.CurrentValue().ok()?.to_string();
        if value.is_empty() { None } else { Some(value) }
    }
}
