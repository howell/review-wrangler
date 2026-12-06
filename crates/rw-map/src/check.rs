//! Checking a map handed to RW: read it, then hold it to every rule.

use rw_core::{Error, Result};
use rw_protocol::map::{Anchor, MapAuthor, Side, UnknownFields};
use rw_protocol::{MapReport, MapRevision, Subject, SubjectKind};

use crate::canonical::revision_of;
use crate::parse::{Parsed, parse_document, read_map};
use crate::rules::{self, Change, Replaced};
use crate::starting::starting_authors;
use crate::trees::{Fault, Trees, locate, quote_of};

/// Refuses a subject that cannot have a map.
///
/// A map, an acceptance and a comment each need a head that stays put, so
/// they work on commits. The plain working-tree subject changes under them
/// and keeps its diff with no map.
pub fn require_fixed_head(subject: &Subject) -> Result<()> {
    match subject.kind {
        SubjectKind::Worktree => Err(Error::WorkTreeHasNoMap),
        SubjectKind::Branch | SubjectKind::Range | SubjectKind::Pr => Ok(()),
    }
}

/// The map revisions RW holds, as far as checking a map needs them.
pub trait Held {
    /// The authors of a revision, or `None` when RW does not hold it.
    fn authors_of(&self, revision: &MapRevision) -> Result<Option<Vec<MapAuthor>>>;
}

/// No revisions at all.
#[derive(Debug, Clone, Copy, Default)]
pub struct NothingHeld;

impl Held for NothingHeld {
    fn authors_of(&self, _: &MapRevision) -> Result<Option<Vec<MapAuthor>>> {
        Ok(None)
    }
}

/// A map that was checked.
#[derive(Debug, Clone)]
pub struct Checked {
    pub report: MapReport,
    /// The map, when it matched the format.
    pub parsed: Option<Parsed>,
}

/// Checks a map, given as the bytes of a file, against a subject.
///
/// An error means RW could not do the checking, for example because git
/// failed. A map that breaks a rule is not an error: the report says so.
pub fn check_map(
    text: &[u8],
    change: &Change<'_>,
    held: &dyn Held,
    trees: &mut dyn Trees,
) -> Result<Checked> {
    let report = |revision, problems, warnings, coverage| MapReport {
        valid: Vec::is_empty(&problems),
        subject: change.subject.clone(),
        revision,
        problems,
        warnings,
        coverage,
    };

    let document = match parse_document(text) {
        Ok(document) => document,
        Err(problem) => {
            return Ok(Checked {
                report: report(None, vec![*problem], Vec::new(), None),
                parsed: None,
            });
        }
    };
    let revision = revision_of(&document);
    let map = match read_map(&document) {
        Ok(map) => map,
        Err(problem) => {
            return Ok(Checked {
                report: report(Some(revision), vec![*problem], Vec::new(), None),
                parsed: None,
            });
        }
    };

    let replaced = match &map.provenance.replaces {
        // A first draft replaces the starting map, which it need not name.
        None => Replaced::Authors(starting_authors()),
        Some(earlier) => match held.authors_of(earlier)? {
            Some(authors) => Replaced::Authors(authors),
            None => Replaced::NotHeld(earlier.clone()),
        },
    };
    let found = rules::check(&map, change, &replaced, trees)?;
    Ok(Checked {
        report: report(Some(revision), found.problems, found.warnings, found.coverage),
        parsed: Some(Parsed { document, map }),
    })
}

/// A citation of lines `first` to `last` of the file at `path`, as that side
/// of the subject has it: the blob ID and the exact quote (`rw map cite`).
pub fn cite(
    trees: &mut dyn Trees,
    side: Side,
    path: &str,
    first: u32,
    last: u32,
) -> Result<std::result::Result<Anchor, Fault>> {
    let located = match locate(trees, side, path)? {
        Ok(located) => located,
        Err(fault) => return Ok(Err(fault)),
    };
    Ok(match quote_of(&located.text, first, last) {
        Some(quote) => Ok(Anchor {
            file: path.to_owned(),
            side,
            blob_sha: located.blob,
            range: (first, last),
            quote,
            unknown: UnknownFields::new(),
        }),
        None => Err(Fault::OutsideFile { lines: located.text.line_count() }),
    })
}
