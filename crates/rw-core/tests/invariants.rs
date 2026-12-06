//! Invariants of the diff engine, checked on generated inputs (Testing RW
//! itself → Invariants → "Diffs and hunks").
//!
//! Each test states something that must hold for any two files, or any two
//! trees, and proptest looks for a counterexample. The statements are the
//! thing to review; the generators only have to be varied enough to find one.
//!
//! The generators are in `support/generate.rs`, shared with the other test
//! crates that state invariants.

#[path = "support/generate.rs"]
mod generate;
mod support;

use std::collections::{HashMap, HashSet};

use generate::{Tree, blob_id, changes_between, file_pair, trees};
use proptest::prelude::*;
use rw_core::diff::FileChange;
use rw_protocol::{FileStatus, LineKind};
use sha2::{Digest, Sha256};
use support::oracle;

/// The one file change between an old and a new version of a file.
fn change_of(old: &[u8], new: &[u8]) -> FileChange {
    let tree = |content: &[u8]| Tree::from([("f".to_owned(), (0o100644, content.to_vec()))]);
    let mut changes = changes_between(&tree(old), &tree(new));
    assert_eq!(changes.len(), 1);
    changes.remove(0)
}

/// A hunk ID worked out here from the Bible's encoding, not by RW.
fn id_from_the_specification(
    change: &FileChange,
    removed: &[&[u8]],
    added: &[&[u8]],
    occurrence: u64,
    modes: Option<(u32, u32)>,
) -> String {
    fn string(out: &mut Vec<u8>, bytes: &[u8]) {
        out.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
        out.extend_from_slice(bytes);
    }
    fn list(out: &mut Vec<u8>, items: &[&[u8]]) {
        out.extend_from_slice(&(items.len() as u64).to_be_bytes());
        for item in items {
            string(out, item);
        }
    }
    let path = |side: &Option<rw_core::diff::FileSide>| {
        side.as_ref().map_or_else(Vec::new, |side| side.path.clone())
    };
    let blob = |side: &Option<rw_core::diff::FileSide>| {
        side.as_ref().map_or_else(String::new, |side| side.blob.clone())
    };
    let mut preimage = Vec::new();
    string(&mut preimage, b"h1");
    string(&mut preimage, &path(&change.old));
    string(&mut preimage, &path(&change.new));
    string(&mut preimage, blob(&change.old).as_bytes());
    string(&mut preimage, blob(&change.new).as_bytes());
    list(&mut preimage, removed);
    list(&mut preimage, added);
    preimage.extend_from_slice(&occurrence.to_be_bytes());
    // The hunk for a change of mode goes on with the two modes, in octal.
    if let Some((old_mode, new_mode)) = modes {
        string(&mut preimage, format!("{old_mode:06o}").as_bytes());
        string(&mut preimage, format!("{new_mode:06o}").as_bytes());
    }
    let digest = Sha256::digest(&preimage);
    format!("h1_{}", digest[..16].iter().map(|byte| format!("{byte:02x}")).collect::<String>())
}

/// The lines a hunk removes and the lines it adds.
type ChangedLines<'a> = (Vec<&'a [u8]>, Vec<&'a [u8]>);

/// Checks every hunk ID of a file change against the specification, and
/// returns the IDs.
fn check_ids(change: &FileChange) -> Result<Vec<String>, TestCaseError> {
    // How many hunks so far removed and added exactly these lines.
    let mut seen: HashMap<ChangedLines<'_>, u64> = HashMap::new();
    let mut ids = Vec::new();
    for hunk in &change.hunks {
        let of = |kind: LineKind| -> Vec<&[u8]> {
            hunk.lines
                .iter()
                .filter(|line| line.kind == kind)
                .map(|line| line.content.as_slice())
                .collect()
        };
        let (removed, added) = (of(LineKind::Removed), of(LineKind::Added));
        // The hunk for a change of mode has no lines and is not counted among
        // the hunks that share lines.
        let expected = if hunk.mode_change.is_some() {
            prop_assert!(hunk.lines.is_empty());
            id_from_the_specification(change, &[], &[], 0, hunk.mode_change)
        } else {
            let occurrence = seen.entry((removed.clone(), added.clone())).or_default();
            *occurrence += 1;
            id_from_the_specification(change, &removed, &added, *occurrence - 1, None)
        };
        prop_assert_eq!(hunk.id.as_str(), expected.as_str());
        ids.push(expected);
    }
    Ok(ids)
}

