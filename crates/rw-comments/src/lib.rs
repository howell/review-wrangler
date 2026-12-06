//! Local comments: a reviewer's remarks on a subject, kept in the repository.
//!
//! In M1 a comment has one anchor: lines of a file on one side of the change,
//! or a chapter of the map. It is delivered by exporting the comments as
//! markdown for the author's agent to read. Comments with several anchors,
//! re-anchoring across revisions and sinks arrive in M2 and M3.
//!
//! A comment is never dropped. When the lines it was written about are no
//! longer that file's lines, it is still listed, and said to be about an
//! earlier revision.
//!
//! See `docs/bible.md`: D-22, D-36, and Specifications → Comments and translation.

pub mod export;

use std::path::PathBuf;

use rw_core::diff::FileChange;
use rw_core::{Error, Git, Result};
use rw_map::rules::{Change, check_anchor};
use rw_map::{GitTrees, Store as MapStore};
use rw_protocol::comment::{Comment, CommentAnchor, CommentState, Comments, PlacedComment};
use rw_protocol::map::{RwMap, UnknownFields};
use rw_protocol::{MapRevision, Subject};
use sha2::{Digest, Sha256};

pub use export::to_markdown;

/// The longest body a comment may have, in bytes.
pub const MAX_BODY_BYTES: usize = 64 * 1024;

/// One subject as comments see it: the revision at hand and its hunks.
#[derive(Debug, Clone, Copy)]
pub struct Commented<'a> {
    pub subject: &'a Subject,
    pub files: &'a [FileChange],
}

/// The comments of one line of work: `.git/rw/comments/<subject>/<id>.json`.
#[derive(Debug, Clone)]
pub struct CommentStore {
    directory: PathBuf,
    /// What holding this line of work's comments is called, and where.
    hold: (PathBuf, String),
}

impl CommentStore {
    /// The comments on the line of work a subject belongs to, which is the
    /// one its brains are kept for: they outlive any one revision of it.
    pub fn open(git: &Git, subject: &Subject) -> Result<Self> {
        let key = rw_brain::subject_key(&rw_brain::subject_of(git, subject)?);
        let state = git.state_dir();
        Ok(Self {
            directory: state.join("comments").join(&key),
            hold: (rw_core::kept::locks_in(&state), format!("comments/{key}")),
        })
    }

    fn path(&self, id: &str) -> PathBuf {
        self.directory.join(format!("{id}.json"))
    }

    /// Every comment, oldest first, each reply after the comment it answers.
    pub fn all(&self) -> Result<Vec<Comment>> {
        let entries = match std::fs::read_dir(&self.directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(Error::Io {
                    context: format!("cannot read {}", self.directory.display()),
                    source: error,
                });
            }
        };
        let mut comments = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|extension| extension != "json") {
                continue;
            }
            // A comment that cannot be read is an error, not a comment that
            // quietly goes missing from the list.
            let text = std::fs::read(&path).map_err(|error| Error::Io {
                context: format!("cannot read {}", path.display()),
                source: error,
            })?;
            comments.push(serde_json::from_slice::<Comment>(&text).map_err(|error| Error::Io {
                context: format!("{} is not a comment RW can read", path.display()),
                source: error.into(),
            })?);
        }
        comments.sort_by(|a, b| (&a.created_at, &a.id).cmp(&(&b.created_at, &b.id)));
        // Threads: each comment with nothing to answer, then its replies in order.
        let (replies, mut threads): (Vec<Comment>, Vec<Comment>) =
            comments.into_iter().partition(|comment| comment.reply_to.is_some());
        for reply in replies {
            let after = threads
                .iter()
                .rposition(|other| {
                    Some(&other.id) == reply.reply_to.as_ref() || other.reply_to == reply.reply_to
                })
                .map_or(threads.len(), |at| at + 1);
            threads.insert(after, reply);
        }
        Ok(threads)
    }

    pub fn get(&self, id: &str) -> Result<Comment> {
        self.all()?.into_iter().find(|comment| comment.id == id).ok_or_else(|| {
            Error::InvalidSubject(format!(
                "there is no comment `{id}` on this subject. `rw comments list` shows them"
            ))
        })
    }

    fn put(&self, comment: &Comment) -> Result<()> {
        let path = self.path(&comment.id);
        let failed = |error| Error::Io {
            context: format!("cannot store {}", path.display()),
            source: error,
        };
        let mut text = serde_json::to_vec_pretty(comment).map_err(|error| failed(error.into()))?;
        text.push(b'\n');
        rw_core::kept::write_whole(&path, &text).map_err(failed)
    }

    /// Holds this line of work's comments while one is read and then
    /// written: an edit and a resolve of one comment at the same moment
    /// would otherwise each write back what it read, and one would be lost.
    /// A new comment's ID is also chosen and then taken under it.
    fn hold(&self) -> Result<rw_core::kept::Held> {
        rw_core::kept::hold(&self.hold.0, &self.hold.1).map_err(|error| Error::Io {
            context: format!("cannot hold {} to change it", self.directory.display()),
            source: error,
        })
    }
}

