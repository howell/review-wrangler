//! Invariants of brains, checked on generated changes (Testing RW itself →
//! Invariants → "Brains and maps").
//!
//! Brain v0 matches exactly: a line is carried only when its file, kind, text
//! and context are unchanged. The generators are the diff engine's.

#[path = "../../rw-core/tests/support/generate.rs"]
mod generate;

use std::collections::HashMap;

use generate::{Tree, changes_between, trees};
use proptest::prelude::*;
use rw_brain::{CAREFUL, READ, Reviewed, SKIM, Unit, accept, carried, forget, status, units_of};
use rw_core::diff::FileChange;
use rw_protocol::brain::{BrainSubject, ReviewerBrain};
use rw_protocol::map::UnknownFields;
use rw_protocol::{HunkId, Revision, RevisionKind, Subject, SubjectKind};

const NOW: &str = "2026-12-05T00:00:00Z";

fn subject(head: &str) -> Subject {
    let revision = |id: &str| Revision {
        id: id.to_owned(),
        kind: RevisionKind::Commit,
        tree: format!("{id}-tree"),
        name: None,
    };
    Subject {
        kind: SubjectKind::Branch,
        base: revision("base"),
        head: revision(head),
        pr: None,
        snapshot: None,
        notes: Vec::new(),
    }
}

fn empty_brain() -> ReviewerBrain {
    ReviewerBrain {
        reviewer: "Ada".to_owned(),
        subject: BrainSubject {
            repo: "repo".to_owned(),
            pr: None,
            branch: Some("feature".to_owned()),
        },
        accepted: Vec::new(),
        accepted_hunks: Vec::new(),
        map: None,
        unknown: UnknownFields::new(),
    }
}

fn hunk_ids(files: &[FileChange]) -> Vec<HunkId> {
    files.iter().flat_map(|file| file.hunks.iter().map(|hunk| hunk.id.clone())).collect()
}

fn records(brain: &ReviewerBrain) -> usize {
    brain.accepted.len() + brain.accepted_hunks.len()
}

/// How many of each unit a change has.
fn census(files: &[FileChange]) -> HashMap<Unit, usize> {
    let mut found = HashMap::new();
    for (_, units) in units_of(files) {
        for unit in units {
            *found.entry(unit).or_default() += 1;
        }
    }
    found
}

