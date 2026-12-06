//! Which map RW shows for a subject, and what it holds of that map's history.
//!
//! The command line and the local server both answer these from here, so
//! that `rw map show` and the page can never disagree about which map is the
//! map of a change (D-17, D-18).

use rw_core::diff::diff_trees;
use rw_core::{Error, Git, Result};
use rw_protocol::{MapRevisionSummary, MapSource, MapView, Subject};

use crate::check::{check_map, require_fixed_head};
use crate::rules::Change;
use crate::store::{Store, Stored, history, written_tip};
use crate::trees::GitTrees;

/// The canonical map of a change: the revision a person or an agent wrote
/// that nothing replaces or, when nobody has written one, RW's starting map,
/// which is stored the first time it is shown.
pub fn canonical(store: &Store, change: &Change<'_>) -> Result<Stored> {
    let subject = change.subject;
    let revisions = store.of_change(&subject.base.tree, &subject.head.tree)?;
    match written_tip(&revisions) {
        Some(written) => Ok(written.clone()),
        None => store.starting(change),
    }
}

/// The revisions RW holds for a change: the canonical map's history first,
/// newest to oldest, then any other, such as the starting map.
pub fn revisions(store: &Store, change: &Change<'_>) -> Result<Vec<MapRevisionSummary>> {
    let subject = change.subject;
    let held = store.of_change(&subject.base.tree, &subject.head.tree)?;
    let tip = written_tip(&held);
    let mut ordered: Vec<&Stored> = tip.map(|tip| history(tip, &held)).unwrap_or_default();
    for revision in &held {
        if !ordered.iter().any(|listed| listed.revision == revision.revision) {
            ordered.push(revision);
        }
    }
    // With no written map, the starting map RW would show is the canonical one.
    let shown = match tip {
        Some(tip) => Some(&tip.revision),
        None => ordered.iter().find(|held| !held.is_written()).map(|held| &held.revision),
    };
    Ok(ordered
        .iter()
        .map(|held| {
            let chapters = held.map.root.children.iter().map(|chapter| 1 + chapter.children.len());
            MapRevisionSummary {
                revision: held.revision.clone(),
                replaces: held.map.provenance.replaces.clone(),
                created_at: held.map.provenance.created_at.clone(),
                authors: held.map.provenance.authors.clone(),
                canonical: shown == Some(&held.revision),
                chapters: chapters.sum::<usize>() as u32,
                unmapped: held.map.unmapped.len() as u32,
            }
        })
        .collect())
}

/// The map to show for a subject that is already resolved (`map.get`).
///
/// A subject that cannot have a map, such as the working tree, is not an
/// error here: the answer says there is none and why, and the page shows the
/// plain diff.
pub fn view(git: &Git, subject: Subject) -> Result<MapView> {
    if let Err(reason) = require_fixed_head(&subject) {
        return match reason {
            Error::WorkTreeHasNoMap => Ok(MapView {
                subject,
                source: MapSource::None,
                map: None,
                revision: None,
                reason: Some(reason.to_string()),
                report: None,
            }),
            other => Err(other),
        };
    }
    let files = diff_trees(git, &subject.base.tree, &subject.head.tree)?;
    let change = Change { subject: &subject, files: &files };
    let store = Store::open(git);
    let shown = canonical(&store, &change)?;
    let (source, report) = if shown.is_written() {
        // It was valid when it was stored. Say whether it still is, so that a
        // map this RW would no longer accept is not shown as if it would.
        let held = store.held_for(&change)?;
        let mut trees = GitTrees::new(git, &subject.base.tree, &subject.head.tree);
        let report = check_map(&shown.text, &change, &held, &mut trees)?.report;
        (MapSource::Written, Some(report))
    } else {
        (MapSource::Starting, None)
    };
    Ok(MapView {
        subject: subject.clone(),
        source,
        map: Some(shown.map),
        revision: Some(shown.revision),
        reason: None,
        report,
    })
}
