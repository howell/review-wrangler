//! Checking a map handed to RW: read it, then hold it to every rule.

use rw_core::{Error, Result};
use rw_protocol::map::{Anchor, MapAuthor, Side, UnknownFields};
use rw_protocol::{MapReport, MapRevision, MapWarning, Subject, SubjectKind};

use crate::canonical::revision_of;
use crate::parse::{Parsed, parse_document, read_map};
use crate::rules::{self, Change, Replaced};
use crate::starting::starting_authors;
use crate::store::{Store, replaces_problem};
use crate::trees::{Fault, Trees, locate, quote_of};

/// Refuses a subject that cannot have a map.
///
/// A map, an acceptance and a comment each need a head that stays put, so
/// they work on commits and on snapshots. The plain working-tree subject
/// changes under them and keeps its diff with no map.
pub fn require_fixed_head(subject: &Subject) -> Result<()> {
    match subject.kind {
        SubjectKind::Worktree => Err(Error::WorkTreeHasNoMap),
        SubjectKind::Branch | SubjectKind::Range | SubjectKind::Pr | SubjectKind::Snapshot => {
            Ok(())
        }
    }
}

/// The map revisions RW holds, as far as checking a map needs them.
pub trait Held {
    /// The authors of a revision, or `None` when RW does not hold it.
    fn authors_of(&self, revision: &MapRevision) -> Result<Option<Vec<MapAuthor>>>;

    /// The canonical map of the change being checked, when a person or an
    /// agent has written one.
    fn written_tip(&self) -> Result<Option<Tip>>;
}

/// The canonical revision of a change that someone has written a map for.
#[derive(Debug, Clone, PartialEq)]
pub struct Tip {
    pub revision: MapRevision,
    pub authors: Vec<MapAuthor>,
}

/// No revisions at all: a map checked on its own, against a repository alone.
#[derive(Debug, Clone, Copy, Default)]
pub struct NothingHeld;

impl Held for NothingHeld {
    fn authors_of(&self, _: &MapRevision) -> Result<Option<Vec<MapAuthor>>> {
        Ok(None)
    }

    fn written_tip(&self) -> Result<Option<Tip>> {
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
        stored: false,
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
    let mut found = rules::check(&map, change, &replaced, trees)?;

    // Rule 8 depends on what RW holds, so it is checked here and not with
    // the rules a map can be held to on its own.
    let tip = held.written_tip()?;
    found.problems.extend(replaces_problem(
        &revision,
        map.provenance.replaces.as_ref(),
        tip.as_ref(),
    ));
    if let Replaced::NotHeld(earlier) = &replaced
        && tip.is_none()
    {
        found.warnings.push(MapWarning {
            code: "replaces-not-held".to_owned(),
            at: "/provenance/replaces".to_owned(),
            message: format!(
                "RW does not hold revision {earlier}, so it cannot show what changed since that map"
            ),
        });
    }
    Ok(Checked {
        report: report(Some(revision), found.problems, found.warnings, found.coverage),
        parsed: Some(Parsed { document, map }),
    })
}

/// A draft that was handed to RW to keep.
#[derive(Debug, Clone)]
pub struct Drafted {
    /// What checking it found. `stored` says whether RW now holds it.
    pub report: MapReport,
    /// True when RW held this very map already, so nothing new was written.
    pub already_held: bool,
}

/// Checks a draft and, if it is valid, keeps it as a new revision of the
/// change's map, which makes it canonical (`rw map draft`).
pub fn draft(
    text: &[u8],
    change: &Change<'_>,
    store: &Store,
    trees: &mut dyn Trees,
) -> Result<Drafted> {
    // From the check to the write, so that the revision a draft was checked
    // against is still the map of the change when the draft is stored.
    let _hold = store.hold(change)?;
    let held = store.held_for(change)?;
    let mut report = check_map(text, change, &held, trees)?.report;
    let mut already_held = false;
    if let (true, Some(revision)) = (report.valid, &report.revision) {
        let subject = change.subject;
        already_held = !store.put(&subject.base.tree, &subject.head.tree, revision, text)?;
        report.stored = true;
    }
    Ok(Drafted { report, already_held })
}

impl Drafted {
    /// What RW's log records about this draft: what happened, never the
    /// map's own words (the Bible, Dogfooding → Measuring it).
    pub fn log_entry(&self, text: &[u8]) -> serde_json::Value {
        let report = &self.report;
        // The authors as the draft states them, whether or not it is a map.
        let authors = serde_json::from_slice::<serde_json::Value>(text)
            .ok()
            .and_then(|document| document.pointer("/provenance/authors").cloned());
        let problems: Vec<serde_json::Value> = report
            .problems
            .iter()
            .map(|problem| serde_json::json!({ "rule": problem.rule, "code": problem.code }))
            .collect();
        serde_json::json!({
            "subject": &report.subject,
            "valid": report.valid,
            "stored": report.stored,
            "alreadyHeld": self.already_held,
            "revision": &report.revision,
            "authors": authors,
            "problems": problems,
            "coverage": &report.coverage,
        })
    }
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
