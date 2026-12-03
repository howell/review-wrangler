//! Subjects, git access, the diff engine and hunks.
//!
//! See `docs/bible.md`: D-11, D-12, and Specifications → Hunk identity and CLI.

pub mod diff;
pub mod error;
pub mod git;

pub use error::{Error, Result};
pub use git::Git;