fn change() -> impl Strategy<Value = Vec<FileChange>> {
    trees().prop_map(|(base, head): (Tree, Tree)| changes_between(&base, &head))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    /// Accepting every hunk and matching the same revision again carries
    /// every line, and accepting again adds nothing.
    #[test]
    fn accepting_everything_carries_everything(files in change()) {
        let subject = subject("head");
        let reviewed = Reviewed { subject: &subject, files: &files };
        let mut brain = empty_brain();
        accept(&mut brain, &reviewed, &hunk_ids(&files), READ, NOW).expect("the hunks are the subject's");

        let now = status(&brain, &reviewed);
        prop_assert_eq!(now.accepted, now.total);
        prop_assert_eq!(now.unmatched, 0);
        prop_assert!(now.hunks.iter().all(|hunk| hunk.accepted == hunk.total && hunk.total > 0));
        prop_assert_eq!(now.hunks.len(), hunk_ids(&files).len());
        prop_assert_eq!(records(&brain) as u32, now.total);

        let before = brain.clone();
        accept(&mut brain, &reviewed, &hunk_ids(&files), READ, NOW).expect("the hunks are the subject's");
        prop_assert_eq!(brain, before);
    }

    /// Whatever was accepted on one revision, on another: no accepted line
    /// vouches for more than one line, and a line is carried only if a line
    /// with the same file, kind, text and context was accepted. A line whose
    /// text changed is never carried.
    #[test]
    fn a_line_is_carried_only_when_nothing_about_it_changed(first in change(), second in change()) {
        let (one, two) = (subject("one"), subject("two"));
        let mut brain = empty_brain();
        accept(&mut brain, &Reviewed { subject: &one, files: &first }, &hunk_ids(&first), READ, NOW)
            .expect("the hunks are the subject's");

        let units = units_of(&second);
        let matched = carried(&brain, &units);
        let accepted_before = census(&first);
        let mut carried_now: HashMap<Unit, usize> = HashMap::new();
        let mut used_lines = std::collections::HashSet::new();
        let mut used_hunks = std::collections::HashSet::new();
        for (id, of_hunk) in &units {
            for (unit, found) in of_hunk.iter().zip(&matched[id]) {
                let Some(record) = found else { continue };
                *carried_now.entry(unit.clone()).or_default() += 1;
                let fresh = match unit {
                    Unit::Line(_) => used_lines.insert(*record),
                    Unit::Hunk(_) => used_hunks.insert(*record),
                };
                prop_assert!(fresh, "one accepted record vouched for two units");
            }
        }
        for (unit, count) in &carried_now {
            prop_assert!(accepted_before.get(unit).copied().unwrap_or(0) >= *count);
        }
        // And everything that could be carried was: as many of each unit as both revisions hold.
        for (unit, count) in census(&second) {
            let held = accepted_before.get(&unit).copied().unwrap_or(0);
            prop_assert_eq!(carried_now.get(&unit).copied().unwrap_or(0), count.min(held));
        }
        let now = status(&brain, &Reviewed { subject: &two, files: &second });
        prop_assert_eq!(now.accepted as usize + now.unmatched as usize, records(&brain));
    }

    /// Nothing but forget removes an acceptance: accepting more, at any
    /// scrutiny, and looking at another revision leave every record in
    /// place, and scrutiny only rises.
    #[test]
    fn nothing_but_forget_removes_an_acceptance(
        first in change(),
        second in change(),
        scrutinies in prop::collection::vec(SKIM..=CAREFUL, 1..5),
    ) {
        let (one, two) = (subject("one"), subject("two"));
        let mut brain = empty_brain();
        accept(&mut brain, &Reviewed { subject: &one, files: &first }, &hunk_ids(&first), READ, NOW)
            .expect("the hunks are the subject's");
        let held = brain.clone();

        let later = Reviewed { subject: &two, files: &second };
        let _ = status(&brain, &later);
        for scrutiny in scrutinies {
            accept(&mut brain, &later, &hunk_ids(&second), scrutiny, NOW).expect("the hunks are the subject's");
        }
        // Every earlier record is still there, in place, read at least as closely.
        prop_assert!(brain.accepted.len() >= held.accepted.len());
        for (now, before) in brain.accepted.iter().zip(&held.accepted) {
            prop_assert!(now.scrutiny >= before.scrutiny);
            prop_assert_eq!((&now.file, &now.text, &now.context, now.kind), (&before.file, &before.text, &before.context, before.kind));
        }
        prop_assert!(brain.accepted_hunks.len() >= held.accepted_hunks.len());
        let now = status(&brain, &later);
        prop_assert_eq!(now.accepted, now.total);
    }

    /// Forgetting a hunk forgets that hunk and no other, even when another
    /// hunk holds the very same lines, and accepting it again puts it back.
    #[test]
    fn forgetting_a_hunk_forgets_only_that_hunk(files in change(), pick in any::<prop::sample::Index>()) {
        let ids = hunk_ids(&files);
        if ids.is_empty() {
            return Ok(());
        }
        let subject = subject("head");
        let reviewed = Reviewed { subject: &subject, files: &files };
        let mut brain = empty_brain();
        accept(&mut brain, &reviewed, &ids, READ, NOW).expect("the hunks are the subject's");
        let target = ids[pick.index(ids.len())].clone();
        let before = status(&brain, &reviewed);

        forget(&mut brain, &reviewed, std::slice::from_ref(&target)).expect("the hunk is the subject's");
        let after = status(&brain, &reviewed);
        for (now, was) in after.hunks.iter().zip(&before.hunks) {
            let expected = if now.id == target { 0 } else { was.accepted };
            prop_assert_eq!(now.accepted, expected, "hunk {} after forgetting {}", &now.id, &target);
        }
        prop_assert_eq!(after.unmatched, 0);

        accept(&mut brain, &reviewed, std::slice::from_ref(&target), READ, NOW).expect("the hunk is the subject's");
        prop_assert_eq!(status(&brain, &reviewed), before);
    }

    /// Accepting hunks one at a time, in any order, accepts exactly those
    /// hunks, whatever lines they share with the others.
    #[test]
    fn accepting_a_hunk_accepts_only_that_hunk(
        files in change(),
        order in prop::collection::vec(any::<prop::sample::Index>(), 0..6),
    ) {
        let ids = hunk_ids(&files);
        if ids.is_empty() {
            return Ok(());
        }
        let subject = subject("head");
        let reviewed = Reviewed { subject: &subject, files: &files };
        let mut brain = empty_brain();
        let mut chosen = std::collections::HashSet::new();
        for pick in order {
            let target = ids[pick.index(ids.len())].clone();
            accept(&mut brain, &reviewed, std::slice::from_ref(&target), READ, NOW).expect("the hunk is the subject's");
            chosen.insert(target);
            for hunk in &status(&brain, &reviewed).hunks {
                let expected = if chosen.contains(&hunk.id) { hunk.total } else { 0 };
                prop_assert_eq!(hunk.accepted, expected, "hunk {}", &hunk.id);
            }
        }
    }
}
