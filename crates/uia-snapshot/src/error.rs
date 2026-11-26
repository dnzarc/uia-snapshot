use thiserror::Error;

/// Errors returned by this crate.
#[derive(Debug, Error)]
pub enum Error {
    /// A Windows or COM call failed.
    #[error("windows call failed: {0}")]
    Windows(#[from] windows::core::Error),

    /// No top-level window matched the requested target.
    #[error("no matching window found")]
    NoWindow,

    /// The id was not present in the most recent snapshot.
    ///
    /// Node ids are only valid until the next snapshot is taken.
    #[error("node id {0} is not part of the last snapshot")]
    UnknownNode(u32),

    /// The element does not expose the pattern needed for this action.
    #[error("node {id} does not support {action}")]
    Unsupported {
        /// Snapshot id of the node.
        id: u32,
        /// Human readable action name, e.g. `invoke`.
        action: &'static str,
    },
}

/// Convenience alias used across the crate.
pub type Result<T> = std::result::Result<T, Error>;
