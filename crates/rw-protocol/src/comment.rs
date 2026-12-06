//! Comments: a reviewer's remarks on a subject, shaped like Web Annotations.
//!
//! A comment has a body and anchors: lines of code, a chapter of the map, or
//! a snippet. Comments are stored locally and delivered through sinks, which
//! arrive with the agent loop (M2) and the forges (M3). In M1 a comment has
//! one anchor, and is delivered by exporting it as markdown.
//!
//! See `docs/bible.md`: D-22, D-36, and Specifications → Comments and translation.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::map::{Anchor, MapRevision, UnknownFields};
use crate::subject::{Subject, SubjectSpec};

/// One comment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    pub id: String,
    /// Who wrote it: the reviewer's name.
    pub author: String,
    /// The comment itself, as text. It is shown as text, never as HTML.
    pub body: String,
    /// What it is about. The first is the primary anchor. A reply has none
    /// of its own: it is about what the comment it answers is about.
    pub anchors: Vec<CommentAnchor>,
    /// The comment this one answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    pub state: CommentState,
    /// The map revision that answered it, when one did (D-36).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_by: Option<MapRevision>,
    /// Where it is on a forge, once it has been posted to one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forge: Option<ForgeComment>,
    pub created_at: String,
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

/// What a comment is about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum CommentAnchor {
    /// Lines of a file on one side of the change, as a map cites them.
    Code(Anchor),
    /// A chapter of the map, at any depth.
    Node {
        /// The node's `id`.
        node: String,
        /// The map revision it was written against, so that the comment
        /// keeps the text it was about when the chapter is reworded.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        map: Option<MapRevision>,
        #[serde(flatten)]
        unknown: UnknownFields,
    },
    /// A snippet of the map, by its `id`.
    Snippet {
        snippet: String,
        #[serde(flatten)]
        unknown: UnknownFields,
    },
}

/// Where a comment is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum CommentState {
    /// Being written.
    Draft,
    /// Written, and not yet delivered to a sink.
    Pending,
    /// Delivered to a sink.
    Posted,
    /// Answered, by a change to the code or to the map.
    Resolved,
    /// Its anchor could not be placed in the revision at hand. It is flagged,
    /// never dropped.
    Orphaned,
}

/// A comment's place on a forge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ForgeComment {
    pub kind: ForgeKind,
    pub id: String,
    pub url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ForgeKind {
    Github,
    Gitlab,
}

/// The comments on a subject: what `rw comments list --json` prints and
/// `comments.list` returns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Comments {
    pub subject: Subject,
    /// Oldest first. A reply comes after the comment it answers.
    pub comments: Vec<PlacedComment>,
}

/// A comment, and whether what it is about is still there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlacedComment {
    pub comment: Comment,
    /// Whether its anchor resolves in the revision at hand: the lines are
    /// still that file's lines, or the chapter is still in the map. A comment
    /// that is not placed was written about an earlier revision. For a
    /// reply, this is whether the comment it answers is placed.
    pub placed: bool,
}

/// Params of `comments.create`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommentCreateParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<SubjectSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    pub body: String,
    /// What the comment is about.
    pub anchor: CommentAnchor,
}

/// Params of `comments.update` and `comments.reply`: a comment, and text.
/// For an update the text replaces the comment's body; for a reply it is the
/// body of a new comment that answers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommentTextParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<SubjectSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    pub id: String,
    pub body: String,
}

/// Params of `comments.resolve`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommentResolveParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<SubjectSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    pub id: String,
    /// False opens the comment again. Left out, it resolves it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved: Option<bool>,
}