fn checked_body(body: &str) -> Result<String> {
    let body = body.trim();
    if body.is_empty() {
        return Err(Error::InvalidSubject("the comment is empty".to_owned()));
    }
    if body.len() > MAX_BODY_BYTES {
        return Err(Error::InvalidSubject(format!(
            "the comment is {} bytes, and a comment holds up to {MAX_BODY_BYTES}",
            body.len()
        )));
    }
    Ok(body.to_owned())
}

/// A new comment's ID: `c_` and 16 hex digits, from what it says, who says
/// it and when. Two comments differ in at least one of those.
fn new_id(store: &CommentStore, author: &str, body: &str, now: &str, about: &str) -> String {
    let mut round = 0u32;
    loop {
        let mut hash = Sha256::new();
        for part in [author, body, now, about] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part.as_bytes());
        }
        hash.update(round.to_be_bytes());
        let digest = hash.finalize();
        let id = format!(
            "c_{}",
            digest[..8].iter().map(|byte| format!("{byte:02x}")).collect::<String>()
        );
        if !store.path(&id).exists() {
            return id;
        }
        round += 1;
    }
}

/// The map RW shows for the subject, with its revision, for anchors to chapters.
fn shown_map(git: &Git, commented: &Commented<'_>) -> Result<(RwMap, MapRevision)> {
    let change = Change { subject: commented.subject, files: commented.files };
    let shown = rw_map::view::canonical(&MapStore::open(git), &change)?;
    Ok((shown.map, shown.revision))
}

fn has_node(map: &RwMap, id: &str) -> bool {
    map.root
        .children
        .iter()
        .flat_map(|chapter| std::iter::once(chapter).chain(&chapter.children))
        .any(|node| node.id == id)
}

fn has_snippet(map: &RwMap, id: &str) -> bool {
    use rw_protocol::map::BodyItem;
    std::iter::once(&map.root)
        .chain(
            map.root
                .children
                .iter()
                .flat_map(|chapter| std::iter::once(chapter).chain(&chapter.children)),
        )
        .flat_map(|node| &node.body)
        .any(|item| matches!(item, BodyItem::Snippet(snippet) if snippet.id == id))
}

/// Writes a comment about lines of code, a chapter or a snippet. The anchor
/// must hold in the revision at hand: a comment starts out about something
/// that is there.
pub fn create(
    git: &Git,
    commented: &Commented<'_>,
    author: &str,
    body: &str,
    anchor: CommentAnchor,
    now: &str,
) -> Result<Comment> {
    let body = checked_body(body)?;
    let store = CommentStore::open(git, commented.subject)?;
    let subject = commented.subject;
    let (anchor, about) = match anchor {
        CommentAnchor::Code(anchor) => {
            let mut trees = GitTrees::new(git, &subject.base.tree, &subject.head.tree);
            if let Some(problem) = check_anchor(&anchor, "", &mut trees)? {
                let fix = problem.fix.map(|fix| format!(" {fix}")).unwrap_or_default();
                return Err(Error::InvalidSubject(format!(
                    "the comment's anchor does not hold: {}.{fix}",
                    problem.message
                )));
            }
            let about = format!("{}:{}-{}", anchor.file, anchor.range.0, anchor.range.1);
            (CommentAnchor::Code(anchor), about)
        }
        CommentAnchor::Node { node, unknown, .. } => {
            let (map, revision) = shown_map(git, commented)?;
            if !has_node(&map, &node) {
                return Err(Error::InvalidSubject(format!(
                    "the map of this subject has no chapter with the id `{node}`"
                )));
            }
            let about = format!("node {node}");
            // The revision it was written against, whatever the caller sent.
            (CommentAnchor::Node { node, map: Some(revision), unknown }, about)
        }
        CommentAnchor::Snippet { snippet, unknown } => {
            let (map, _) = shown_map(git, commented)?;
            if !has_snippet(&map, &snippet) {
                return Err(Error::InvalidSubject(format!(
                    "the map of this subject has no snippet with the id `{snippet}`"
                )));
            }
            let about = format!("snippet {snippet}");
            (CommentAnchor::Snippet { snippet, unknown }, about)
        }
    };
    let _held = store.hold()?;
    let comment = Comment {
        id: new_id(&store, author, &body, now, &about),
        author: author.to_owned(),
        body,
        anchors: vec![anchor],
        reply_to: None,
        state: CommentState::Pending,
        resolved_by: None,
        forge: None,
        created_at: now.to_owned(),
        unknown: UnknownFields::new(),
    };
    store.put(&comment)?;
    Ok(comment)
}

