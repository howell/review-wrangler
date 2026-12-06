//! The diff engine: from two trees to files, hunks and hunk IDs.
//!
//! See `docs/bible.md`: D-12 and Specifications → Hunk identity.

pub mod id;
pub mod lines;
pub mod rename;

use std::collections::{HashMap, HashSet};

use rw_protocol::{DiffLine, FileDiff, FileStatus, HunkFormat, HunkId, LineKind, SubjectDiff};

use crate::error::Result;
use crate::git::{Git, MODE_GITLINK, MODE_SYMLINK, RawChange, TreeEntry};
use id::{HunkIdentity, hunk_id};
use lines::{MAX_DIFF_BYTES, diff_lines, has_too_many_lines, is_binary};
use rename::{Candidate, FileClass, Source, detect};

/// One side of a changed file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSide {
    /// The path as git stores it: raw bytes, `/` separators.
    pub path: Vec<u8>,
    /// The git file mode, such as `0o100644`.
    pub mode: u32,
    /// The blob ID, or for a submodule the commit it points at.
    pub blob: String,
}

/// One changed file, with exact bytes. [`FileChange::to_protocol`] gives the
/// JSON form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub status: FileStatus,
    pub old: Option<FileSide>,
    pub new: Option<FileSide>,
    /// For a rename or copy, how alike the two files are, in percent.
    pub similarity: Option<u8>,
    pub binary: bool,
    /// True when either side is too large to diff line by line: over
    /// [`MAX_DIFF_BYTES`], or text of more than [`lines::MAX_DIFF_LINES`] lines.
    pub too_large: bool,
    /// Never empty: a change with no changed lines has one hunk with no lines.
    /// A change of mode is a hunk of its own, after the others.
    pub hunks: Vec<Hunk>,
}

/// What a set of tree entries names: the content of each blob, or for a blob
/// too large to diff, its size alone.
#[derive(Debug, Clone, Default)]
pub struct Blobs {
    content: HashMap<String, Vec<u8>>,
    /// Blobs over [`MAX_DIFF_BYTES`], which are never read, with their sizes.
    unread: HashMap<String, u64>,
}

impl Blobs {
    /// Records a blob's content.
    pub fn insert(&mut self, id: String, content: Vec<u8>) {
        self.content.insert(id, content);
    }

    /// Records a blob that is too large to read, by its size in bytes.
    pub fn insert_unread(&mut self, id: String, size: u64) {
        self.unread.insert(id, size);
    }

    fn holds(&self, id: &str) -> bool {
        self.content.contains_key(id) || self.unread.contains_key(id)
    }
}

impl From<HashMap<String, Vec<u8>>> for Blobs {
    fn from(content: HashMap<String, Vec<u8>>) -> Self {
        Self { content, unread: HashMap::new() }
    }
}

/// One hunk, with exact bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    pub id: HunkId,
    /// As in a unified diff header: the 1-based first line, or the line the
    /// hunk follows when it spans no lines on this side.
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub lines: Vec<Line>,
    /// For the hunk that records a change of file mode: the mode at base and
    /// at head. Such a hunk has no lines.
    pub mode_change: Option<(u32, u32)>,
}

/// One line of a hunk. `content` keeps the line's terminator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub kind: LineKind,
    pub old_number: Option<u32>,
    pub new_number: Option<u32>,
    pub content: Vec<u8>,
}

impl Hunk {
    pub fn removed(&self) -> u32 {
        self.lines.iter().filter(|line| line.kind == LineKind::Removed).count() as u32
    }

    pub fn added(&self) -> u32 {
        self.lines.iter().filter(|line| line.kind == LineKind::Added).count() as u32
    }
}

/// Diffs two trees of a repository.
pub fn diff_trees(git: &Git, base_tree: &str, head_tree: &str) -> Result<Vec<FileChange>> {
    let entries = git.changed_entries(base_tree, head_tree)?;

    // Read every blob the entries name, once each. Submodule entries name
    // commits, which are not read. Neither is a blob over the size limit:
    // its size is asked for first, so that a huge file costs no memory.
    let mut blobs = Blobs::default();
    if !entries.is_empty() {
        let mut objects = git.objects()?;
        for entry in entries.iter().flat_map(|change| [&change.old, &change.new]).flatten() {
            if entry.mode == MODE_GITLINK || blobs.holds(&entry.id) {
                continue;
            }
            let size = objects.size(&entry.id)?;
            if size > MAX_DIFF_BYTES {
                blobs.insert_unread(entry.id.clone(), size);
            } else {
                blobs.insert(entry.id.clone(), objects.blob(&entry.id)?);
            }
        }
    }

    Ok(changes_from_entries(&entries, &blobs))
}

