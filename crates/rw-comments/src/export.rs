//! Comments as markdown, for pasting into the author's agent
//! (`rw comments export --format md`; D-23 calls this the M1 stopgap).
//!
//! The output is read by an agent and by a person. Each comment says exactly
//! what it is about: the file, the lines, the side, and the lines' own text,
//! so that the reader does not have to guess which code is meant.

use rw_protocol::comment::{CommentAnchor, CommentState, Comments, PlacedComment};
use rw_protocol::map::Side;

/// The longest run of backticks in a text, so that a fence can be longer.
fn fence_for(text: &str) -> String {
    let longest = text.split(|character| character != '`').map(str::len).max().unwrap_or(0);
    "`".repeat(longest.max(2) + 1)
}

/// The comments as markdown. Resolved comments are left out unless asked for.
/// `describe` is the subject in words.
pub fn to_markdown(comments: &Comments, describe: &str, include_resolved: bool) -> String {
    let threads: Vec<&PlacedComment> = comments
        .comments
        .iter()
        .filter(|placed| placed.comment.reply_to.is_none())
        .filter(|placed| include_resolved || placed.comment.state != CommentState::Resolved)
        .collect();
    let mut out = format!("# Review comments on {describe}\n\n");
    if threads.is_empty() {
        out.push_str("There are no open comments.\n");
        return out;
    }
    out.push_str(&format!(
        "{} to answer. Each says what it is about; the quoted lines are the code as it was when the comment was written.\n",
        if threads.len() == 1 { "One comment".to_owned() } else { format!("{} comments", threads.len()) }
    ));
    for (index, placed) in threads.iter().enumerate() {
        let comment = &placed.comment;
        let about = match comment.anchors.first() {
            Some(CommentAnchor::Code(anchor)) => {
                let (first, last) = anchor.range;
                let lines = if first == last {
                    format!("line {first}")
                } else {
                    format!("lines {first} to {last}")
                };
                let side = match anchor.side {
                    Side::Base => "before the change",
                    Side::Head => "after the change",
                };
                format!("`{}`, {lines}, {side}", anchor.file)
            }
            Some(CommentAnchor::Node { node, .. }) => format!("the chapter `{node}` of the map"),
            Some(CommentAnchor::Snippet { snippet, .. }) => {
                format!("the snippet `{snippet}` of the map")
            }
            None => "the change".to_owned(),
        };
        out.push_str(&format!("\n## {}. On {about}\n\n", index + 1));
        let mut notes = Vec::new();
        if comment.state == CommentState::Resolved {
            notes.push("Resolved.");
        }
        if !placed.placed {
            notes.push("This was written about an earlier revision: the code or the map has changed there since.");
        }
        if !notes.is_empty() {
            out.push_str(&format!("{}\n\n", notes.join(" ")));
        }
        if let Some(CommentAnchor::Code(anchor)) = comment.anchors.first() {
            let fence = fence_for(&anchor.quote);
            out.push_str(&format!("{fence}\n{}\n{fence}\n\n", anchor.quote));
        }
        out.push_str(&format!("**{}:** {}\n", comment.author, comment.body));
        for reply in comments
            .comments
            .iter()
            .filter(|other| other.comment.reply_to.as_ref() == Some(&comment.id))
        {
            out.push_str(&format!(
                "\n**{}** replied: {}\n",
                reply.comment.author, reply.comment.body
            ));
        }
        out.push_str(&format!("\n(comment `{}`)\n", comment.id));
    }
    out
}
