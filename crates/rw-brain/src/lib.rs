//! Reviewer brains: what a reviewer has accepted, kept as content.
//!
//! This is brain v0 (M1): exact matches only. A line is carried to a new
//! revision when its file, kind, text and context are all unchanged, which is
//! tier 1 of the Bible's five. The other tiers, diffs of diffs and the
//! since-your-last-review view arrive in M2.
//!
//! See `docs/bible.md`: D-20, D-21, and Specifications → Brain matching.

pub mod matching;
pub mod store;
pub mod units;

use rw_core::diff::FileChange;
use rw_core::{Error, Git, Result};
use rw_protocol::brain::{AcceptedHunk, AcceptedLine, BrainStatus, HunkProgress, ReviewerBrain};
use rw_protocol::map::UnknownFields;
use rw_protocol::{HunkId, Subject};

pub use matching::carried;
pub use store::{BrainStore, reviewer_name, subject_key, subject_of};
pub use units::{Unit, units_of};

/// How closely something was read (D-20).
pub const SKIM: u8 = 1;
pub const READ: u8 = 2;
pub const CAREFUL: u8 = 3;

/// One subject as a brain sees it: the revision under review and its hunks.
#[derive(Debug, Clone, Copy)]
pub struct Reviewed<'a> {
    pub subject: &'a Subject,
    pub files: &'a [FileChange],
}

/// How much of the subject the brain's reviewer has accepted.
pub fn status(brain: &ReviewerBrain, reviewed: &Reviewed<'_>) -> BrainStatus {
    let units = units_of(reviewed.files);
    let matched = carried(brain, &units);
    let mut hunks = Vec::new();
    let (mut accepted, mut total) = (0, 0);
    let mut used_lines = vec![false; brain.accepted.len()];
    let mut used_hunks = vec![false; brain.accepted_hunks.len()];
    for (id, of_hunk) in &units {
        let mut progress = HunkProgress { id: id.clone(), total: 0, accepted: 0, scrutiny: None };
        for (unit, found) in of_hunk.iter().zip(&matched[id]) {
            progress.total += 1;
            let Some(record) = found else { continue };
            progress.accepted += 1;
            let scrutiny = match unit {
                Unit::Line(_) => {
                    used_lines[*record] = true;
                    brain.accepted[*record].scrutiny
                }
                Unit::Hunk(_) => {
                    used_hunks[*record] = true;
                    brain.accepted_hunks[*record].scrutiny
                }
            };
            progress.scrutiny =
                Some(progress.scrutiny.map_or(scrutiny, |least| least.min(scrutiny)));
        }
        accepted += progress.accepted;
        total += progress.total;
        hunks.push(progress);
    }
    let unmatched = used_lines.iter().chain(&used_hunks).filter(|used| !**used).count() as u32;
    BrainStatus {
        subject: reviewed.subject.clone(),
        reviewer: brain.reviewer.clone(),
        hunks,
        accepted,
        total,
        unmatched,
    }
}

fn check_hunks(reviewed: &Reviewed<'_>, hunks: &[HunkId]) -> Result<()> {
    for id in hunks {
        let known = reviewed.files.iter().any(|file| file.hunks.iter().any(|hunk| hunk.id == *id));
        if !known {
            return Err(Error::InvalidSubject(format!(
                "`{id}` is not a hunk of this subject. `rw hunks` lists them"
            )));
        }
    }
    Ok(())
}

