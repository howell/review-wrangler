//! What can stop a command.

/// An error to show the user.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Core(#[from] rw_core::Error),

    #[error("{0}")]
    Io(#[from] std::io::Error),

    #[error("cannot write JSON: {0}")]
    Json(serde_json::Error),

    /// Something the user asked for that cannot be done, in words.
    #[error("{0}")]
    Message(String),
}

impl From<serde_json::Error> for Error {
    /// A failure to write is an I/O error whichever writer met it, so that a
    /// reader who goes away ends `rw diff --json | head` as quietly as it ends
    /// `rw diff | head`.
    fn from(error: serde_json::Error) -> Self {
        match error.io_error_kind() {
            Some(kind) => Error::Io(std::io::Error::new(kind, error)),
            None => Error::Json(error),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
