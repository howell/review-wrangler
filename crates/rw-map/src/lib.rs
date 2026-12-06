//! Maps: reading one, checking it against a subject, and the starting map.
//!
//! See `docs/bible.md`: D-14, D-15, D-18, D-35, and Specifications → Map format v0.

pub mod canonical;
pub mod check;
pub mod parse;
pub mod rules;
pub mod starting;
pub mod store;
pub mod trees;
pub mod view;

pub use canonical::{canonical_json, revision_of};
pub use check::{
    Checked, Drafted, Held, NothingHeld, Tip, check_map, cite, draft, require_fixed_head,
};
pub use parse::{MAX_MAP_BYTES, Parsed, parse};
pub use rules::{Change, Replaced};
pub use starting::{starting_authors, starting_map};
pub use store::{Store, Stored};
pub use trees::{Fault, GitTrees, Trees};
