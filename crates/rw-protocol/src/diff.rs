//! A subject's diff: files, hunks, hunk IDs and lines.
//!
//! See `docs/bible.md`: D-12 and Specifications → Hunk identity.

use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize};

use crate::subject::Subject;

/// The hunk format RW computes: the `h1` in `h1_…` IDs.
pub const HUNK_FORMAT: &str = "h1";

/// The number of hex digits after the `h1_` prefix: 16 bytes of SHA-256.
const HUNK_ID_HEX_LEN: usize = 32;

/// A content hash that names a hunk: `h1_` followed by 32 lowercase hex digits.
///
/// The same change gives the same ID on any machine. An ID is exact for one
/// pair of revisions.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct HunkId(String);

/// A string that is not a well-formed hunk ID.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a hunk ID: expected `h1_` followed by 32 lowercase hex digits")]
pub struct InvalidHunkId(pub String);

impl HunkId {
    /// Checks and wraps a hunk ID.
    pub fn new(id: impl Into<String>) -> Result<Self, InvalidHunkId> {
        let id = id.into();
        let well_formed = id.strip_prefix("h1_").is_some_and(|hex| {
            hex.len() == HUNK_ID_HEX_LEN
                && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        });
        if well_formed { Ok(Self(id)) } else { Err(InvalidHunkId(id)) }
    }

    /// Builds an ID from the first 16 bytes of the hunk's SHA-256 digest.
    pub fn from_digest_prefix(prefix: [u8; 16]) -> Self {
        use fmt::Write;
        let mut id = String::with_capacity(3 + HUNK_ID_HEX_LEN);
        id.push_str("h1_");
        for byte in prefix {
            write!(id, "{byte:02x}").expect("writing to a String cannot fail");
        }
        Self(id)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for HunkId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for HunkId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let id = String::deserialize(deserializer)?;
        Self::new(id).map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for HunkId {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "HunkId".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "A content hash that names a hunk: `h1_` followed by 32 lowercase hex digits. The same change gives the same ID on any machine.",
            "type": "string",
            "pattern": "^h1_[0-9a-f]{32}$"
        })
    }
}

/// The version of the rule that turns a hunk into an ID. Every map records it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum HunkFormat {
    #[default]
    #[serde(rename = "h1")]
    H1,
}

/// A subject with its full diff: what `rw diff --json` prints and `subject.hunks` returns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SubjectDiff {
    pub subject: Subject,
    pub hunk_format: HunkFormat,
    /// The changed files, ordered by path.
    pub files: Vec<FileDiff>,
}

/// One changed file and its hunks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    pub status: FileStatus,
    /// The path at base. Absent for an added file. A path that is not valid
    /// UTF-8 has its invalid bytes replaced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_path: Option<String>,
    /// The path at head. Absent for a deleted file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_path: Option<String>,
    /// True when a path here is not valid UTF-8, so `oldPath` or `newPath` has
    /// replacement characters and does not name the file exactly. Two such
    /// files can show the same path; their hunk IDs still differ.
    #[serde(default, skip_serializing_if = "is_false")]
    pub path_lossy: bool,
    /// The git file mode at base, in octal, such as `100644`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_mode: Option<String>,
    /// The git file mode at head, in octal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_mode: Option<String>,
    /// The blob ID at base. For a submodule this is the commit it points at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_blob: Option<String>,
    /// The blob ID at head.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_blob: Option<String>,
    /// For a rename or copy, how alike the two files are, as a percentage from 50 to 100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub similarity: Option<u8>,
    /// Whether either side is binary. A binary file has one hunk with no lines.
    pub binary: bool,
    /// True when either side is too large to diff line by line: over 50 MiB,
    /// or text of more than 500,000 lines. Such a file has one hunk with no
    /// lines, as a binary file does.
    #[serde(default, skip_serializing_if = "is_false")]
    pub too_large: bool,
    /// The file's hunks, in order. Never empty: a change with no changed lines,
    /// such as a pure rename, has one hunk with no lines. A change of mode is
    /// a hunk of its own, with no lines, after the others.
    pub hunks: Vec<Hunk>,
}

/// How a file changed between base and head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum FileStatus {
    Added,
    Deleted,
    /// Content or mode changed in place. A path whose type changes (between a
    /// regular file, a symbolic link and a submodule) is not modified: it is
    /// deleted as one and added as the other.
    Modified,
    /// The file at `oldPath` is gone and `newPath` is at least 50% similar to it.
    Renamed,
    /// `newPath` is new and at least 50% similar to `oldPath`, which still exists or was renamed elsewhere.
    Copied,
}