/// How many lines a file has.
fn line_count(content: &[u8]) -> u32 {
    content.split_inclusive(|byte| *byte == b'\n').count() as u32
}

// --- One file --------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig { cases: 500, ..ProptestConfig::default() })]

    /// Applying a file's hunks to its old content gives its new content.
    #[test]
    fn hunks_applied_to_the_old_file_give_the_new_file((old, new) in file_pair()) {
        prop_assume!(old != new);
        let change = change_of(&old, &new);
        prop_assert!(!change.binary);
        let applied = oracle::apply(&old, &change.hunks).map_err(TestCaseError::fail)?;
        prop_assert_eq!(applied, new);
    }

    /// Every hunk ID is what the Bible's encoding gives, and no two hunks of a
    /// file share one.
    #[test]
    fn hunk_ids_follow_the_specification_and_do_not_repeat((old, new) in file_pair()) {
        prop_assume!(old != new);
        let ids = check_ids(&change_of(&old, &new))?;
        let unique: HashSet<&String> = ids.iter().collect();
        prop_assert_eq!(unique.len(), ids.len());
    }

    /// The same two files always give the same hunks and IDs.
    #[test]
    fn the_same_files_give_the_same_hunks((old, new) in file_pair()) {
        prop_assume!(old != new);
        prop_assert_eq!(change_of(&old, &new), change_of(&old, &new));
    }

    /// Hunks have the shape the specification gives them: at least one changed
    /// line; three lines of context on each side unless the file ends first;
    /// never more than six unchanged lines inside a hunk; and more than six
    /// between one hunk's changes and the next's.
    #[test]
    fn hunks_have_three_lines_of_context_and_merge_within_six((old, new) in file_pair()) {
        prop_assume!(old != new);
        let change = change_of(&old, &new);
        let (old_total, new_total) = (line_count(&old), line_count(&new));
        // Unchanged lines after the previous hunk's last change, in old-file line numbers.
        let mut previous_last_change: Option<u32> = None;

        for hunk in change.hunks.iter().filter(|hunk| !hunk.lines.is_empty()) {
            let changed = |line: &rw_core::diff::Line| line.kind != LineKind::Context;
            let first = hunk.lines.iter().position(changed);
            let last = hunk.lines.iter().rposition(changed);
            let (Some(first), Some(last)) = (first, last) else {
                return Err(TestCaseError::fail("a hunk with no changed line"));
            };

            let leading = first as u32;
            let trailing = (hunk.lines.len() - 1 - last) as u32;
            prop_assert!(leading <= 3 && trailing <= 3);
            let starts_the_file = hunk.lines[0].old_number.is_none_or(|n| n == 1)
                && hunk.lines[0].new_number.is_none_or(|n| n == 1);
            prop_assert!(leading == 3 || starts_the_file, "less context than there is above");
            let end = hunk.lines.last().expect("not empty");
            let ends_the_file = end.old_number.is_none_or(|n| n == old_total)
                && end.new_number.is_none_or(|n| n == new_total);
            prop_assert!(trailing == 3 || ends_the_file, "less context than there is below");

            let mut run = 0;
            for line in &hunk.lines[first..=last] {
                run = if changed(line) { 0 } else { run + 1 };
                prop_assert!(run <= 6, "more than six unchanged lines inside one hunk");
            }

            // In old-file numbering: the last line before this hunk's first
            // change, and the first line after its last change.
            let before_first_change = hunk.old_start + leading - u32::from(hunk.old_lines > 0);
            let after_last_change = hunk.old_start + hunk.old_lines - trailing
                + u32::from(hunk.old_lines == 0);
            if let Some(previous) = previous_last_change {
                let between = before_first_change + 1 - previous;
                prop_assert!(between > 6, "two hunks only {between} unchanged lines apart");
            }
            previous_last_change = Some(after_last_change);
        }
    }
}

