//! Protocol and map types, written once in Rust (D-08) and exported as JSON Schema.
//!
//! Everything RW sends over its local protocol, prints as JSON from the CLI, or
//! reads as a map is defined here. The JSON Schema in `schema/` and the
//! TypeScript types in `web/src/protocol/` are generated from these types; edit
//! the Rust and run `mise run gen`.
//!
//! See `docs/bible.md`: D-08, D-14, D-32, and Specifications → Map format v0
//! and Local protocol.

pub mod brain;
pub mod comment;
pub mod diff;
pub mod event;
pub mod map;
pub mod report;
pub mod rpc;
pub mod schema;
pub mod snippets;
pub mod subject;

pub use brain::{BrainParams, BrainStatus, HunkProgress, ReviewerBrain};
pub use comment::{Comment, CommentAnchor, CommentState, Comments, PlacedComment};
pub use diff::{
    DiffLine, FileDiff, FileStatus, HUNK_FORMAT, Hunk, HunkFormat, HunkId, HunkSummary,
    InvalidHunkId, LineKind, ModeChange, SubjectDiff, SubjectHunks,
};
pub use map::{MapRevision, REVISION_FORMAT, RwMap};
pub use report::{
    MapCoverage, MapProblem, MapReport, MapRevisionSummary, MapRevisions, MapSource, MapView,
    MapWarning,
};
pub use subject::{Revision, RevisionKind, Subject, SubjectKind, SubjectSpec};