/// One block of changed lines in one file, with the context around it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub id: HunkId,
    /// The 1-based number of the hunk's first line at base, counting context.
    /// When `oldLines` is 0 this is the line the hunk follows, as in a unified diff.
    pub old_start: u32,
    /// How many base lines the hunk spans, counting context.
    pub old_lines: u32,
    /// The 1-based number of the hunk's first line at head, counting context.
    pub new_start: u32,
    /// How many head lines the hunk spans, counting context.
    pub new_lines: u32,
    /// How many lines the hunk removes.
    pub removed: u32,
    /// How many lines the hunk adds.
    pub added: u32,
    /// The hunk's lines in display order: context, removed and added.
    pub lines: Vec<DiffLine>,
    /// Present when this hunk is the file's change of mode. It then has no lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode_change: Option<ModeChange>,
}

/// A file's mode at base and at head, in octal, such as `100644` and `100755`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModeChange {
    pub old: String,
    pub new: String,
}

/// One line of a hunk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub kind: LineKind,
    /// The 1-based line number at base. Absent for an added line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_line: Option<u32>,
    /// The 1-based line number at head. Absent for a removed line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_line: Option<u32>,
    /// The line, including its terminator. A file's last line has none when the
    /// file does not end in a newline.
    pub text: String,
    /// True when the line is not valid UTF-8 and `text` has replacement characters.
    #[serde(default, skip_serializing_if = "is_false")]
    pub lossy: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Whether a line is unchanged, removed or added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum LineKind {
    Context,
    Removed,
    Added,
}

/// A subject with its hunks listed without their lines: what `rw hunks --json` prints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SubjectHunks {
    pub subject: Subject,
    pub hunk_format: HunkFormat,
    /// Every hunk of the subject, ordered by file path and then by position.
    pub hunks: Vec<HunkSummary>,
}

/// A hunk without its lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HunkSummary {
    pub id: HunkId,
    pub status: FileStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_path: Option<String>,
    /// True when a path here is not valid UTF-8 and so is not exact.
    #[serde(default, skip_serializing_if = "is_false")]
    pub path_lossy: bool,
    pub binary: bool,
    /// True when the file is too large to diff line by line.
    #[serde(default, skip_serializing_if = "is_false")]
    pub too_large: bool,
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub removed: u32,
    pub added: u32,
    /// Present when this hunk is the file's change of mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode_change: Option<ModeChange>,
}

impl SubjectDiff {
    /// The same hunks without their lines.
    pub fn summarize(&self) -> SubjectHunks {
        let hunks = self
            .files
            .iter()
            .flat_map(|file| {
                file.hunks.iter().map(|hunk| HunkSummary {
                    id: hunk.id.clone(),
                    status: file.status,
                    old_path: file.old_path.clone(),
                    new_path: file.new_path.clone(),
                    path_lossy: file.path_lossy,
                    binary: file.binary,
                    too_large: file.too_large,
                    old_start: hunk.old_start,
                    old_lines: hunk.old_lines,
                    new_start: hunk.new_start,
                    new_lines: hunk.new_lines,
                    removed: hunk.removed,
                    added: hunk.added,
                    mode_change: hunk.mode_change.clone(),
                })
            })
            .collect();
        SubjectHunks { subject: self.subject.clone(), hunk_format: self.hunk_format, hunks }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hunk_id_accepts_only_the_h1_shape() {
        let good = "h1_0123456789abcdef0123456789abcdef";
        assert_eq!(HunkId::new(good).expect("well-formed").as_str(), good);
        for bad in [
            "",
            "h1_",
            "h1_0123456789abcdef0123456789abcde",   // 31 digits
            "h1_0123456789abcdef0123456789abcdef0", // 33 digits
            "h1_0123456789ABCDEF0123456789ABCDEF",  // upper case
            "h2_0123456789abcdef0123456789abcdef",  // other format
            "0123456789abcdef0123456789abcdef",
        ] {
            assert!(HunkId::new(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn hunk_id_is_checked_when_deserialized() {
        let ok: Result<HunkId, _> = serde_json::from_str("\"h1_000102030405060708090a0b0c0d0e0f\"");
        assert!(ok.is_ok());
        let bad: Result<HunkId, _> = serde_json::from_str("\"h1_nope\"");
        assert!(bad.is_err());
    }

    #[test]
    fn hunk_id_from_digest_prefix_is_lowercase_hex() {
        let id = HunkId::from_digest_prefix([
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d,
            0xfe, 0xff,
        ]);
        assert_eq!(id.as_str(), "h1_000102030405060708090a0b0c0dfeff");
        assert!(HunkId::new(id.as_str()).is_ok());
    }
}
