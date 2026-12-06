//! The maps RW holds for a repository, as revisions.
//!
//! Each change, a pair of base and head trees, has one directory under
//! `.git/rw/maps/`, and each revision of its map is one file there, named by
//! its revision ID and holding the map as it was handed to RW (D-09, D-18).
//! Nothing is ever edited in place or removed: a new revision is a new file.
//!
//! See `docs/bible.md`: D-17, D-18, and Specifications → Map format v0
//! ("Revisions") and Storage.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rw_core::{Error, Git, Result};
use rw_protocol::map::{MapAuthor, RwMap};
use rw_protocol::{MapProblem, MapRevision};
use serde_json::Value;

use crate::canonical::revision_of;
use crate::check::{Held, Tip};
use crate::parse::parse;
use crate::rules::Change;
use crate::starting::starting_map;

/// One revision RW holds.
#[derive(Debug, Clone)]
pub struct Stored {
    pub revision: MapRevision,
    pub map: RwMap,
    pub document: Value,
    /// The file's bytes: the map as it was handed over.
    pub text: Vec<u8>,
}

impl Stored {
    /// Whether a person or an agent wrote any of it. RW's starting map is the
    /// one kind of revision nobody wrote.
    pub fn is_written(&self) -> bool {
        is_written(&self.map)
    }
}

/// Whether a person or an agent is among a map's authors.
pub fn is_written(map: &RwMap) -> bool {
    map.provenance.authors.iter().any(|author| !matches!(author, MapAuthor::Rw { .. }))
}

/// The maps of one repository.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
    locks: PathBuf,
}

impl Store {
    /// The store of a repository: `.git/rw/maps/`, shared by its working trees.
    pub fn open(git: &Git) -> Self {
        Self::at(git.state_dir().join("maps"))
    }

    /// A store kept in a directory of the caller's choosing.
    /// A store at any directory, laid out as `.git/rw/maps` is: its locks
    /// are beside it, in `tmp/locks`.
    pub fn at(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let locks = rw_core::kept::locks_in(root.parent().unwrap_or(&root));
        Self { root, locks }
    }

    fn directory(&self, base_tree: &str, head_tree: &str) -> PathBuf {
        self.root.join(format!("{base_tree}-{head_tree}"))
    }

