//! `rw comments`: write, read and export comments on a subject.
//!
//! See `docs/bible.md`: D-22, D-23, D-29, and Specifications → Comments and
//! translation. In M1 a comment has one anchor, and reaches the author's
//! agent as markdown: `rw comments export --format md`.

use std::io::{Read, Write};
use std::path::Path;

use rw_comments::Commented;
use rw_core::config::Layer;
use rw_core::diff::{FileChange, diff_trees};
use rw_core::log::Log;
use rw_map::GitTrees;
use rw_protocol::comment::{Comment, CommentAnchor, CommentState, PlacedComment};
use rw_protocol::map::{Side, UnknownFields};
use serde_json::json;

use crate::cli::{
    CiteSide, CommentAddArgs, CommentExportArgs, CommentListArgs, CommentResolveArgs,
    CommentTextArgs, CommentsCommand, SubjectArgs,
};
use crate::context::{self, Resolved};
use crate::error::{Error, Result};
use crate::render::visible;

pub fn run(directory: Option<&Path>, command: &CommentsCommand) -> Result<()> {
    match command {
        CommentsCommand::List(args) => list(directory, args),
        CommentsCommand::Add(args) => add(directory, args),
        CommentsCommand::Reply(args) => text(directory, args, true),
        CommentsCommand::Edit(args) => text(directory, args, false),
        CommentsCommand::Resolve(args) => resolve(directory, args),
        CommentsCommand::Export(args) => export(directory, args),
    }
}

/// A subject that can have comments, with its hunks and who is commenting.
struct Commenting {
    resolved: Resolved,
    files: Vec<FileChange>,
    author: String,
}

impl Commenting {
    fn commented(&self) -> Commented<'_> {
        Commented { subject: &self.resolved.subject, files: &self.files }
    }

    fn log(&self, event: &str, comment: &Comment) {
        let about = match comment.anchors.first() {
            Some(CommentAnchor::Code(_)) => "code",
            Some(CommentAnchor::Node { .. }) => "chapter",
            Some(CommentAnchor::Snippet { .. }) => "snippet",
            None => "reply",
        };
        // What happened, never what was said.
        let recorded = Log::new(&self.resolved.git, self.resolved.config.log).record(
            event,
            json!({ "subject": &self.resolved.subject, "comment": &comment.id, "about": about }),
        );
        if let Err(error) = recorded {
            eprintln!("rw: note: this was not logged: {error}");
        }
    }
}

fn commenting(directory: Option<&Path>, subject: &SubjectArgs) -> Result<Commenting> {
    let resolved = context::resolve(directory, subject, Layer::default())?;
    rw_map::require_fixed_head(&resolved.subject)?;
    let files =
        diff_trees(&resolved.git, &resolved.subject.base.tree, &resolved.subject.head.tree)?;
    let author = rw_brain::reviewer_name(&resolved.git, resolved.config.reviewer.as_deref())?;
    Ok(Commenting { resolved, files, author })
}

/// A comment's body from the command line: the text, or standard input for `-`.
fn body_of(given: &str) -> Result<String> {
    if given != "-" {
        return Ok(given.to_owned());
    }
    let mut text = String::new();
    std::io::stdin().lock().read_to_string(&mut text)?;
    Ok(text)
}

fn print_one(comment: &Comment, json: bool, what: &str) -> Result<()> {
    let mut out = std::io::stdout().lock();
    if json {
        serde_json::to_writer_pretty(&mut out, comment)?;
        out.write_all(b"\n")?;
    } else {
        // The ID alone goes to stdout, so that a script can use it.
        writeln!(out, "{}", comment.id)?;
        eprintln!("rw: {what} comment {}", comment.id);
    }
    out.flush()?;
    Ok(())
}

fn add(directory: Option<&Path>, args: &CommentAddArgs) -> Result<()> {
    let body = body_of(&args.body)?;
    let commenting = commenting(directory, &args.subject)?;
    let subject = &commenting.resolved.subject;
    let anchor = match (&args.at, &args.chapter) {
        (Some(at), None) => {
            let (file, first, last) = crate::map::parse_citation(at)?;
            let side = match args.side {
                CiteSide::Base => Side::Base,
                CiteSide::Head => Side::Head,
            };
            let mut trees =
                GitTrees::new(&commenting.resolved.git, &subject.base.tree, &subject.head.tree);
            match rw_map::cite(&mut trees, side, &file, first, last)? {
                Ok(anchor) => CommentAnchor::Code(anchor),
                Err(fault) => {
                    return Err(Error::Message(crate::map::cannot_cite(
                        &file, side, first, last, &fault,
                    )));
                }
            }
        }
        (None, Some(chapter)) => {
            CommentAnchor::Node { node: chapter.clone(), map: None, unknown: UnknownFields::new() }
        }
        _ => {
            return Err(Error::Message(
                "say what the comment is about: --at <file>:<lines>, or --chapter <id>".to_owned(),
            ));
        }
    };
    let comment = rw_comments::create(
        &commenting.resolved.git,
        &commenting.commented(),
        &commenting.author,
        &body,
        anchor,
        &rw_core::time::now_to_the_millisecond(),
    )?;
    commenting.log("comment.add", &comment);
    print_one(&comment, args.json, "added")
}

