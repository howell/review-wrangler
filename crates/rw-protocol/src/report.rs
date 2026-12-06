//! What RW says about a map it was asked to check.
//!
//! `rw map validate --json` prints a [`MapReport`], and `map.validate` returns
//! one. Each problem names the rule it breaks, by its number in the Bible's
//! list (Specifications → Map format v0), and says where in the map it is, so
//! that an agent can fix the map and hand it back.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::map::MapRevision;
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
    /// The rule this breaks: its number, 1 to 7, in the Bible's list of what
    /// makes a map valid.
    #[schemars(range(min = 1, max = 7))]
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