    /// Every revision held for one change, in no particular order.
    ///
    /// A file is a revision only if it is what its place says: a map that
    /// reads, written for these two trees, whose ID is its file name. Anything
    /// else, such as a file edited in place, is not a revision and is skipped.
    pub fn of_change(&self, base_tree: &str, head_tree: &str) -> Result<Vec<Stored>> {
        let directory = self.directory(base_tree, head_tree);
        let entries = match std::fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(Error::Io {
                    context: format!("cannot read {}", directory.display()),
                    source: error,
                });
            }
        };
        let mut revisions = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            let Some(id) = name.strip_suffix(".json").and_then(|id| MapRevision::new(id).ok())
            else {
                continue;
            };
            if let Some(stored) = read_revision(&path, &id)
                && stored.map.subject.base_tree == base_tree
                && stored.map.subject.head_tree == head_tree
            {
                revisions.push(stored);
            }
        }
        revisions.sort_by(|a, b| a.revision.cmp(&b.revision));
        Ok(revisions)
    }

    /// A revision by its ID, whichever change it is for.
    pub fn find(&self, revision: &MapRevision) -> Result<Option<Stored>> {
        let Ok(changes) = std::fs::read_dir(&self.root) else { return Ok(None) };
        for change in changes.flatten() {
            let path = change.path().join(format!("{revision}.json"));
            if let Some(stored) = read_revision(&path, revision) {
                return Ok(Some(stored));
            }
        }
        Ok(None)
    }

    /// Keeps a map as a revision of a change. Returns false when RW already
    /// held it, in which case the file is left as it was.
    pub fn put(
        &self,
        base_tree: &str,
        head_tree: &str,
        revision: &MapRevision,
        text: &[u8],
    ) -> Result<bool> {
        let directory = self.directory(base_tree, head_tree);
        let path = directory.join(format!("{revision}.json"));
        if read_revision(&path, revision).is_some() {
            return Ok(false);
        }
        let failed = |error| Error::Io {
            context: format!("cannot store the map at {}", path.display()),
            source: error,
        };
        // Written beside its place and then moved there, so that a reader
        // never finds half a map.
        rw_core::kept::write_whole(&path, text).map_err(failed)?;
        Ok(true)
    }

    /// The starting map of a change, kept so that it has one revision ID
    /// however often it is asked for.
    ///
    /// A starting map carries the time it was made, so computing it twice
    /// gives two IDs. RW therefore keeps the first and hands that back for as
    /// long as it would compute the same map.
    pub fn starting(&self, change: &Change<'_>) -> Result<Stored> {
        let subject = change.subject;
        let fresh = starting_map(change, &rw_core::time::now());
        let same_but_for_the_time = |held: &Stored| {
            let mut held = held.map.clone();
            held.provenance.created_at.clone_from(&fresh.provenance.created_at);
            held == fresh
        };
        if let Some(held) = self
            .of_change(&subject.base.tree, &subject.head.tree)?
            .into_iter()
            .find(same_but_for_the_time)
        {
            return Ok(held);
        }
        let mut text = serde_json::to_vec_pretty(&fresh).map_err(|error| Error::Io {
            context: "cannot write the starting map".to_owned(),
            source: error.into(),
        })?;
        text.push(b'\n');
        let document: Value = serde_json::from_slice(&text).expect("what was just written is JSON");
        let revision = revision_of(&document);
        self.put(&subject.base.tree, &subject.head.tree, &revision, &text)?;
        Ok(Stored { revision, map: fresh, document, text })
    }

    /// Holds a change's revisions while a draft is checked against them and
    /// then stored. Two drafts that name the same revision at the same moment
    /// would otherwise both pass rule 8, and both be told they are now the map.
    pub fn hold(&self, change: &Change<'_>) -> Result<rw_core::kept::Held> {
        let directory = self.directory(&change.subject.base.tree, &change.subject.head.tree);
        let name = format!("maps/{}-{}", change.subject.base.tree, change.subject.head.tree);
        rw_core::kept::hold(&self.locks, &name).map_err(|error| Error::Io {
            context: format!("cannot hold {} to store a map in it", directory.display()),
            source: error,
        })
    }

    /// The revisions of one change, as checking a draft needs them.
    pub fn held_for<'a>(&'a self, change: &Change<'_>) -> Result<HeldInStore<'a>> {
        let revisions = self.of_change(&change.subject.base.tree, &change.subject.head.tree)?;
        Ok(HeldInStore { store: self, revisions })
    }
}

fn read_revision(path: &Path, id: &MapRevision) -> Option<Stored> {
    let text = std::fs::read(path).ok()?;
    let parsed = parse(&text).ok()?;
    (revision_of(&parsed.document) == *id).then(|| Stored {
        revision: id.clone(),
        map: parsed.map,
        document: parsed.document,
        text,
    })
}

/// The canonical map of a change when a person or an agent has written one:
/// the written revision that no other written revision replaces.
///
/// `rw map draft` accepts a revision only if it replaces the one before, so a
/// change has one such revision. If files were copied in by hand and there
/// are several, the one with the longest history wins, then the smallest ID,
/// so that every machine with the same files picks the same one.
pub fn written_tip(revisions: &[Stored]) -> Option<&Stored> {
    let written: Vec<&Stored> = revisions.iter().filter(|held| held.is_written()).collect();
    let replaced: HashSet<&MapRevision> =
        written.iter().filter_map(|held| held.map.provenance.replaces.as_ref()).collect();
    written
        .iter()
        .filter(|held| !replaced.contains(&held.revision))
        .max_by(|a, b| {
            history(a, revisions)
                .len()
                .cmp(&history(b, revisions).len())
                .then_with(|| b.revision.cmp(&a.revision))
        })
        .copied()
}

