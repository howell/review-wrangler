//! The data of RW's five built-in snippet kinds (D-32).
//!
//! A snippet is an open envelope: any `namespace/name` kind may appear in a
//! map, and a viewer without a view for it shows its fallback. These five
//! are the kinds RW itself knows. Each has a version, the shape its `data`
//! takes, and the trust labels it may carry. Their schemas are published in
//! `spec/snippets/`.
//!
//! See `docs/bible.md`: D-32, and Specifications → Map format v0 and
//! Snippets and plugins.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::diff::HunkId;

/// `rw/diff`, version 1: one hunk of the change, shown in place. The lines
/// are RW's own, taken from the hunk; the snippet only says which hunk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiffData {
    /// A hunk of the subject.
    pub hunk: HunkId,
}

/// `rw/context`, version 1: code worth seeing beside the change, which the
/// change may not touch. The code is the snippet's own anchors: each names
/// lines of a file and quotes them, and RW checks the quote as it checks a
/// citation.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContextData {
    /// Why this code is worth seeing, in a sentence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// `rw/test`, version 1: a test that bears on the chapter. Its source is the
/// snippet's anchors. Until RW runs tests (M5) it says only that the test
/// exists, never that it passes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestData {
    /// The test's name, as its runner knows it.
    pub name: String,
    /// The command that runs it, as text. RW does not run it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

/// `rw/example`, version 1: an example of use or behaviour, written by the
/// map's author and not run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExampleData {
    /// The example itself, as text.
    pub text: String,
    /// What it shows, in a few words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The language of `text`, such as `rust` or `text`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// `rw/finding`, version 1: something another tool said about the code, such
/// as a linter or an AI reviewer. RW reports it and does not vouch for it (D-01).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FindingData {
    /// The tool that said it.
    pub tool: String,
    /// What it said.
    pub message: String,
    /// The tool's own name for the rule, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity: Option<FindingSeverity>,
}

/// How serious a tool says its finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum FindingSeverity {
    Note,
    Warning,
    Error,
}

/// One snippet of a map with where it is: what `snippets.list` returns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListedSnippet {
    /// The `id` of the node whose body holds it.
    pub node: String,
    pub snippet: crate::map::Snippet,
    /// Whether the kind is one RW knows. If not, it is shown as its fallback.
    pub known: bool,
}

/// The snippets of the map RW shows for a subject, in map order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Snippets {
    pub subject: crate::subject::Subject,
    pub snippets: Vec<ListedSnippet>,
}
