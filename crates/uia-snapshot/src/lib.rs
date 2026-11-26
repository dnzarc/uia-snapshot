//! Snapshot the Windows UI Automation tree as compact, LLM-friendly text or JSON.
//!
//! Desktop agents (computer use, RPA, accessibility tooling) all need the same
//! three things from Windows UI Automation:
//!
//! 1. a pruned, token-cheap view of what is on screen,
//! 2. stable handles they can act on, and
//! 3. a way to invoke those handles.
//!
//! `uia-snapshot` packages those three things so you do not reimplement the
//! tree walk, the control-type mapping and the pattern dispatch in every tool.
//!
//! ```no_run
//! use uia_snapshot::{Session, SnapshotOptions, Target};
//!
//! # fn main() -> uia_snapshot::Result<()> {
//! let mut session = Session::new()?;
//! let snapshot = session.snapshot(&Target::Foreground, &SnapshotOptions::default())?;
//! println!("{}", snapshot.render());
//!
//! if let Some(button) = snapshot.nodes.iter().find(|n| n.role == "Button") {
//!     session.invoke(button.id)?;
//! }
//! # Ok(())
//! # }
//! ```
//!
//! Node ids are scoped to the most recent snapshot: they are cheap, ordered
//! handles, not permanent identifiers.
#![cfg(windows)]

mod error;
mod session;
mod snapshot;
mod uia;
mod window;

pub use crate::error::{Error, Result};
pub use crate::session::{Action, Session, SnapshotOptions, Target, View};
pub use crate::snapshot::{ActionKind, Node, Rect, Snapshot, WindowMeta};
pub use crate::window::{WindowInfo, list_windows};

/// Re-exported so callers can pass window handles in without depending on `windows`.
pub use windows::Win32::Foundation::HWND;
