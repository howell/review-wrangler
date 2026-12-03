//! What can stop a command.

/// An error to show the user.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Core(#[from] rw_core::Error),

    #[error("{0}")]
    Io(#[from] std::io::Error),

    #[error("cannot write JSON: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