/// Turns the paths that differ between two trees into file changes with hunks.
///
/// `blobs` holds the content of every blob the entries name. This function
/// touches nothing else, so the same entries and contents always give the same
/// hunks and IDs.
pub fn changes_from_entries(entries: &[RawChange], blobs: &Blobs) -> Vec<FileChange> {
    let content = |entry: &TreeEntry| content_of(entry, blobs);

    // A path whose type changes, between a regular file, a symbolic link and a
    // submodule, is one thing removed and another added, as git shows it.
    // Diffing a link's target against a file's lines would describe neither.
    let entries: Vec<RawChange> = entries
        .iter()
        .flat_map(|change| match (&change.old, &change.new) {
            (Some(old), Some(new)) if file_type(old.mode) != file_type(new.mode) => vec![
                RawChange { path: change.path.clone(), old: Some(old.clone()), new: None },
                RawChange { path: change.path.clone(), old: None, new: Some(new.clone()) },
            ],
            _ => vec![change.clone()],
        })
        .collect();

    // Sort the entries into what rename detection works with.
    let mut deleted: Vec<&RawChange> = Vec::new();
    let mut modified: Vec<&RawChange> = Vec::new();
    let mut added: Vec<&RawChange> = Vec::new();
    for change in &entries {
        match (&change.old, &change.new) {
            (Some(_), None) => deleted.push(change),
            (Some(_), Some(_)) => modified.push(change),
            (None, Some(_)) => added.push(change),
            (None, None) => {}
        }
    }
    let pairings = detect(
        &old_sides(&deleted, blobs),
        &old_sides(&modified, blobs),
        &new_sides(&added, blobs),
    );

    let side = |path: &[u8], entry: &TreeEntry| FileSide {
        path: path.to_vec(),
        mode: entry.mode,
        blob: entry.id.clone(),
    };
    let old_of = |change: &RawChange| change.old.as_ref().map(|entry| side(&change.path, entry));
    let new_of = |change: &RawChange| change.new.as_ref().map(|entry| side(&change.path, entry));

    let mut changes: Vec<FileChange> = Vec::new();
    let mut renamed_away: HashSet<usize> = HashSet::new();
    let mut paired: HashSet<usize> = HashSet::new();

    for pairing in &pairings {
        let source = match pairing.source {
            Source::Deleted(index) => deleted[index],
            Source::Modified(index) => modified[index],
        };
        if pairing.rename
            && let Source::Deleted(index) = pairing.source
        {
            renamed_away.insert(index);
        }
        paired.insert(pairing.destination);
        changes.push(FileChange {
            status: if pairing.rename { FileStatus::Renamed } else { FileStatus::Copied },
            old: old_of(source),
            new: new_of(added[pairing.destination]),
            similarity: Some(pairing.similarity),
            binary: false,
            too_large: false,
            hunks: Vec::new(),
        });
    }
    for (index, change) in deleted.iter().enumerate() {
        if !renamed_away.contains(&index) {
            changes.push(unpaired(FileStatus::Deleted, old_of(change), None));
        }
    }
    for change in &modified {
        changes.push(unpaired(FileStatus::Modified, old_of(change), new_of(change)));
    }
    for (index, change) in added.iter().enumerate() {
        if !paired.contains(&index) {
            changes.push(unpaired(FileStatus::Added, None, new_of(change)));
        }
    }

    for change in &mut changes {
        let old =
            change.old.as_ref().map(|side| TreeEntry { mode: side.mode, id: side.blob.clone() });
        let new =
            change.new.as_ref().map(|side| TreeEntry { mode: side.mode, id: side.blob.clone() });
        let old_content = old.as_ref().and_then(&content);
        let new_content = new.as_ref().and_then(&content);
        // Too large in bytes, which is known without reading the file, comes
        // first. A file that was read is binary before it is too long.
        let unread = |entry: &Option<TreeEntry>| {
            entry.as_ref().is_some_and(|entry| blobs.unread.contains_key(&entry.id))
        };
        let binary = !(unread(&old) || unread(&new))
            && (old_content.is_some_and(is_binary) || new_content.is_some_and(is_binary));
        let too_large = unread(&old)
            || unread(&new)
            || (!binary
                && (old_content.is_some_and(has_too_many_lines)
                    || new_content.is_some_and(has_too_many_lines)));
        change.binary = binary;
        change.too_large = too_large;
        change.hunks = hunks_for(change, old_content, new_content);
    }

    // By path. A path whose type changed appears twice: what was removed, then
    // what replaced it.
    changes.sort_by(|a, b| {
        let removed_first = |change: &FileChange| change.new.is_some();
        a.sort_path().cmp(b.sort_path()).then(removed_first(a).cmp(&removed_first(b)))
    });
    changes
}