// --- Whole trees: renames, copies and modes ---------------------------------

proptest! {
    #![proptest_config(ProptestConfig { cases: 500, ..ProptestConfig::default() })]

    /// Whatever RW pairs as a rename or a copy, every path that differs is
    /// accounted for exactly once, and each file change's hunks turn the
    /// content of the side it names as old into the content of its new side.
    #[test]
    fn every_changed_path_is_accounted_for_and_its_hunks_apply((base, head) in trees()) {
        let changes = changes_between(&base, &head);
        let path = |side: &rw_core::diff::FileSide| String::from_utf8(side.path.clone()).expect("ASCII");

        // Ordered by path.
        let order: Vec<&[u8]> = changes.iter().map(FileChange::sort_path).collect();
        prop_assert!(order.windows(2).all(|pair| pair[0] <= pair[1]));

        // Each path that is new or different at head is some change's new side, once.
        let mut destinations: Vec<String> =
            changes.iter().filter_map(|change| change.new.as_ref().map(path)).collect();
        destinations.sort();
        let expected: Vec<String> =
            head.keys().filter(|key| base.get(*key) != head.get(*key)).cloned().collect();
        prop_assert_eq!(destinations, expected);

        // Each path gone at head is deleted or renamed away, once and not both.
        let mut gone: Vec<String> = changes
            .iter()
            .filter(|change| matches!(change.status, FileStatus::Deleted | FileStatus::Renamed))
            .filter_map(|change| change.old.as_ref().map(path))
            .collect();
        gone.sort();
        let expected: Vec<String> =
            base.keys().filter(|key| !head.contains_key(*key)).cloned().collect();
        prop_assert_eq!(gone, expected);

        let mut ids = HashSet::new();
        for change in &changes {
            // The old side is what the base really holds at that path.
            let old = match &change.old {
                Some(side) => {
                    let (mode, content) = &base[&path(side)];
                    prop_assert_eq!((side.mode, &side.blob), (*mode, &blob_id(content)));
                    content.clone()
                }
                None => Vec::new(),
            };
            let new = change.new.as_ref().map_or_else(Vec::new, |side| head[&path(side)].1.clone());
            prop_assert!(!change.binary);
            let applied = oracle::apply(&old, &change.hunks).map_err(TestCaseError::fail)?;
            prop_assert_eq!(applied, new);

            // A file whose mode changes has one hunk that says so, with both
            // modes, after its other hunks. No other file has one.
            let mode_hunks: Vec<(u32, u32)> =
                change.hunks.iter().filter_map(|hunk| hunk.mode_change).collect();
            let mode_changed = match (&change.old, &change.new) {
                (Some(old), Some(new)) if old.mode != new.mode => vec![(old.mode, new.mode)],
                _ => Vec::new(),
            };
            prop_assert_eq!(&mode_hunks, &mode_changed);
            prop_assert!(change.hunks.iter().rev().skip(1).all(|hunk| hunk.mode_change.is_none()));
            prop_assert!(!change.hunks.is_empty());

            // A pairing is at least half alike; nothing else reports a similarity.
            let paired = matches!(change.status, FileStatus::Renamed | FileStatus::Copied);
            prop_assert_eq!(change.similarity.is_some(), paired);
            prop_assert!(change.similarity.is_none_or(|percent| (50..=100).contains(&percent)));
            // A copy's source was deleted or modified; an untouched file is never one.
            if change.status == FileStatus::Copied {
                let source = path(change.old.as_ref().expect("a copy has a source"));
                prop_assert!(base.get(&source) != head.get(&source));
            }

            for id in check_ids(change)? {
                prop_assert!(ids.insert(id), "a hunk ID appears twice in one subject");
            }
        }
    }
}
