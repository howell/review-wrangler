//! Generated inputs for the invariants: files, pairs of files and pairs of
//! trees (Testing RW itself → Harnesses → "Invariants").
//!
//! Shared by the test crates that state invariants, which include this file.
//! The statements are the thing to review; these only have to be varied
//! enough to find a counterexample. Inputs are built from a small alphabet of
//! lines on purpose: repeated lines, moved blocks and near-identical files
//! are where a diff goes wrong.

#![allow(dead_code)] // each test crate uses a different part

use std::collections::{BTreeMap, HashMap, HashSet};

use proptest::collection::vec;
use proptest::prelude::*;
use rw_core::diff::{FileChange, changes_from_entries};
use rw_core::git::{RawChange, TreeEntry};
use sha2::{Digest, Sha256};

// --- Files -----------------------------------------------------------------
/// A line's text, without its terminator.
pub fn line_body() -> impl Strategy<Value = Vec<u8>> {
    let common = ["", "a", "b", "c", "}", "    return x;", "fn f() {", "// note"];
    prop_oneof![
        6 => prop::sample::select(common.to_vec()).prop_map(|text| text.as_bytes().to_vec()),
        2 => vec(0x20u8..0x7f, 0..12),
        // Any byte but NUL, which would make the file binary, and LF.
        1 => vec(prop_oneof![1u8..=9, 11u8..=255], 1..8),
    ]
}

/// A line: its text and its terminator, LF or now and then CRLF.
pub fn line() -> impl Strategy<Value = Vec<u8>> {
    (line_body(), prop_oneof![9 => Just(&b"\n"[..]), 1 => Just(&b"\r\n"[..])]).prop_map(
        |(mut body, terminator)| {
            body.extend_from_slice(terminator);
            body
        },
    )
}

/// A text file. Its last line sometimes has no terminator.
pub fn text() -> impl Strategy<Value = Vec<u8>> {
    (vec(line(), 0..40), any::<bool>()).prop_map(|(lines, cut)| {
        let mut content = lines.concat();
        if cut && content.ends_with(b"\n") {
            content.pop();
        }
        content
    })
}

/// A file with a few runs of lines removed or put in.
pub fn edited(old: Vec<u8>) -> impl Strategy<Value = Vec<u8>> {
    vec((any::<prop::sample::Index>(), 0usize..4, vec(line(), 0..4)), 1..5).prop_map(move |edits| {
        let mut lines: Vec<Vec<u8>> =
            old.split_inclusive(|byte| *byte == b'\n').map(<[u8]>::to_vec).collect();
        for (at, remove, insert) in edits {
            let start = at.index(lines.len() + 1);
            let end = (start + remove).min(lines.len());
            lines.splice(start..end, insert);
        }
        lines.concat()
    })
}

/// An old file and a new one: unrelated files that share many lines, or one
/// file before and after a few edits.
pub fn file_pair() -> impl Strategy<Value = (Vec<u8>, Vec<u8>)> {
    prop_oneof![(text(), text()), text().prop_flat_map(|old| (Just(old.clone()), edited(old))),]
}

// --- Trees ----------------------------------------------------------------

/// An ID shaped like git's for a blob: equal content, equal ID.
pub fn blob_id(content: &[u8]) -> String {
    Sha256::digest(content)[..20].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A tree: each path's mode and content.
pub type Tree = BTreeMap<String, (u32, Vec<u8>)>;

/// What RW makes of the difference between two trees.
pub fn changes_between(base: &Tree, head: &Tree) -> Vec<FileChange> {
    let mut blobs: HashMap<String, Vec<u8>> = HashMap::new();
    let mut entry = |tree: &Tree, path: &str| {
        tree.get(path).map(|(mode, content)| {
            let id = blob_id(content);
            blobs.insert(id.clone(), content.clone());
            TreeEntry { mode: *mode, id }
        })
    };
    let paths: HashSet<&String> = base.keys().chain(head.keys()).collect();
    let mut entries: Vec<RawChange> = paths
        .into_iter()
        .filter(|path| base.get(*path) != head.get(*path))
        .map(|path| RawChange {
            path: path.as_bytes().to_vec(),
            old: entry(base, path),
            new: entry(head, path),
        })
        .collect();
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    changes_from_entries(&entries, &blobs.into())
}

/// What happens to one file of the base tree.
#[derive(Debug, Clone)]
pub enum Fate {
    Keep,
    Edit(Vec<u8>),
    Delete,
    MoveTo(usize),
    MoveAndEdit(usize, Vec<u8>),
    CopyTo(usize),
    MakeExecutable,
    EditAndMakeExecutable(Vec<u8>),
    MoveAndMakeExecutable(usize),
}

pub const PATHS: [&str; 8] =
    ["a.txt", "b.txt", "src/c.rs", "src/d.rs", "docs/e.md", "new/f.txt", "new/g.rs", "z.txt"];

pub fn fate(content: Vec<u8>) -> impl Strategy<Value = Fate> {
    prop_oneof![
        2 => Just(Fate::Keep),
        2 => edited(content.clone()).prop_map(Fate::Edit),
        2 => Just(Fate::Delete),
        2 => (4usize..8).prop_map(Fate::MoveTo),
        2 => ((4usize..8), edited(content.clone())).prop_map(|(to, new)| Fate::MoveAndEdit(to, new)),
        1 => (4usize..8).prop_map(Fate::CopyTo),
        1 => Just(Fate::MakeExecutable),
        1 => edited(content.clone()).prop_map(Fate::EditAndMakeExecutable),
        1 => (4usize..8).prop_map(Fate::MoveAndMakeExecutable),
    ]
}

/// A base tree and a head tree made from it by editing, deleting, moving and
/// copying files, plus a few files that are simply new.
pub fn trees() -> impl Strategy<Value = (Tree, Tree)> {
    vec(text().prop_flat_map(|content| (Just(content.clone()), fate(content))), 1..4)
        .prop_flat_map(|files| (Just(files), vec((4usize..8, text()), 0..2)))
        .prop_map(|(files, added)| {
            let mut base = Tree::new();
            let mut head = Tree::new();
            for (index, (content, fate)) in files.into_iter().enumerate() {
                let path = PATHS[index].to_owned();
                base.insert(path.clone(), (0o100644, content.clone()));
                match fate {
                    Fate::Keep => drop(head.insert(path, (0o100644, content))),
                    Fate::Edit(new) => drop(head.insert(path, (0o100644, new))),
                    Fate::Delete => {}
                    Fate::MoveTo(to) => {
                        drop(head.insert(PATHS[to].to_owned(), (0o100644, content)))
                    }
                    Fate::MoveAndEdit(to, new) => {
                        drop(head.insert(PATHS[to].to_owned(), (0o100644, new)));
                    }
                    Fate::CopyTo(to) => {
                        head.insert(path, (0o100644, content.clone()));
                        head.insert(PATHS[to].to_owned(), (0o100644, content));
                    }
                    Fate::MakeExecutable => drop(head.insert(path, (0o100755, content))),
                    Fate::EditAndMakeExecutable(new) => drop(head.insert(path, (0o100755, new))),
                    Fate::MoveAndMakeExecutable(to) => {
                        drop(head.insert(PATHS[to].to_owned(), (0o100755, content)))
                    }
                }
            }
            for (to, content) in added {
                head.entry(PATHS[to].to_owned()).or_insert((0o100644, content));
            }
            (base, head)
        })
}