/// The part of a git mode that says what kind of thing an entry is: a regular
/// file, a symbolic link or a submodule. The rest holds permission bits.
fn file_type(mode: u32) -> u32 {
    mode & 0o170000
}

/// The content of a tree entry. A submodule entry names a commit, not a blob,
/// and has none.
fn content_of<'a>(entry: &TreeEntry, blobs: &'a Blobs) -> Option<&'a [u8]> {
    // A blob over the size limit is not read either.
    if entry.mode == MODE_GITLINK || blobs.unread.contains_key(&entry.id) {
        return None;
    }
    Some(blobs.content[&entry.id].as_slice())
}

fn old_sides<'a>(changes: &[&'a RawChange], blobs: &'a Blobs) -> Vec<Candidate<'a>> {
    changes.iter().map(|change| candidate(&change.path, change.old.as_ref(), blobs)).collect()
}

fn new_sides<'a>(changes: &[&'a RawChange], blobs: &'a Blobs) -> Vec<Candidate<'a>> {
    changes.iter().map(|change| candidate(&change.path, change.new.as_ref(), blobs)).collect()
}

/// One side of a changed path, as rename detection sees it.
fn candidate<'a>(path: &'a [u8], entry: Option<&'a TreeEntry>, blobs: &'a Blobs) -> Candidate<'a> {
    let entry = entry.expect("deleted and modified paths have an old side, added paths a new one");
    let class = match entry.mode {
        MODE_GITLINK => FileClass::Submodule,
        MODE_SYMLINK => FileClass::SymbolicLink,
        _ => FileClass::Regular,
    };
    let bytes = content_of(entry, blobs);
    // A file too large to diff is not compared line by line either: like a
    // binary file, it pairs only with a file that has the same blob ID.
    let size = bytes
        .map(|bytes| bytes.len() as u64)
        .or_else(|| blobs.unread.get(&entry.id).copied())
        .unwrap_or(0);
    Candidate {
        path,
        blob: &entry.id,
        class,
        size,
        text: bytes.filter(|bytes| {
            class == FileClass::Regular && !is_binary(bytes) && !has_too_many_lines(bytes)
        }),
    }
}

/// The lines a hunk removes and the lines it adds.
type ChangedLines<'a> = (Vec<&'a [u8]>, Vec<&'a [u8]>);

fn unpaired(status: FileStatus, old: Option<FileSide>, new: Option<FileSide>) -> FileChange {
    FileChange {
        status,
        old,
        new,
        similarity: None,
        binary: false,
        too_large: false,
        hunks: Vec::new(),
    }
}

/// The hunks of one file change, whose `binary` and `too_large` are already set.
fn hunks_for(change: &FileChange, old: Option<&[u8]>, new: Option<&[u8]>) -> Vec<Hunk> {
    let old_path = change.old.as_ref().map_or(&[][..], |side| &side.path);
    let new_path = change.new.as_ref().map_or(&[][..], |side| &side.path);
    let old_blob = change.old.as_ref().map_or("", |side| &side.blob);
    let new_blob = change.new.as_ref().map_or("", |side| &side.blob);
    let identity =
        |removed: &[&[u8]], added: &[&[u8]], occurrence: u64, modes: Option<(u32, u32)>| {
            hunk_id(&HunkIdentity {
                old_path,
                new_path,
                old_blob,
                new_blob,
                removed,
                added,
                occurrence,
                modes,
            })
        };
    let without_lines = |modes: Option<(u32, u32)>| Hunk {
        id: identity(&[], &[], 0, modes),
        old_start: 0,
        old_lines: 0,
        new_start: 0,
        new_lines: 0,
        lines: Vec::new(),
        mode_change: modes,
    };

    // A change of mode is a hunk of its own, so that coverage accounts for it
    // and a reviewer can accept it. A path whose type changes was split into
    // a deletion and an addition before this point, so what differs here is
    // the permission bits of a regular file.
    let mode_hunk = match (&change.old, &change.new) {
        (Some(old), Some(new)) if old.mode != new.mode => {
            Some(without_lines(Some((old.mode, new.mode))))
        }
        _ => None,
    };
    let is_submodule =
        |side: &Option<FileSide>| side.as_ref().is_some_and(|side| side.mode == MODE_GITLINK);
    let submodule = is_submodule(&change.old) || is_submodule(&change.new);

    let content_hunks =
        if change.status == FileStatus::Modified && old_blob == new_blob && mode_hunk.is_some() {
            // The mode is all that changed, and its hunk says so.
            Vec::new()
        } else if submodule || change.binary || change.too_large || old_blob == new_blob {
            // A change with no changed lines still has to appear in coverage, so
            // it gets one hunk with no lines: a submodule moved, a binary file, a
            // file too large to diff, a pure rename or a pure copy.
            vec![without_lines(None)]
        } else {
            let of_lines = |removed: &[&[u8]], added: &[&[u8]], occurrence: u64| {
                identity(removed, added, occurrence, None)
            };
            text_hunks(old.unwrap_or_default(), new.unwrap_or_default(), &of_lines)
                // An empty file was added or deleted.
                .unwrap_or_else(|| vec![without_lines(None)])
        };
    content_hunks.into_iter().chain(mode_hunk).collect()
}