/// A revision and the ones before it, newest first, for as far back as RW
/// holds them for this change.
pub fn history<'a>(from: &'a Stored, revisions: &'a [Stored]) -> Vec<&'a Stored> {
    let mut chain = vec![from];
    let mut seen: HashSet<&MapRevision> = HashSet::from([&from.revision]);
    let mut current = from;
    while let Some(earlier) = current
        .map
        .provenance
        .replaces
        .as_ref()
        .and_then(|id| revisions.iter().find(|held| held.revision == *id))
    {
        // A chain that loops is not a history; stop where it closes.
        if !seen.insert(&earlier.revision) {
            break;
        }
        chain.push(earlier);
        current = earlier;
    }
    chain
}

/// The revisions of one change, with the rest of the store behind them.
#[derive(Debug)]
pub struct HeldInStore<'a> {
    store: &'a Store,
    pub revisions: Vec<Stored>,
}

impl Held for HeldInStore<'_> {
    fn authors_of(&self, revision: &MapRevision) -> Result<Option<Vec<MapAuthor>>> {
        if let Some(held) = self.revisions.iter().find(|held| held.revision == *revision) {
            return Ok(Some(held.map.provenance.authors.clone()));
        }
        // A draft refreshed after a push names the map of an earlier head.
        Ok(self.store.find(revision)?.map(|held| held.map.provenance.authors))
    }

    fn written_tip(&self) -> Result<Option<Tip>> {
        Ok(written_tip(&self.revisions).map(|tip| Tip {
            revision: tip.revision.clone(),
            authors: tip.map.provenance.authors.clone(),
        }))
    }
}

/// The rule for replacing a map (rule 8): once a person or an agent has
/// written a map for a change, a new revision names the canonical one in
/// `provenance.replaces`. Returns the problem with a draft, if there is one.
///
/// Two edits then cannot silently overwrite each other, and a map made again
/// from scratch cannot take the place of one that was corrected by hand.
/// RW's own starting map is the exception: a first draft replaces it without
/// naming it.
pub fn replaces_problem(
    revision: &MapRevision,
    replaces: Option<&MapRevision>,
    tip: Option<&Tip>,
) -> Option<MapProblem> {
    let tip = tip?;
    // Handing over the canonical map again changes nothing.
    if *revision == tip.revision || replaces == Some(&tip.revision) {
        return None;
    }
    let by = describe_authors(&tip.authors);
    let start = format!(
        "Start from that map, which `rw map show --json` prints, and set `provenance.replaces` to \"{}\".",
        tip.revision
    );
    Some(match replaces {
        None => MapProblem {
            rule: 8,
            code: "replaces-nothing".to_owned(),
            at: "/provenance".to_owned(),
            message: format!(
                "this change already has a map, revision {} by {by}, and this draft does not say it replaces it",
                tip.revision
            ),
            fix: Some(start),
        },
        Some(other) => MapProblem {
            rule: 8,
            code: "replaces-out-of-date".to_owned(),
            at: "/provenance/replaces".to_owned(),
            message: format!(
                "this draft replaces {other}, and the map of this change is now revision {} by {by}",
                tip.revision
            ),
            fix: Some(start),
        },
    })
}

/// A map's authors in words, such as `claude-code (model-x), Ada`.
pub fn describe_authors(authors: &[MapAuthor]) -> String {
    let described: Vec<String> = authors
        .iter()
        .map(|author| match author {
            MapAuthor::Person { name, .. } => name.clone(),
            MapAuthor::Agent { model, name: Some(name), .. } => format!("{name} ({model})"),
            MapAuthor::Agent { model, name: None, .. } => format!("an agent ({model})"),
            MapAuthor::Rw { model: Some(model), .. } => format!("RW ({model})"),
            MapAuthor::Rw { model: None, .. } => "RW".to_owned(),
        })
        .collect();
    if described.is_empty() { "nobody".to_owned() } else { described.join(", ") }
}
