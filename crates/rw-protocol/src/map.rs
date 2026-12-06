//! Map format v0 and the open snippet envelope.
//!
//! These types are the format: the JSON Schema published in `spec/` is
//! generated from them (D-08). They say what a map looks like. Whether a map
//! is valid for a subject is decided by the rules in the Bible, which
//! `rw-map` checks.
//!
//! See `docs/bible.md`: D-14, D-15, D-18, D-32, D-35, and Specifications → Map format v0.

use std::collections::BTreeMap;
use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::diff::{HunkFormat, HunkId};

/// Fields this version of RW does not know. They are kept and written back
/// unchanged, so a round trip through an older RW loses nothing (D-14).
pub type UnknownFields = BTreeMap<String, Value>;

/// The revision format RW computes: the `m1` in `m1_…` IDs.
pub const REVISION_FORMAT: &str = "m1";

/// The number of hex digits after the `m1_` prefix: 16 bytes of SHA-256.
const REVISION_HEX_LEN: usize = 32;

/// Names one revision of a map (D-18): `m1_` followed by 32 lowercase hex
/// digits, taken from a hash of the map's canonical JSON.
///
/// An edited map never keeps its ID, and a reformatted one never loses it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct MapRevision(String);

/// A string that is not a well-formed map revision ID.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "`{0}` is not a map revision ID: expected `m1_` followed by 32 lowercase hex digits, as `rw map log` prints them"
)]
pub struct InvalidMapRevision(pub String);

impl MapRevision {
    /// Checks and wraps a revision ID.
    pub fn new(id: impl Into<String>) -> Result<Self, InvalidMapRevision> {
        let id = id.into();
        let well_formed = id.strip_prefix("m1_").is_some_and(|hex| {
            hex.len() == REVISION_HEX_LEN
                && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        });
        if well_formed { Ok(Self(id)) } else { Err(InvalidMapRevision(id)) }
    }

    /// Builds an ID from the first 16 bytes of the map's SHA-256 digest.
    pub fn from_digest_prefix(prefix: [u8; 16]) -> Self {
        use fmt::Write;
        let mut id = String::with_capacity(3 + REVISION_HEX_LEN);
        id.push_str("m1_");
        for byte in prefix {
            write!(id, "{byte:02x}").expect("writing to a String cannot fail");
        }
        Self(id)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for MapRevision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for MapRevision {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let id = String::deserialize(deserializer)?;
        Self::new(id).map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for MapRevision {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "MapRevision".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "Names one revision of a map: `m1_` followed by 32 lowercase hex digits, taken from a hash of the map's canonical JSON. An edited map never keeps its ID, and a reformatted one never loses it.",
            "type": "string",
            "pattern": "^m1_[0-9a-f]{32}$"
        })
    }
}

/// The deepest level a node may have (D-19). A map is as deep as its change
/// needs, and no honest map comes near this: it is there because a map is
/// untrusted input, and whatever reads one should know how deep it can be.
pub const MAX_LEVEL: u8 = 8;

/// Reads a node's level, which is 0 to `MAX_LEVEL`.
fn level<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    let level = u8::deserialize(deserializer)?;
    if level > MAX_LEVEL {
        return Err(serde::de::Error::custom(format!(
            "a level is 0 to {MAX_LEVEL}, not {level}: no map is deeper than level {MAX_LEVEL}"
        )));
    }
    Ok(level)
}

/// The map format version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum MapFormat {
    #[default]
    #[serde(rename = "rw-map/0")]
    V0,
}

/// RW's reviewable explanation of a subject: a tree of chapters at several
/// levels of detail, with citations and a coverage ledger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RwMap {
    pub format: MapFormat,
    pub hunk_format: HunkFormat,
    pub subject: MapSubject,
    pub provenance: Provenance,
    /// The level 0 node.
    pub root: MapNode,
    /// Hunks no chapter covers. Together with every leaf's `covers`, this is the coverage ledger.
    pub unmapped: Vec<HunkId>,
    pub claims: Vec<Claim>,
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