/// Gives a hunk of lines its ID: from the lines it removes, the lines it adds
/// and its occurrence index.
type IdOfLines<'a> = dyn Fn(&[&[u8]], &[&[u8]], u64) -> HunkId + 'a;

/// The hunks of a text diff, or `None` when no line differs.
fn text_hunks(old: &[u8], new: &[u8], identity: &IdOfLines<'_>) -> Option<Vec<Hunk>> {
    let text_hunks = diff_lines(old, new);
    if text_hunks.is_empty() {
        return None;
    }

    // How many hunks so far removed and added exactly these lines.
    let mut seen: HashMap<ChangedLines<'_>, u64> = HashMap::new();
    let hunks = text_hunks
        .into_iter()
        .map(|hunk| {
            let of_kind = |kind: LineKind| -> Vec<&[u8]> {
                hunk.lines
                    .iter()
                    .filter(|line| line.kind == kind)
                    .map(|line| line.content)
                    .collect()
            };
            let removed = of_kind(LineKind::Removed);
            let added = of_kind(LineKind::Added);
            let occurrence = seen.entry((removed.clone(), added.clone())).or_default();
            let id = identity(&removed, &added, *occurrence);
            *occurrence += 1;

            // A unified diff numbers a side that spans no lines by the line before it.
            let start = |offset: u32, count: u32| if count == 0 { offset } else { offset + 1 };
            Hunk {
                id,
                old_start: start(hunk.old_offset, hunk.old_lines),
                old_lines: hunk.old_lines,
                new_start: start(hunk.new_offset, hunk.new_lines),
                new_lines: hunk.new_lines,
                lines: hunk
                    .lines
                    .iter()
                    .map(|line| Line {
                        kind: line.kind,
                        old_number: line.old_number,
                        new_number: line.new_number,
                        content: line.content.to_vec(),
                    })
                    .collect(),
                mode_change: None,
            }
        })
        .collect();
    Some(hunks)
}

impl FileChange {
    /// The path files are ordered by: the path at head, or at base for a deleted file.
    pub fn sort_path(&self) -> &[u8] {
        self.new.as_ref().or(self.old.as_ref()).map_or(&[][..], |side| &side.path)
    }

    /// The JSON form. Paths and lines that are not valid UTF-8 have their
    /// invalid bytes replaced; hunk IDs were computed from the exact bytes.
    pub fn to_protocol(&self) -> FileDiff {
        let path = |side: &FileSide| String::from_utf8_lossy(&side.path).into_owned();
        let mode = |side: &FileSide| format!("{:06o}", side.mode);
        let exact = |side: &Option<FileSide>| {
            side.as_ref().is_none_or(|side| std::str::from_utf8(&side.path).is_ok())
        };
        FileDiff {
            status: self.status,
            old_path: self.old.as_ref().map(path),
            new_path: self.new.as_ref().map(path),
            path_lossy: !(exact(&self.old) && exact(&self.new)),
            old_mode: self.old.as_ref().map(mode),
            new_mode: self.new.as_ref().map(mode),
            old_blob: self.old.as_ref().map(|side| side.blob.clone()),
            new_blob: self.new.as_ref().map(|side| side.blob.clone()),
            similarity: self.similarity,
            binary: self.binary,
            too_large: self.too_large,
            hunks: self.hunks.iter().map(Hunk::to_protocol).collect(),
        }
    }
}