/// Answers a comment. The reply is about what that comment is about, and a
/// reply to a reply joins the same thread.
pub fn reply(
    git: &Git,
    subject: &Subject,
    author: &str,
    to: &str,
    body: &str,
    now: &str,
) -> Result<Comment> {
    let body = checked_body(body)?;
    let store = CommentStore::open(git, subject)?;
    let _held = store.hold()?;
    let parent = store.get(to)?;
    let thread = parent.reply_to.unwrap_or(parent.id);
    let comment = Comment {
        id: new_id(&store, author, &body, now, &thread),
        author: author.to_owned(),
        body,
        anchors: Vec::new(),
        reply_to: Some(thread),
        state: CommentState::Pending,
        resolved_by: None,
        forge: None,
        created_at: now.to_owned(),
        unknown: UnknownFields::new(),
    };
    store.put(&comment)?;
    Ok(comment)
}

/// Replaces a comment's body.
pub fn update(git: &Git, subject: &Subject, id: &str, body: &str) -> Result<Comment> {
    let body = checked_body(body)?;
    let store = CommentStore::open(git, subject)?;
    let _held = store.hold()?;
    let mut comment = store.get(id)?;
    comment.body = body;
    store.put(&comment)?;
    Ok(comment)
}

/// Marks a comment as answered, or opens it again.
pub fn resolve(git: &Git, subject: &Subject, id: &str, resolved: bool) -> Result<Comment> {
    let store = CommentStore::open(git, subject)?;
    let _held = store.hold()?;
    let mut comment = store.get(id)?;
    comment.state = if resolved { CommentState::Resolved } else { CommentState::Pending };
    if !resolved {
        comment.resolved_by = None;
    }
    store.put(&comment)?;
    Ok(comment)
}

/// The comments on a subject, each with whether what it is about is still
/// there in the revision at hand.
pub fn list(git: &Git, commented: &Commented<'_>) -> Result<Comments> {
    let subject = commented.subject;
    let comments = CommentStore::open(git, subject)?.all()?;
    let mut trees = GitTrees::new(git, &subject.base.tree, &subject.head.tree);
    // The map is looked up only if a comment is about a chapter or a snippet.
    let mut map: Option<RwMap> = None;
    let mut placed_by_id: Vec<(String, bool)> = Vec::new();
    for comment in &comments {
        let placed = match comment.anchors.first() {
            Some(CommentAnchor::Code(anchor)) => check_anchor(anchor, "", &mut trees)?.is_none(),
            Some(CommentAnchor::Node { node, .. }) => {
                if map.is_none() {
                    map = Some(shown_map(git, commented)?.0);
                }
                map.as_ref().is_some_and(|map| has_node(map, node))
            }
            Some(CommentAnchor::Snippet { snippet, .. }) => {
                if map.is_none() {
                    map = Some(shown_map(git, commented)?.0);
                }
                map.as_ref().is_some_and(|map| has_snippet(map, snippet))
            }
            // A reply is where the comment it answers is.
            None => comment
                .reply_to
                .as_ref()
                .and_then(|to| placed_by_id.iter().find(|(id, _)| id == to))
                .is_some_and(|(_, placed)| *placed),
        };
        placed_by_id.push((comment.id.clone(), placed));
    }
    let comments = comments
        .into_iter()
        .zip(placed_by_id)
        .map(|(comment, (_, placed))| PlacedComment { comment, placed })
        .collect();
    Ok(Comments { subject: subject.clone(), comments })
}