/// The change a map describes.
///
/// A map belongs to a pair of trees (D-18): hunk IDs depend on nothing else, so
/// RW checks a map against the two trees and files it under them. The
/// revisions are kept for the record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MapSubject {
    /// The ID of the base tree.
    pub base_tree: String,
    /// The ID of the head tree.
    pub head_tree: String,
    /// The base revision its author wrote the map against.
    pub base: String,
    /// The head revision its author wrote the map against.
    pub head: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forge: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<u64>,
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

/// Who wrote a map, and when (D-35).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Provenance {
    /// Everyone who wrote part of the map, oldest first. Never empty. In a
    /// draft this is the author's own statement, as untrusted as the rest.
    #[schemars(length(min = 1))]
    pub authors: Vec<MapAuthor>,
    /// The revision this map was made from (D-18): an earlier revision for the
    /// same change, or the map of an earlier head. Absent for a first map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<MapRevision>,
    pub rw_version: String,
    /// When the map was written, as an RFC 3339 timestamp.
    pub created_at: String,
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

/// One author of a map: a person, a coding agent, or RW itself (D-35).
///
/// The format and the checks are the same whoever wrote a map. Only RW names
/// itself as an author.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum MapAuthor {
    /// A person who wrote or edited the map.
    Person {
        name: String,
        #[serde(flatten)]
        unknown: UnknownFields,
    },
    /// A coding agent outside RW, such as the one that made the change.
    Agent {
        /// The model the agent says it ran on.
        model: String,
        /// The agent itself, such as `claude-code`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(flatten)]
        unknown: UnknownFields,
    },
    /// RW itself. Without a model, RW computed its part from the diff alone.
    Rw {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        /// The hash of the prompt a model was given (D-30).
        #[serde(default, rename = "promptHash", skip_serializing_if = "Option::is_none")]
        prompt_hash: Option<String>,
        #[serde(flatten)]
        unknown: UnknownFields,
    },
}

/// One node of a map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MapNode {
    /// Stable across revisions and refreshes where possible.
    pub id: String,
    /// How deep the node is: 0 for the root, which is the overview, and one
    /// more than its parent's for every chapter below it, 8 at most (D-19).
    /// The source is below every node and is never authored.
    #[schemars(range(min = 0, max = 8))]
    #[serde(deserialize_with = "level")]
    pub level: u8,
    pub kind: NodeKind,
    pub title: String,
    pub body: Vec<BodyItem>,
    /// What the prose cites. Prose refers to these as `[[c1]]`, `[[c2]]`, and so on.
    pub cites: Vec<Anchor>,
    /// The hunks this node accounts for. Leaves only: a node with children covers nothing itself.
    pub covers: Vec<HunkId>,
    /// Cross-references. These do not count as coverage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub see_also: Option<Vec<HunkId>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<Risk>,
    pub children: Vec<MapNode>,
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

impl MapNode {
    /// This node and every node under it, in map order: a node before the
    /// nodes it holds. A map is a tree of any depth (D-19), so whatever
    /// looks for a node or adds up hunks goes through here and not through
    /// a fixed number of levels.
    pub fn walk(&self) -> Vec<&MapNode> {
        fn visit<'a>(node: &'a MapNode, out: &mut Vec<&'a MapNode>) {
            out.push(node);
            for child in &node.children {
                visit(child, out);
            }
        }
        let mut out = Vec::new();
        visit(self, &mut out);
        out
    }

    /// Every chapter under this node, at any depth, in map order.
    pub fn chapters(&self) -> Vec<&MapNode> {
        self.walk().split_off(1)
    }

    /// The hunks this node accounts for: its own if it is a leaf, and
    /// otherwise those of every leaf under it, in map order.
    pub fn hunks(&self) -> Vec<HunkId> {
        self.walk().into_iter().flat_map(|node| node.covers.iter().cloned()).collect()
    }
}

/// What a map node is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum NodeKind {
    Summary,
    Chapter,
    Pattern,
    Snippet,
}

/// How much care a chapter calls for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Risk {
    Low,
    Medium,
    High,
}

/// One item in a node's body: an object with exactly one of these keys.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum BodyItem {
    /// Text. A marker `[[cN]]` refers to the Nth of the node's `cites`,
    /// counting from 1. A blank line separates paragraphs, and text between
    /// backticks is code. Nothing in it is ever read as HTML.
    Prose(String),
    Diagram(Diagram),
    Snippet(Box<Snippet>),
}