/// Accepts every line of the given hunks, and each of them that has no lines
/// as a hunk. What is already accepted stays as it is, except that reading
/// it again more closely raises its scrutiny.
pub fn accept(
    brain: &mut ReviewerBrain,
    reviewed: &Reviewed<'_>,
    hunks: &[HunkId],
    scrutiny: u8,
    now: &str,
) -> Result<()> {
    if !(SKIM..=CAREFUL).contains(&scrutiny) {
        return Err(Error::InvalidSubject(format!(
            "scrutiny is 1 (skim), 2 (read) or 3 (careful), not {scrutiny}"
        )));
    }
    check_hunks(reviewed, hunks)?;
    let units = units_of(reviewed.files);
    let matched = carried(brain, &units);
    let (base, head) = (&reviewed.subject.base.id, &reviewed.subject.head.id);
    for (id, of_hunk) in units.iter().filter(|(id, _)| hunks.contains(id)) {
        for (unit, found) in of_hunk.iter().zip(&matched[id]) {
            match (unit, found) {
                (Unit::Line(_), Some(record)) => {
                    let held = &mut brain.accepted[*record];
                    held.scrutiny = held.scrutiny.max(scrutiny);
                }
                (Unit::Hunk(_), Some(record)) => {
                    let held = &mut brain.accepted_hunks[*record];
                    held.scrutiny = held.scrutiny.max(scrutiny);
                }
                (Unit::Line(line), None) => brain.accepted.push(AcceptedLine {
                    file: line.file.text.clone(),
                    file_hash: line.file.hash.clone(),
                    symbol: None,
                    kind: line.kind,
                    text: line.text.text.clone(),
                    text_hash: line.text.hash.clone(),
                    context: line.context.clone(),
                    base: base.clone(),
                    head: head.clone(),
                    scrutiny,
                    accepted_at: now.to_owned(),
                    covered_by: None,
                    hunk: Some(id.clone()),
                    unknown: UnknownFields::new(),
                }),
                (Unit::Hunk(whole), None) => brain.accepted_hunks.push(AcceptedHunk {
                    old_file: whole.old_file.text.clone(),
                    new_file: whole.new_file.text.clone(),
                    old_file_hash: whole.old_file.hash.clone(),
                    new_file_hash: whole.new_file.hash.clone(),
                    old_blob: whole.old_blob.clone(),
                    new_blob: whole.new_blob.clone(),
                    old_mode: whole.old_mode.clone(),
                    new_mode: whole.new_mode.clone(),
                    mode_change: whole.mode_change,
                    base: base.clone(),
                    head: head.clone(),
                    scrutiny,
                    accepted_at: now.to_owned(),
                    unknown: UnknownFields::new(),
                }),
            }
        }
    }
    Ok(())
}

/// Forgets the acceptance of every line of the given hunks. Only this
/// removes an acceptance (D-36).
pub fn forget(brain: &mut ReviewerBrain, reviewed: &Reviewed<'_>, hunks: &[HunkId]) -> Result<()> {
    check_hunks(reviewed, hunks)?;
    let units = units_of(reviewed.files);
    let matched = carried(brain, &units);
    let mut lines = vec![false; brain.accepted.len()];
    let mut whole = vec![false; brain.accepted_hunks.len()];
    for (id, of_hunk) in units.iter().filter(|(id, _)| hunks.contains(id)) {
        for (unit, found) in of_hunk.iter().zip(&matched[id]) {
            match (unit, found) {
                (Unit::Line(_), Some(record)) => lines[*record] = true,
                (Unit::Hunk(_), Some(record)) => whole[*record] = true,
                _ => {}
            }
        }
    }
    let mut index = 0;
    brain.accepted.retain(|_| {
        index += 1;
        !lines[index - 1]
    });
    let mut index = 0;
    brain.accepted_hunks.retain(|_| {
        index += 1;
        !whole[index - 1]
    });
    Ok(())
}

/// Loads the reviewer's brain for a subject, changes it, and stores it.
/// Returns how much of the subject is accepted afterwards.
pub fn update(
    git: &Git,
    reviewer: &str,
    reviewed: &Reviewed<'_>,
    change: impl FnOnce(&mut ReviewerBrain) -> Result<()>,
) -> Result<BrainStatus> {
    let store = BrainStore::open(git);
    let subject = subject_of(git, reviewed.subject)?;
    // Held from the read to the write. Two changes at the same moment, such
    // as two requests from one page, would otherwise each store its own copy,
    // and the later would drop what the earlier accepted.
    let _held = store.hold(reviewer, &subject)?;
    let mut brain = store.load(reviewer, &subject)?;
    change(&mut brain)?;
    store.save(&brain)?;
    Ok(status(&brain, reviewed))
}

/// How much of a subject the reviewer has accepted, from their stored brain.
pub fn stored_status(git: &Git, reviewer: &str, reviewed: &Reviewed<'_>) -> Result<BrainStatus> {
    let subject = subject_of(git, reviewed.subject)?;
    let brain = BrainStore::open(git).load(reviewer, &subject)?;
    Ok(status(&brain, reviewed))
}