impl Hunk {
    /// The JSON form.
    pub fn to_protocol(&self) -> rw_protocol::Hunk {
        rw_protocol::Hunk {
            id: self.id.clone(),
            old_start: self.old_start,
            old_lines: self.old_lines,
            new_start: self.new_start,
            new_lines: self.new_lines,
            removed: self.removed(),
            added: self.added(),
            mode_change: self.mode_change.map(|(old, new)| rw_protocol::ModeChange {
                old: format!("{old:06o}"),
                new: format!("{new:06o}"),
            }),
            lines: self
                .lines
                .iter()
                .map(|line| {
                    let text = String::from_utf8_lossy(&line.content);
                    DiffLine {
                        kind: line.kind,
                        old_line: line.old_number,
                        new_line: line.new_number,
                        lossy: matches!(text, std::borrow::Cow::Owned(_)),
                        text: text.into_owned(),
                    }
                })
                .collect(),
        }
    }
}

/// A subject's diff in its JSON form.
pub fn to_subject_diff(subject: rw_protocol::Subject, changes: &[FileChange]) -> SubjectDiff {
    SubjectDiff {
        subject,
        hunk_format: HunkFormat::H1,
        files: changes.iter().map(FileChange::to_protocol).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REGULAR: u32 = 0o100644;

    /// Builds entries and blob contents without a repository. Blob IDs are
    /// made up: the engine only compares them.
    #[derive(Default)]
    struct Fixture {
        entries: Vec<RawChange>,
        blobs: HashMap<String, Vec<u8>>,
    }

    impl Fixture {
        fn blob(&mut self, content: &[u8]) -> TreeEntry {
            self.blob_with_mode(content, REGULAR)
        }

        fn blob_with_mode(&mut self, content: &[u8], mode: u32) -> TreeEntry {
            // Any stable name will do; identical content must share an ID.
            let id = format!(
                "{:040x}",
                content.iter().fold(content.len() as u128, |hash, &byte| {
                    hash.wrapping_mul(1_099_511_628_211).wrapping_add(u128::from(byte) + 1)
                })
            );
            self.blobs.insert(id.clone(), content.to_vec());
            TreeEntry { mode, id }
        }

        fn change(&mut self, path: &str, old: Option<TreeEntry>, new: Option<TreeEntry>) {
            self.entries.push(RawChange { path: path.as_bytes().to_vec(), old, new });
        }

        fn modify(&mut self, path: &str, old: &[u8], new: &[u8]) {
            let (old, new) = (self.blob(old), self.blob(new));
            self.change(path, Some(old), Some(new));
        }

        fn add(&mut self, path: &str, content: &[u8]) {
            let new = self.blob(content);
            self.change(path, None, Some(new));
        }

        fn delete(&mut self, path: &str, content: &[u8]) {
            let old = self.blob(content);
            self.change(path, Some(old), None);
        }

        fn changes(&self) -> Vec<FileChange> {
            changes_from_entries(&self.entries, &self.blobs.clone().into())
        }
    }

    fn numbered(count: usize) -> Vec<String> {
        (1..=count).map(|n| format!("line {n}\n")).collect()
    }

    fn path(side: &Option<FileSide>) -> Option<&str> {
        side.as_ref().map(|side| std::str::from_utf8(&side.path).expect("test paths are UTF-8"))
    }

    #[test]
    fn a_modified_file_has_hunks_with_unified_diff_numbering() {
        let old = numbered(20).concat();
        let mut lines = numbered(20);
        lines[9] = "changed\n".into();
        let mut fixture = Fixture::default();
        fixture.modify("a.txt", old.as_bytes(), lines.concat().as_bytes());

        let changes = fixture.changes();
        assert_eq!(changes.len(), 1);
        let change = &changes[0];
        assert_eq!(change.status, FileStatus::Modified);
        assert!(!change.binary);
        assert_eq!(change.hunks.len(), 1);
        let hunk = &change.hunks[0];
        assert_eq!((hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines), (7, 7, 7, 7));
        assert_eq!((hunk.removed(), hunk.added()), (1, 1));
    }

    #[test]
    fn added_and_deleted_files_number_the_missing_side_from_zero() {
        let mut fixture = Fixture::default();
        // Nothing in common, so the two are not paired as a rename.
        fixture.add("new.txt", b"a\nb\n");
        fixture.delete("old.txt", b"x\ny\nz\n");

        let changes = fixture.changes();
        let added = &changes[0];
        assert_eq!(
            (added.status, path(&added.old), path(&added.new)),
            (FileStatus::Added, None, Some("new.txt"))
        );
        let hunk = &added.hunks[0];
        assert_eq!((hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines), (0, 0, 1, 2));

        let deleted = &changes[1];
        assert_eq!(deleted.status, FileStatus::Deleted);
        let hunk = &deleted.hunks[0];
        assert_eq!((hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines), (1, 3, 0, 0));
    }

    #[test]
    fn identical_hunks_in_one_file_get_an_occurrence_index() {
        // The same one-line change three times, far enough apart to be three hunks.
        let mut old = Vec::new();
        let mut new = Vec::new();
        for block in 0..3 {
            for n in 0..10 {
                old.push(format!("filler {block} {n}\n"));
                new.push(format!("filler {block} {n}\n"));
            }
            old.push("    return None\n".to_owned());
            new.push("    return Some(value)\n".to_owned());
        }
        let mut fixture = Fixture::default();
        fixture.modify("a.rs", old.concat().as_bytes(), new.concat().as_bytes());
        // The same change again in another file.
        fixture.modify("b.rs", b"    return None\n", b"    return Some(value)\n");

        let changes = fixture.changes();
        let ids: Vec<&str> = changes[0].hunks.iter().map(|hunk| hunk.id.as_str()).collect();
        assert_eq!(ids.len(), 3);
        assert_ne!(ids[0], ids[1]);
        assert_ne!(ids[1], ids[2]);
        assert_ne!(ids[0], ids[2]);

        // Each ID is the hash of the same lines with occurrence 0, 1 and 2.
        let (file, removed, added) =
            (&changes[0], [&b"    return None\n"[..]], [&b"    return Some(value)\n"[..]]);
        for (occurrence, id) in ids.iter().enumerate() {
            let expected = hunk_id(&HunkIdentity {
                old_path: b"a.rs",
                new_path: b"a.rs",
                old_blob: &file.old.as_ref().expect("modified").blob,
                new_blob: &file.new.as_ref().expect("modified").blob,
                removed: &removed,
                added: &added,
                occurrence: occurrence as u64,
                modes: None,
            });
            assert_eq!(*id, expected.as_str());
        }

        // The other file's hunk differs by path and blob, so it needs no index.
        assert_ne!(changes[1].hunks[0].id.as_str(), ids[0]);
    }

    #[test]
    fn a_pure_rename_is_one_hunk_with_no_lines() {
        let content = numbered(10).concat();
        let mut fixture = Fixture::default();
        fixture.delete("old.txt", content.as_bytes());
        fixture.add("new.txt", content.as_bytes());

        let changes = fixture.changes();
        assert_eq!(changes.len(), 1);
        let change = &changes[0];
        assert_eq!(
            (change.status, path(&change.old), path(&change.new), change.similarity),
            (FileStatus::Renamed, Some("old.txt"), Some("new.txt"), Some(100))
        );
        assert_eq!(change.hunks.len(), 1);
        assert!(change.hunks[0].lines.is_empty());
    }

    #[test]
    fn a_rename_with_edits_diffs_against_the_old_file() {
        let old = numbered(10).concat();
        let mut lines = numbered(10);
        lines[4] = "edited\n".into();
        let mut fixture = Fixture::default();
        fixture.delete("old.txt", old.as_bytes());
        fixture.add("new.txt", lines.concat().as_bytes());

        let changes = fixture.changes();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].status, FileStatus::Renamed);
        assert_eq!(changes[0].hunks.len(), 1);
        assert_eq!((changes[0].hunks[0].removed(), changes[0].hunks[0].added()), (1, 1));
    }

    #[test]
    fn a_copy_keeps_its_source() {
        let old = numbered(10).concat();
        let mut edited = numbered(10);
        edited[0] = "edited\n".into();
        let mut fixture = Fixture::default();
        fixture.modify("source.txt", old.as_bytes(), edited.concat().as_bytes());
        fixture.add("copy.txt", old.as_bytes());

        let changes = fixture.changes();
        assert_eq!(changes.len(), 2);
        let copy = &changes[0];
        assert_eq!(
            (copy.status, path(&copy.old), path(&copy.new), copy.similarity),
            (FileStatus::Copied, Some("source.txt"), Some("copy.txt"), Some(100))
        );
        assert!(copy.hunks[0].lines.is_empty(), "identical to the source's old content");
        assert_eq!(
            (changes[1].status, path(&changes[1].new)),
            (FileStatus::Modified, Some("source.txt"))
        );
    }

    #[test]
    fn a_binary_file_is_one_hunk_with_no_lines() {
        let mut fixture = Fixture::default();
        fixture.modify("image.png", b"PNG\0old", b"PNG\0new");
        fixture.modify("was-text.dat", b"text\n", b"\0binary now");

        for change in fixture.changes() {
            assert!(change.binary);
            assert_eq!(change.hunks.len(), 1);
            assert!(change.hunks[0].lines.is_empty());
        }
    }

    #[test]
    fn changes_with_no_lines_still_get_a_hunk() {
        let mut fixture = Fixture::default();
        // An empty file added.
        fixture.add("empty.txt", b"");
        // A mode change only.
        let (plain, executable) =
            (fixture.blob(b"#!/bin/sh\n"), fixture.blob_with_mode(b"#!/bin/sh\n", 0o100755));
        fixture.change("run.sh", Some(plain), Some(executable));
        // A submodule moved to another commit.
        let pointer = |id: &str| TreeEntry { mode: MODE_GITLINK, id: id.repeat(40) };
        fixture.change("vendor/lib", Some(pointer("a")), Some(pointer("b")));

        let changes = fixture.changes();
        assert_eq!(changes.len(), 3);
        for change in &changes {
            assert!(!change.binary);
            assert_eq!(change.hunks.len(), 1, "{:?}", path(&change.new));
            assert!(change.hunks[0].lines.is_empty());
        }
        let ids: HashSet<&str> = changes.iter().map(|change| change.hunks[0].id.as_str()).collect();
        assert_eq!(ids.len(), 3);
    }

    #[test]
    fn a_change_of_mode_is_a_hunk_of_its_own_after_the_others() {
        const EXECUTABLE: u32 = 0o100755;
        let mut fixture = Fixture::default();
        // The mode alone.
        let (plain, executable) =
            (fixture.blob(b"#!/bin/sh\n"), fixture.blob_with_mode(b"#!/bin/sh\n", EXECUTABLE));
        fixture.change("a-mode.sh", Some(plain), Some(executable));
        // The mode and a line.
        let (old, new) = (fixture.blob(b"one\n"), fixture.blob_with_mode(b"two\n", EXECUTABLE));
        fixture.change("b-both.sh", Some(old), Some(new));
        // A pure rename that also changes the mode.
        let content = numbered(10).concat();
        fixture.delete("c-old.sh", content.as_bytes());
        let renamed = fixture.blob_with_mode(content.as_bytes(), EXECUTABLE);
        fixture.change("c-new.sh", None, Some(renamed));
        // A line, and no change of mode.
        fixture.modify("d-lines.txt", b"one\n", b"two\n");

        let changes = fixture.changes();
        let shape = |change: &FileChange| -> Vec<(bool, Option<(u32, u32)>)> {
            change.hunks.iter().map(|hunk| (hunk.lines.is_empty(), hunk.mode_change)).collect()
        };
        let made_executable = Some((REGULAR, EXECUTABLE));
        assert_eq!(shape(&changes[0]), [(true, made_executable)], "the mode hunk alone");
        assert_eq!(shape(&changes[1]), [(false, None), (true, made_executable)]);
        assert_eq!(changes[2].status, FileStatus::Renamed);
        assert_eq!(shape(&changes[2]), [(true, None), (true, made_executable)]);
        assert_eq!(shape(&changes[3]), [(false, None)]);

        // The rename's two hunks with no lines are two different hunks.
        assert_ne!(changes[2].hunks[0].id, changes[2].hunks[1].id);
        // The protocol form carries the modes in octal.
        let mode = changes[0].to_protocol().hunks[0].mode_change.clone().expect("a mode change");
        assert_eq!((mode.old.as_str(), mode.new.as_str()), ("100644", "100755"));
    }

    #[test]
    fn a_file_over_the_size_limit_is_one_hunk_with_no_lines_and_is_never_read() {
        let mut fixture = Fixture::default();
        // A blob over the byte limit is recorded by its size alone.
        let big = |id: &str| TreeEntry { mode: REGULAR, id: id.repeat(40) };
        fixture.change("huge.dat", Some(big("a")), Some(big("b")));
        // Text within the byte limit, with one line too many.
        let long = "x\n".repeat(lines::MAX_DIFF_LINES + 1);
        fixture.modify("long.txt", b"short\n", long.as_bytes());
        // Exactly at the line limit, a file is diffed as usual.
        let at_the_limit = "x\n".repeat(lines::MAX_DIFF_LINES);
        let last_changed = format!("{}y\n", "x\n".repeat(lines::MAX_DIFF_LINES - 1));
        fixture.modify("limit.txt", at_the_limit.as_bytes(), last_changed.as_bytes());
        // A binary file is binary, however many line feeds it holds.
        let noisy = format!("\0{long}");
        fixture.modify("noise.bin", b"\0", noisy.as_bytes());

        let mut blobs: Blobs = fixture.blobs.clone().into();
        blobs.insert_unread("a".repeat(40), MAX_DIFF_BYTES + 1);
        blobs.insert_unread("b".repeat(40), 700 * 1024 * 1024);
        let changes = changes_from_entries(&fixture.entries, &blobs);

        let by_path = |wanted: &str| {
            changes.iter().find(|change| path(&change.new) == Some(wanted)).expect("the file")
        };
        for name in ["huge.dat", "long.txt"] {
            let change = by_path(name);
            assert!(change.too_large && !change.binary, "{name}");
            assert_eq!(change.hunks.len(), 1, "{name}");
            assert!(change.hunks[0].lines.is_empty(), "{name}");
        }
        let limit = by_path("limit.txt");
        assert!(!limit.too_large);
        assert_eq!(
            (limit.hunks.len(), limit.hunks[0].removed(), limit.hunks[0].added()),
            (1, 1, 1)
        );
        let noise = by_path("noise.bin");
        assert!(noise.binary && !noise.too_large);
        assert!(by_path("huge.dat").to_protocol().too_large);
    }

    #[test]
    fn a_file_over_the_size_limit_pairs_only_with_an_identical_one() {
        // Moved unchanged: the blob IDs are equal, so it is a rename.
        let big = |id: &str| TreeEntry { mode: REGULAR, id: id.repeat(40) };
        let mut fixture = Fixture::default();
        fixture.change("old/huge.dat", Some(big("a")), None);
        fixture.change("new/huge.dat", None, Some(big("a")));
        // Moved and changed: nothing says how alike the two are.
        fixture.change("old/other.dat", Some(big("c")), None);
        fixture.change("new/other.dat", None, Some(big("d")));

        let mut blobs = Blobs::default();
        for id in ["a", "c", "d"] {
            blobs.insert_unread(id.repeat(40), MAX_DIFF_BYTES + 1);
        }
        let changes = changes_from_entries(&fixture.entries, &blobs);
        let statuses: Vec<(FileStatus, Option<&str>)> = changes
            .iter()
            .map(|change| (change.status, path(&change.new).or(path(&change.old))))
            .collect();
        assert_eq!(
            statuses,
            [
                (FileStatus::Renamed, Some("new/huge.dat")),
                (FileStatus::Added, Some("new/other.dat")),
                (FileStatus::Deleted, Some("old/other.dat")),
            ]
        );
        assert!(changes.iter().all(|change| change.too_large));
    }

    #[test]
    fn files_are_ordered_by_path() {
        let mut fixture = Fixture::default();
        fixture.add("src/z.rs", b"z\n");
        fixture.delete("src/m.rs", b"m\n");
        fixture.modify("README.md", b"a\n", b"b\n");
        fixture.add("a/b.rs", b"b\n");

        let order: Vec<String> = fixture
            .changes()
            .iter()
            .map(|change| String::from_utf8_lossy(change.sort_path()).into_owned())
            .collect();
        assert_eq!(order, ["README.md", "a/b.rs", "src/m.rs", "src/z.rs"]);
    }

    #[test]
    fn the_protocol_form_marks_text_that_is_not_utf8() {
        let mut fixture = Fixture::default();
        fixture.modify("latin1.txt", b"caf\xe9\n", b"caf\xe9!\nplain\n");

        let file = fixture.changes()[0].to_protocol();
        assert_eq!(file.old_mode.as_deref(), Some("100644"));
        let lines = &file.hunks[0].lines;
        assert_eq!(lines[0].text, "caf\u{fffd}\n");
        assert!(lines[0].lossy);
        let plain = lines.iter().find(|line| line.text == "plain\n").expect("the plain line");
        assert!(!plain.lossy);
        assert_eq!((file.hunks[0].removed, file.hunks[0].added), (1, 2));
    }

    #[test]
    fn hunk_ids_are_unique_within_a_diff() {
        let mut fixture = Fixture::default();
        fixture.modify("a.txt", b"x\n", b"y\n");
        fixture.modify("b.txt", b"x\n", b"y\n");
        fixture.add("c.txt", b"y\n");
        fixture.delete("d.txt", b"x\n");

        let changes = fixture.changes();
        let ids: Vec<&str> =
            changes.iter().flat_map(|change| &change.hunks).map(|hunk| hunk.id.as_str()).collect();
        let unique: HashSet<&str> = ids.iter().copied().collect();
        assert_eq!(unique.len(), ids.len());
    }
}