/// `rw comments reply` and `rw comments edit`.
fn text(directory: Option<&Path>, args: &CommentTextArgs, reply: bool) -> Result<()> {
    let body = body_of(&args.body)?;
    let commenting = commenting(directory, &args.subject)?;
    let (git, subject) = (&commenting.resolved.git, &commenting.resolved.subject);
    let comment = if reply {
        let now = rw_core::time::now_to_the_millisecond();
        rw_comments::reply(git, subject, &commenting.author, &args.id, &body, &now)?
    } else {
        rw_comments::update(git, subject, &args.id, &body)?
    };
    commenting.log(if reply { "comment.reply" } else { "comment.edit" }, &comment);
    print_one(&comment, args.json, if reply { "added" } else { "changed" })
}

fn resolve(directory: Option<&Path>, args: &CommentResolveArgs) -> Result<()> {
    let commenting = commenting(directory, &args.subject)?;
    let comment = rw_comments::resolve(
        &commenting.resolved.git,
        &commenting.resolved.subject,
        &args.id,
        !args.reopen,
    )?;
    commenting.log(if args.reopen { "comment.reopen" } else { "comment.resolve" }, &comment);
    print_one(&comment, args.json, if args.reopen { "reopened" } else { "resolved" })
}

fn about(comment: &Comment) -> String {
    match comment.anchors.first() {
        Some(CommentAnchor::Code(anchor)) => {
            let (first, last) = anchor.range;
            let lines = if first == last { first.to_string() } else { format!("{first}-{last}") };
            let side = match anchor.side {
                Side::Base => "base",
                Side::Head => "head",
            };
            format!("{}:{lines} at {side}", visible(&anchor.file))
        }
        Some(CommentAnchor::Node { node, .. }) => format!("chapter {}", visible(node)),
        Some(CommentAnchor::Snippet { snippet, .. }) => format!("snippet {}", visible(snippet)),
        None => "a reply".to_owned(),
    }
}

fn list(directory: Option<&Path>, args: &CommentListArgs) -> Result<()> {
    let commenting = commenting(directory, &args.subject)?;
    let mut comments = rw_comments::list(&commenting.resolved.git, &commenting.commented())?;
    if !args.all {
        // A resolved comment goes, and its replies with it.
        let resolved: Vec<String> = comments
            .comments
            .iter()
            .filter(|placed| placed.comment.state == CommentState::Resolved)
            .map(|placed| placed.comment.id.clone())
            .collect();
        comments.comments.retain(|placed| {
            !resolved.contains(&placed.comment.id)
                && placed.comment.reply_to.as_ref().is_none_or(|to| !resolved.contains(to))
        });
    }
    let mut out = std::io::stdout().lock();
    if args.json {
        serde_json::to_writer_pretty(&mut out, &comments)?;
        out.write_all(b"\n")?;
    } else if comments.comments.is_empty() {
        eprintln!(
            "rw: no {}comments on {}",
            if args.all { "" } else { "open " },
            context::describe(&commenting.resolved.subject)
        );
    } else {
        for PlacedComment { comment, placed } in &comments.comments {
            let indent = if comment.reply_to.is_some() { "    " } else { "" };
            let mut facts =
                vec![format!("by {}", visible(&comment.author)), visible(&comment.created_at)];
            if comment.state == CommentState::Resolved {
                facts.push("resolved".to_owned());
            }
            if !placed {
                facts.push("about an earlier revision".to_owned());
            }
            writeln!(out, "{indent}{}  {}  {}", comment.id, about(comment), facts.join(", "))?;
            for line in comment.body.lines() {
                writeln!(out, "{indent}    {}", visible(line))?;
            }
        }
    }
    out.flush()?;
    Ok(())
}

fn export(directory: Option<&Path>, args: &CommentExportArgs) -> Result<()> {
    let commenting = commenting(directory, &args.subject)?;
    let comments = rw_comments::list(&commenting.resolved.git, &commenting.commented())?;
    let text = rw_comments::to_markdown(
        &comments,
        &context::describe(&commenting.resolved.subject),
        args.all,
    );
    let mut out = std::io::stdout().lock();
    out.write_all(text.as_bytes())?;
    out.flush()?;
    Ok(())
}