/// A diagram, as source text in a named language. Until RW draws diagrams it
/// shows the source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Diagram {
    /// The diagram language, such as `mermaid`.
    pub format: String,
    pub source: String,
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

/// A link to lines of code. It resolves when `file` is a path in its side's
/// tree, the blob at that path is `blobSha`, the range lies inside the file,
/// and the quote equals those lines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Anchor {
    /// The file's path in its side's tree, with `/` separators.
    pub file: String,
    pub side: Side,
    /// The ID of the blob at that path.
    pub blob_sha: String,
    /// The first and last line, 1-based and inclusive.
    pub range: (u32, u32),
    /// The text of those lines as the file has them, each with its line
    /// ending. The last line's ending may be left off, and `rw map cite`
    /// leaves it off.
    pub quote: String,
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

/// Which revision of a subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Base,
    Head,
}

/// One piece of evidence or context in a map, in an open envelope (D-32).
///
/// Built-in kinds are `rw/diff`, `rw/context`, `rw/test`, `rw/example` and
/// `rw/finding`; plugins add their own, such as `linear/issue`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Snippet {
    pub id: String,
    /// `namespace/name`, such as `rw/diff`.
    #[schemars(regex(pattern = r"^[a-z0-9][a-z0-9_-]*/[a-z0-9][a-z0-9_-]*$"))]
    pub kind: String,
    pub kind_version: u32,
    /// `rw`, or the name of the plugin that supplied the snippet.
    pub provider: String,
    pub anchors: Vec<SnippetAnchor>,
    /// Matches the kind's published schema. Absent when the snippet is private and the map is shared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    /// A standard view, or `app` for an MCP Apps view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    /// Required: what the CLI, agents and forges show.
    pub fallback: Fallback,
    pub trust: Trust,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SnippetSource>,
    pub visibility: Visibility,
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

/// What a snippet attaches to: lines of code, a map node, a claim, or the whole subject.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum SnippetAnchor {
    Code(Anchor),
    Node {
        /// A map node's `id`.
        node: String,
        #[serde(flatten)]
        unknown: UnknownFields,
    },
    Claim {
        /// An index into the map's `claims`, counting from 0.
        claim: u32,
        #[serde(flatten)]
        unknown: UnknownFields,
    },
    Subject {
        /// Always `true`.
        #[schemars(extend("const" = true))]
        subject: bool,
        #[serde(flatten)]
        unknown: UnknownFields,
    },
}

/// The plain-text version every snippet carries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Fallback {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

/// How evidence was obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Trust {
    /// It actually ran, under RW or in imported CI results.
    Executed,
    /// Computed without running.
    Derived,
    /// Written by a model, not run.
    Illustrative,
    /// Fetched from an outside system, not checked by RW.
    Reported,
}

/// Where a snippet's data came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SnippetSource {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched_at: Option<String>,
    /// The outside system's own reference, such as `LIN-123`.
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

/// Whether a snippet's data may leave this machine inside a shared map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Visibility {
    Shareable,
    Private,
}

/// A statement about behavior that RW tries to support with evidence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Claim {
    pub text: String,
    pub source: ClaimSource,
    pub evidence: Vec<Evidence>,
    pub status: ClaimStatus,
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

/// Where a claim was taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ClaimSource {
    Pr,
    Issue,
    Map,
    Goals,
    Plugin,
}

/// Whether the evidence bears a claim out. Only RW's claims check sets this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ClaimStatus {
    Supported,
    Contradicted,
    Untested,
}

/// A test result tied to a claim, recorded on both base and head.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    pub test: String,
    pub written: TestAuthor,
    pub base: Outcome,
    pub head: Outcome,
    pub covers: Vec<HunkId>,
    /// The hash of the recipe the test ran in.
    pub env: String,
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

/// Whether a test belongs to the project or was written by RW.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum TestAuthor {
    Project,
    Rw,
}

/// The result of one test run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Pass,
    Fail,
    Error,
    Skipped,
}
