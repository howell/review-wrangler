//! What RW says about a map it was asked to check.
//!
//! `rw map validate --json` prints a [`MapReport`], and `map.validate` returns
//! one. Each problem names the rule it breaks, by its number in the Bible's
//! list (Specifications → Map format v0), and says where in the map it is, so
//! that an agent can fix the map and hand it back.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::map::{MapAuthor, MapRevision, RwMap};
use crate::subject::Subject;

/// The result of checking one map against one subject.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MapReport {
    /// Whether the map is a valid map of the subject: no problems.
    pub valid: bool,
    /// The subject RW resolved itself and checked the map against.
    pub subject: Subject,
    /// The map's revision ID. Absent when the file could not be read as JSON.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<MapRevision>,
    /// True when `rw map draft` kept the map as a revision, which makes it
    /// the canonical map of the change. Checking alone never stores.
    #[serde(default, skip_serializing_if = "is_false")]
    pub stored: bool,
    /// Why the map is not valid. Empty when it is.
    pub problems: Vec<MapProblem>,
    /// Things worth a look that do not make the map invalid.
    pub warnings: Vec<MapWarning>,
    /// How the map accounts for the subject's hunks. Absent when the map
    /// could not be read, or was written for another change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<MapCoverage>,
}

/// One reason a map is not valid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MapProblem {
    /// The rule this breaks: its number, 1 to 8, in the Bible's list of what
    /// makes a map valid. Rules 1 to 7 need only the map and the repository.
    /// Rule 8, that a revision names the one it replaces, depends on the
    /// maps RW holds.
    #[schemars(range(min = 1, max = 8))]
    pub rule: u8,
    /// RW's short name for this kind of problem, such as `hunk-not-covered`.
    pub code: String,
    /// Where in the map, as a JSON Pointer (RFC 6901) such as
    /// `/root/children/1/cites/0/quote`. Empty for the map as a whole.
    pub at: String,
    /// What is wrong, in words.
    pub message: String,
    /// What to do about it, when RW can tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

/// Something worth a look that does not make a map invalid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MapWarning {
    /// RW's short name for this kind of warning, such as `title-long`.
    pub code: String,
    /// Where in the map, as a JSON Pointer.
    pub at: String,
    pub message: String,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// The revisions of one change's map that RW holds: what `rw map log --json`
/// prints and `map.revisions` returns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MapRevisions {
    pub subject: Subject,
    /// The canonical map's history first, newest to oldest, then any other
    /// revision RW holds for the change, such as its starting map.
    pub revisions: Vec<MapRevisionSummary>,
}

/// One revision of a map, without its content.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MapRevisionSummary {
    pub revision: MapRevision,
    /// The revision it was made from, when it names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<MapRevision>,
    /// When its author says it was written.
    pub created_at: String,
    pub authors: Vec<MapAuthor>,
    /// Whether this is the map RW shows for the change.
    pub canonical: bool,
    /// How many chapters it has, at levels 1 and 2 together.
    pub chapters: u32,
    /// How many hunks it leaves unmapped.
    pub unmapped: u32,
}

/// The map RW shows for a subject: what `map.get` returns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MapView {
    /// The subject RW resolved. The page holds its diff from `subject.hunks`
    /// and checks that both answers are for the same two trees.
    pub subject: Subject,
    pub source: MapSource,
    /// The map. Absent when `source` is `none`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<RwMap>,
    /// The map's revision ID. Absent when `source` is `none`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<MapRevision>,
    /// Why the subject has no map, in words, when `source` is `none`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// What checking a written map against the subject found. A map RW
    /// stored was valid then; this says whether it still is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<MapReport>,
}

/// Where the map RW shows for a subject came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum MapSource {
    /// A person or an agent wrote it, and RW holds it as a revision.
    Written,
    /// Nobody has written one: RW computed the starting map from the diff.
    Starting,
    /// The subject has no map, such as the working tree, which changes under one.
    None,
}

/// How a map accounts for a subject's hunks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MapCoverage {
    /// How many hunks the subject has.
    pub hunks: u32,
    /// How many of them a chapter covers.
    pub covered: u32,
    /// How many of them the map lists as unmapped.
    pub unmapped: u32,
}
