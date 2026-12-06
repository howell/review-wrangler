//! Matching what a brain holds to the lines of a revision.
//!
//! Brain v0 matches exactly, which is tier 1: the same file, kind, text and
//! context. Each accepted line vouches for at most one line of the revision.
//!
//! Several lines of a revision can be identical, with identical lines around
//! them: the same edit made twice in one file. An acceptance of one of them
//! is then given first to the line in the hunk it was accepted in, if that
//! hunk is still there, so that forgetting one such hunk does not show as
//! another being forgotten. What is left is handed out in the diff's order.

use std::collections::HashMap;

use rw_protocol::HunkId;
use rw_protocol::brain::{AcceptedHunk, AcceptedLine, ReviewerBrain};

use crate::units::{Held, HunkUnit, LineUnit, Unit};

fn held(text: &str, hash: &Option<String>) -> Held {
    Held { text: text.to_owned(), hash: hash.clone() }
}

fn line_of(record: &AcceptedLine) -> LineUnit {
    LineUnit {
        file: held(&record.file, &record.file_hash),
        kind: record.kind,
        text: held(&record.text, &record.text_hash),
        context: record.context.clone(),
    }
}

fn hunk_of(record: &AcceptedHunk) -> HunkUnit {
    HunkUnit {
        old_file: held(&record.old_file, &record.old_file_hash),
        new_file: held(&record.new_file, &record.new_file_hash),
        old_blob: record.old_blob.clone(),
        new_blob: record.new_blob.clone(),
        old_mode: record.old_mode.clone(),
        new_mode: record.new_mode.clone(),
        mode_change: record.mode_change,
    }
}

/// For each unit of each hunk, the index of the brain's record that vouches
/// for it, if one does. Lines index `brain.accepted`, and hunks with no lines
/// index `brain.accepted_hunks`. No record is given to two units.
pub fn carried(
    brain: &ReviewerBrain,
    units: &[(HunkId, Vec<Unit>)],
) -> HashMap<HunkId, Vec<Option<usize>>> {
    // The records that are each kind of unit and not yet used, oldest first.
    let mut lines: HashMap<LineUnit, Vec<usize>> = HashMap::new();
    for (index, record) in brain.accepted.iter().enumerate() {
        lines.entry(line_of(record)).or_default().push(index);
    }
    let mut hunks: HashMap<HunkUnit, Vec<usize>> = HashMap::new();
    for (index, record) in brain.accepted_hunks.iter().enumerate() {
        hunks.entry(hunk_of(record)).or_default().push(index);
    }

    let mut found: HashMap<HunkId, Vec<Option<usize>>> =
        units.iter().map(|(id, of_hunk)| (id.clone(), vec![None; of_hunk.len()])).collect();

    // First, each line to an acceptance made in its own hunk.
    for (id, of_hunk) in units {
        let slots = found.get_mut(id).expect("every hunk has its slots");
        for (unit, slot) in of_hunk.iter().zip(slots) {
            let Unit::Line(line) = unit else { continue };
            let Some(unused) = lines.get_mut(line) else { continue };
            if let Some(at) =
                unused.iter().position(|record| brain.accepted[*record].hunk.as_ref() == Some(id))
            {
                *slot = Some(unused.remove(at));
            }
        }
    }
    // Then whatever is left, in the diff's order, oldest acceptance first.
    for (id, of_hunk) in units {
        let slots = found.get_mut(id).expect("every hunk has its slots");
        for (unit, slot) in of_hunk.iter().zip(slots) {
            if slot.is_some() {
                continue;
            }
            let unused = match unit {
                Unit::Line(line) => lines.get_mut(line),
                Unit::Hunk(whole) => hunks.get_mut(whole),
            };
            *slot = unused.filter(|unused| !unused.is_empty()).map(|unused| unused.remove(0));
        }
    }
    found
}
