//! The rules that make a map valid for a subject, after it has been read.
//!
//! Rule 1, that the map matches the format, is `parse`. This module checks
//! rules 2 to 7 as the Bible lists them (Specifications → Map format v0), and
//! each problem it reports names its rule by that number. The rules are the
//! same whoever wrote the map (D-35).

use std::collections::{HashMap, HashSet};

use rw_core::Result;
use rw_core::diff::{FileChange, Hunk};
use rw_protocol::map::{
    Anchor, BodyItem, ClaimStatus, MAX_LEVEL, MapAuthor, MapNode, RwMap, Side, Snippet,
    SnippetAnchor, Trust,
};
use rw_protocol::{HunkId, MapCoverage, MapProblem, MapRevision, MapWarning, Subject};

use crate::trees::{Fault, Trees, locate, quote_matches, short_quote_of};

/// Titles longer than this draw a warning.
pub const TITLE_GUIDE_CHARS: usize = 80;
/// A chapter at `SHORT_FROM_LEVEL` or deeper with more words of prose than this draws a warning.
pub const DEEP_CHAPTER_GUIDE_WORDS: usize = 120;
/// The level from which a chapter is asked to be short: the deeper a chapter,
/// the less it has to say that the chapters above it have not.
pub const SHORT_FROM_LEVEL: u8 = 2;
/// A map with a chapter deeper than this draws a warning. Two levels of
/// chapters is the usual depth, and every level is one more page to read (D-19).
pub const DEPTH_GUIDE_LEVEL: u8 = 3;

/// A subject as RW resolved it, with the hunks RW computed for it. A map is
/// checked against this and never against a base its author names (D-15).
#[derive(Debug, Clone, Copy)]
pub struct Change<'a> {
    pub subject: &'a Subject,
    pub files: &'a [FileChange],
}

/// What a map replaces, as far as the rule about naming RW as an author needs.
#[derive(Debug, Clone, PartialEq)]
pub enum Replaced {
    /// The authors of the map it replaces: the revision it names or, when it
    /// names none, the starting map.
    Authors(Vec<MapAuthor>),
    /// It names a revision RW does not hold.
    NotHeld(MapRevision),
}

/// What checking a map found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Findings {
    pub problems: Vec<MapProblem>,
    pub warnings: Vec<MapWarning>,
    /// Absent when the map was written for another change.
    pub coverage: Option<MapCoverage>,
}

/// Checks rules 2 to 7.
pub fn check(
    map: &RwMap,
    change: &Change<'_>,
    replaced: &Replaced,
    trees: &mut dyn Trees,
) -> Result<Findings> {
    let mut findings = Findings::default();
    let nodes = walk(&map.root);

    // A map written for other trees is a map of another change. Its hunk IDs
    // and blob IDs would nearly all be wrong, and listing each would bury the
    // one thing that is.
    let same_change = map.subject.base_tree == change.subject.base.tree
        && map.subject.head_tree == change.subject.head.tree;
    if same_change {
        findings.coverage = Some(ledger(map, &nodes, change, &mut findings.problems));
        citations(&nodes, trees, &mut findings.problems)?;
    } else {
        findings.problems.push(problem(
            2,
            "other-change",
            "/subject",
            format!(
                "this map is for another change. It names base tree {} and head tree {}; the subject RW resolved has base tree {} and head tree {}",
                map.subject.base_tree,
                map.subject.head_tree,
                change.subject.base.tree,
                change.subject.head.tree
            ),
            "A map is checked against the subject RW resolves, never against a base its author names. Check the map against the subject it was written for, or start a map of this one with `rw map init`.",
        ));
    }
    markers(&nodes, &mut findings.problems);
    shape(&nodes, &mut findings.problems);
    snippets_and_claims(map, &nodes, change, &mut findings.problems);
    authors(map, replaced, &mut findings.problems);
    guidance(&nodes, &mut findings.warnings);
    depth_guidance(&nodes, &mut findings.warnings);

    findings.problems.sort_by_key(|problem| problem.rule);
    Ok(findings)
}

/// One node of a map, with where it is.
struct Visit<'a> {
    node: &'a MapNode,
    /// A JSON Pointer to the node.
    at: String,
    /// The level of the node above it. `None` for the root.
    parent_level: Option<u8>,
}

impl Visit<'_> {
    fn is_root(&self) -> bool {
        self.parent_level.is_none()
    }

    fn is_leaf(&self) -> bool {
        self.node.children.is_empty()
    }
}

/// Every node, parents before children.
fn walk(root: &MapNode) -> Vec<Visit<'_>> {
    fn visit<'a>(
        node: &'a MapNode,
        at: String,
        parent_level: Option<u8>,
        out: &mut Vec<Visit<'a>>,
    ) {
        out.push(Visit { node, at: at.clone(), parent_level });
        for (index, child) in node.children.iter().enumerate() {
            visit(child, format!("{at}/children/{index}"), Some(node.level), out);
        }
    }
    let mut out = Vec::new();
    visit(root, "/root".to_owned(), None, &mut out);
    out
}

fn problem(
    rule: u8,
    code: &str,
    at: impl Into<String>,
    message: impl Into<String>,
    fix: impl Into<String>,
) -> MapProblem {
    let fix = fix.into();
    MapProblem {
        rule,
        code: code.to_owned(),
        at: at.into(),
        message: message.into(),
        fix: (!fix.is_empty()).then_some(fix),
    }
}

/// Rule 2: every hunk of the subject is in exactly one leaf's `covers` or in
/// `unmapped`, and the map names no hunk the subject does not have.
fn ledger(
    map: &RwMap,
    nodes: &[Visit<'_>],
    change: &Change<'_>,
    problems: &mut Vec<MapProblem>,
) -> MapCoverage {
    let hunks: HashMap<&HunkId, (&FileChange, &Hunk)> = change
        .files
        .iter()
        .flat_map(|file| file.hunks.iter().map(move |hunk| (&hunk.id, (file, hunk))))
        .collect();
    let unknown = |id: &HunkId, at: String| {
        problem(
            2,
            "unknown-hunk",
            at,
            format!("`{id}` is not a hunk of this subject"),
            "`rw hunks` lists the subject's hunks with their IDs. A hunk's ID changes when its lines do, so a map written before the last edit to the code names hunks that are gone.",
        )
    };

    // Where each hunk was first accounted for.
    let mut placed: HashMap<&HunkId, String> = HashMap::new();
    let mut place = |id: &'_ HunkId, at: String, problems: &mut Vec<MapProblem>| -> bool {
        let Some((known, _)) = hunks.get_key_value(id) else {
            problems.push(unknown(id, at));
            return false;
        };
        if let Some(first) = placed.get(known) {
            problems.push(problem(
                2,
                "hunk-placed-twice",
                at,
                format!("`{id}` is already accounted for at {first}"),
                "A hunk belongs to exactly one chapter, or to `unmapped`. To mention it elsewhere, list it under `seeAlso`, which does not count as coverage.",
            ));
            return false;
        }
        placed.insert(known, at);
        true
    };

    let mut covered = 0;
    for visit in nodes {
        // Hunks on a node that may not cover any are still counted as placed,
        // so that the one mistake is not also reported as missing hunks.
        for (index, id) in visit.node.covers.iter().enumerate() {
            if place(id, format!("{}/covers/{index}", visit.at), problems) {
                covered += 1;
            }
        }
        for (index, id) in visit.node.see_also.iter().flatten().enumerate() {
            if !hunks.contains_key(id) {
                problems.push(unknown(id, format!("{}/seeAlso/{index}", visit.at)));
            }
        }
    }
    let mut unmapped = 0;
    for (index, id) in map.unmapped.iter().enumerate() {
        if place(id, format!("/unmapped/{index}"), problems) {
            unmapped += 1;
        }
    }

    for file in change.files {
        for hunk in &file.hunks {
            if !placed.contains_key(&hunk.id) {
                problems.push(problem(
                    2,
                    "hunk-not-placed",
                    "",
                    format!(
                        "`{}` ({}) is in no chapter and not in `unmapped`",
                        hunk.id,
                        describe_hunk(file, hunk)
                    ),
                    "Add it to the `covers` of the leaf chapter it belongs to, or to `unmapped`.",
                ));
            }
        }
    }
    MapCoverage { hunks: hunks.len() as u32, covered, unmapped }
}

/// A hunk in words, for someone deciding which chapter it belongs to.
pub fn describe_hunk(file: &FileChange, hunk: &Hunk) -> String {
    let side = file.new.as_ref().or(file.old.as_ref());
    let path =
        side.map_or_else(String::new, |side| String::from_utf8_lossy(&side.path).into_owned());
    if let Some((old, new)) = hunk.mode_change {
        return format!("`{path}`, mode {old:06o} to {new:06o}");
    }
    if hunk.lines.is_empty() {
        return format!("`{path}`, a change with no lines");
    }
    let span = |start: u32, lines: u32| {
        if lines <= 1 {
            format!("line {start}")
        } else {
            format!("lines {start} to {}", start + lines - 1)
        }
    };
    if hunk.new_lines > 0 {
        format!("`{path}`, {} at head", span(hunk.new_start, hunk.new_lines))
    } else {
        format!("`{path}`, {} at base", span(hunk.old_start, hunk.old_lines))
    }
}

/// Rule 3: every anchor's file is a path in its side's tree, its blob is the
/// blob at that path, its range lies inside the file, and its quote equals
/// those lines.
fn citations(
    nodes: &[Visit<'_>],
    trees: &mut dyn Trees,
    problems: &mut Vec<MapProblem>,
) -> Result<()> {
    for visit in nodes {
        for (index, anchor) in visit.node.cites.iter().enumerate() {
            let at = format!("{}/cites/{index}", visit.at);
            problems.extend(check_anchor(anchor, &at, trees)?);
        }
        for (item, snippet) in snippets_of(visit.node) {
            for (index, anchor) in snippet.anchors.iter().enumerate() {
                if let SnippetAnchor::Code(anchor) = anchor {
                    let at = format!("{}/body/{item}/snippet/anchors/{index}", visit.at);
                    problems.extend(check_anchor(anchor, &at, trees)?);
                }
            }
        }
    }
    Ok(())
}

/// A node's snippets, each with its index in the node's body.
fn snippets_of(node: &MapNode) -> impl Iterator<Item = (usize, &Snippet)> {
    node.body.iter().enumerate().filter_map(|(index, item)| match item {
        BodyItem::Snippet(snippet) => Some((index, snippet.as_ref())),
        _ => None,
    })
}

/// Checks one anchor. Returns the problem with it, if there is one.
pub fn check_anchor(
    anchor: &Anchor,
    at: &str,
    trees: &mut dyn Trees,
) -> Result<Option<MapProblem>> {
    let (first, last) = anchor.range;
    let fault = match locate(trees, anchor.side, &anchor.file)? {
        Err(fault) => Some(fault),
        Ok(located) if located.blob != anchor.blob_sha => {
            Some(Fault::OtherBlob { actual: located.blob })
        }
        Ok(located) => match quote_matches(&located.text, first, last, &anchor.quote) {
            None => Some(Fault::OutsideFile { lines: located.text.line_count() }),
            Some(true) => None,
            Some(false) => {
                Some(Fault::OtherText { actual: short_quote_of(&located.text, first, last) })
            }
        },
    };
    Ok(fault.map(|fault| anchor_problem(anchor, at, &fault)))
}

fn anchor_problem(anchor: &Anchor, at: &str, fault: &Fault) -> MapProblem {
    let file = &anchor.file;
    let (first, last) = anchor.range;
    let (side, other, side_flag) = match anchor.side {
        Side::Base => ("base", "head", " --side base"),
        Side::Head => ("head", "base", ""),
    };
    let lines = if first == last { first.to_string() } else { format!("{first}-{last}") };
    let span =
        if first == last { format!("line {first}") } else { format!("lines {first} to {last}") };
    let cite =
        format!("`rw map cite {file}:{lines}{side_flag}` prints this citation as the file has it.");
    match fault {
        Fault::NoSuchFile { on_other_side } => problem(
            3,
            "no-such-file",
            format!("{at}/file"),
            format!("there is no file `{file}` at {side}"),
            if *on_other_side {
                format!(
                    "There is one at {other}. Cite it with `\"side\": \"{other}\"`, and with the blob and lines it has there."
                )
            } else {
                "A citation names a file by its full path from the top of the repository. A file whose name is not valid UTF-8 cannot be cited.".to_owned()
            },
        ),
        Fault::Submodule => problem(
            3,
            "not-text",
            format!("{at}/file"),
            format!("`{file}` is a submodule at {side}, with no lines to cite"),
            "Cite a line of a text file, such as the one that uses the submodule.",
        ),
        Fault::Binary => problem(
            3,
            "not-text",
            format!("{at}/file"),
            format!("`{file}` is a binary file at {side}, with no lines to cite"),
            "Cite a line of a text file, such as one that uses this file.",
        ),
        Fault::TooLarge => problem(
            3,
            "not-text",
            format!("{at}/file"),
            format!("`{file}` is too large at {side} for RW to read its lines"),
            "Cite a line of a smaller file.",
        ),
        Fault::OtherBlob { actual } => problem(
            3,
            "other-blob",
            format!("{at}/blobSha"),
            format!("`{file}` at {side} is blob {actual}, not {}", anchor.blob_sha),
            format!(
                "The file has changed since this citation was written, or the citation names the wrong side. {cite}"
            ),
        ),
        Fault::OutsideFile { lines } => problem(
            3,
            "range-outside-file",
            format!("{at}/range"),
            if first == 0 || first > last {
                format!(
                    "{first} to {last} is not a range of lines: lines count from 1, and a range ends at or after its start"
                )
            } else {
                let verb = if first == last { "is" } else { "are" };
                format!("{span} {verb} outside `{file}`, which has {lines} lines at {side}")
            },
            "",
        ),
        Fault::OtherText { actual } => {
            let shown = actual.as_ref().and_then(|actual| serde_json::to_string(actual).ok());
            problem(
                3,
                "other-text",
                format!("{at}/quote"),
                format!("the quote is not the text of {span} of `{file}` at {side}"),
                match shown {
                    Some(json) => format!("The text there is {json}."),
                    None => cite,
                },
            )
        }
    }
}

/// The numbers of the `[[cN]]` markers in a piece of prose. A number too
/// large to hold is given as 0, which no citation has.
pub fn markers_in(prose: &str) -> Vec<u64> {
    let mut found = Vec::new();
    let mut rest = prose;
    while let Some(start) = rest.find("[[c") {
        rest = &rest[start + 3..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && rest[digits..].starts_with("]]") {
            found.push(rest[..digits].parse().unwrap_or(0));
            rest = &rest[digits + 2..];
        }
    }
    found
}

/// Rule 4: every `[[cN]]` marker in prose resolves, and every chapter has at
/// least one citation, as has a root that covers hunks itself.
fn markers(nodes: &[Visit<'_>], problems: &mut Vec<MapProblem>) {
    for visit in nodes {
        let cites = visit.node.cites.len() as u64;
        for (index, item) in visit.node.body.iter().enumerate() {
            let BodyItem::Prose(prose) = item else { continue };
            for number in markers_in(prose) {
                if number == 0 || number > cites {
                    let has = match cites {
                        0 => "no citations".to_owned(),
                        1 => "one citation".to_owned(),
                        more => format!("{more} citations"),
                    };
                    problems.push(problem(
                        4,
                        "marker-without-citation",
                        format!("{}/body/{index}/prose", visit.at),
                        format!("`[[c{number}]]` names citation {number}, and this node has {has}"),
                        "`[[c1]]` is the first entry of the node's own `cites`. Add the citation there, or correct the number.",
                    ));
                }
            }
        }
        if !visit.is_root() && visit.node.cites.is_empty() {
            problems.push(problem(
                4,
                "chapter-without-citation",
                format!("{}/cites", visit.at),
                format!("the chapter `{}` cites nothing", visit.node.title),
                "Every chapter has at least one citation: a link to lines it describes. `rw map cite <file>:<lines>` prints one to put in `cites`.",
            ));
        }
        // An overview that covers hunks is the whole explanation of them, and
        // is held to what a chapter is.
        if visit.is_root() && !visit.node.covers.is_empty() && visit.node.cites.is_empty() {
            problems.push(problem(
                4,
                "overview-without-citation",
                format!("{}/cites", visit.at),
                "the overview covers hunks itself and cites nothing",
                "An overview that covers hunks has at least one citation, as a chapter has: a link to lines it describes. `rw map cite <file>:<lines>` prints one to put in `cites`.",
            ));
        }
    }
}

/// Rule 5: a node is exactly one level below its parent, the root is level 0
/// and no node is deeper than `MAX_LEVEL` (D-19). Only leaves have `covers`:
/// a hunk sits in exactly one leaf or in `unmapped` (D-15). The root is a
/// leaf when the map is the overview alone. Node IDs are unique, since
/// comments and later revisions refer to a chapter by its ID.
fn shape(nodes: &[Visit<'_>], problems: &mut Vec<MapProblem>) {
    let mut ids: HashMap<&str, &str> = HashMap::new();
    for visit in nodes {
        let node = visit.node;
        match visit.parent_level {
            None if node.level != 0 => problems.push(problem(
                5,
                "wrong-level",
                format!("{}/level", visit.at),
                format!("the root is level 0, not {}", node.level),
                "",
            )),
            Some(MAX_LEVEL) => problems.push(problem(
                5,
                "too-deep",
                visit.at.clone(),
                format!(
                    "a level {MAX_LEVEL} chapter has no chapters under it: no map is deeper than level {MAX_LEVEL}"
                ),
                format!(
                    "Put this node's `covers` and text on its parent, or make it a level {MAX_LEVEL} node beside it. Two levels of chapters suit most changes."
                ),
            )),
            Some(parent) if node.level != parent + 1 => problems.push(problem(
                5,
                "wrong-level",
                format!("{}/level", visit.at),
                format!(
                    "a node is one level below its parent: this is level {} under a level {parent} node",
                    node.level
                ),
                format!("Make it level {}.", parent + 1),
            )),
            _ => {}
        }
        if !node.covers.is_empty() && !visit.is_leaf() {
            if visit.is_root() {
                problems.push(problem(
                    5,
                    "covers-outside-leaf",
                    format!("{}/covers", visit.at),
                    "the overview has chapters under it, and only a leaf covers hunks",
                    "Move its hunks into the `covers` of its chapters, or into `unmapped`. The overview covers hunks only when the map is the overview alone.",
                ));
            } else {
                problems.push(problem(
                    5,
                    "covers-outside-leaf",
                    format!("{}/covers", visit.at),
                    format!(
                        "the chapter `{}` has children, and only a leaf covers hunks",
                        node.title
                    ),
                    "Move its hunks into the `covers` of its children.",
                ));
            }
        }
        if let Some(first) = ids.insert(&node.id, &visit.at) {
            problems.push(problem(
                5,
                "node-id-used-twice",
                format!("{}/id", visit.at),
                format!("the node at {first} already has the id `{}`", node.id),
                "Give each node its own `id`. Comments and later revisions of the map refer to a chapter by it.",
            ));
        }
    }
}

/// Whether a snippet kind is `namespace/name`, each part in lowercase letters,
/// digits, `-` and `_`, starting with a letter or digit.
pub fn is_namespaced_kind(kind: &str) -> bool {
    let part = |part: &str| {
        let mut bytes = part.bytes();
        bytes.next().is_some_and(|first| first.is_ascii_lowercase() || first.is_ascii_digit())
            && bytes.all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
            })
    };
    kind.split_once('/').is_some_and(|(namespace, name)| part(namespace) && part(name))
}

/// Rule 6: a draft may not label evidence `executed` or set a claim's status;
/// every snippet has a namespaced kind and a fallback. A snippet's own ID is
/// unique and its anchors name things the map has. A snippet of one of RW's
/// own kinds is what that kind is: its provider checks its data, its trust
/// label and what it is anchored to (D-32).
fn snippets_and_claims(
    map: &RwMap,
    nodes: &[Visit<'_>],
    change: &Change<'_>,
    problems: &mut Vec<MapProblem>,
) {
    let node_ids: HashSet<&str> = nodes.iter().map(|visit| visit.node.id.as_str()).collect();
    let hunks: HashSet<HunkId> = change
        .files
        .iter()
        .flat_map(|file| file.hunks.iter().map(|hunk| hunk.id.clone()))
        .collect();
    let context = rw_snippets::Context { hunks: &hunks };
    let mut snippet_ids: HashMap<&str, String> = HashMap::new();
    for visit in nodes {
        for (item, snippet) in snippets_of(visit.node) {
            let at = format!("{}/body/{item}/snippet", visit.at);
            if !is_namespaced_kind(&snippet.kind) {
                problems.push(problem(
                    6,
                    "kind-not-namespaced",
                    format!("{at}/kind"),
                    format!("`{}` is not a snippet kind", snippet.kind),
                    "A kind is `namespace/name` in lowercase, such as `rw/example`. RW's own kinds are rw/diff, rw/context, rw/test, rw/example and rw/finding.",
                ));
            }
            if snippet.fallback.text.trim().is_empty() {
                problems.push(problem(
                    6,
                    "no-fallback",
                    format!("{at}/fallback/text"),
                    "this snippet has no fallback text",
                    "Every snippet carries a plain-text version of itself, which the CLI, agents and forges show.",
                ));
            }
            if snippet.trust == Trust::Executed {
                problems.push(problem(
                    6,
                    "executed-in-draft",
                    format!("{at}/trust"),
                    "a draft cannot label a snippet `executed`",
                    "Only RW's runner gives that label, to what it ran itself. Say `illustrative` for something written and not run, `derived` for something computed without running, or `reported` for something another system said.",
                ));
            }
            // Only for a kind that is well formed: a kind that is not has
            // been reported already, and has no provider to ask.
            if is_namespaced_kind(&snippet.kind) {
                for fault in rw_snippets::check(snippet, &context) {
                    problems.push(problem(
                        6,
                        "snippet-not-its-kind",
                        format!("{at}{}", fault.at),
                        fault.message,
                        "The shape of each of RW's kinds is in spec/snippets/. A snippet of a kind under another namespace is not checked by RW, and is shown as its fallback text.",
                    ));
                }
            }
            if let Some(first) = snippet_ids.insert(&snippet.id, at.clone()) {
                problems.push(problem(
                    6,
                    "snippet-id-used-twice",
                    format!("{at}/id"),
                    format!("the snippet at {first} already has the id `{}`", snippet.id),
                    "Give each snippet its own `id`. Comments refer to a snippet by it.",
                ));
            }
            for (index, anchor) in snippet.anchors.iter().enumerate() {
                let at = format!("{at}/anchors/{index}");
                match anchor {
                    SnippetAnchor::Node { node, .. } if !node_ids.contains(node.as_str()) => {
                        problems.push(problem(
                            6,
                            "anchor-to-nothing",
                            format!("{at}/node"),
                            format!("no node of this map has the id `{node}`"),
                            "",
                        ));
                    }
                    SnippetAnchor::Claim { claim, .. } if *claim as usize >= map.claims.len() => {
                        problems.push(problem(
                            6,
                            "anchor-to-nothing",
                            format!("{at}/claim"),
                            match map.claims.len() {
                                0 => "this map has no claims".to_owned(),
                                1 => format!("this map has one claim, number 0, so none is number {claim}"),
                                count => format!(
                                    "this map has {count} claims, counted from 0, so none is number {claim}"
                                ),
                            },
                            "",
                        ));
                    }
                    SnippetAnchor::Subject { subject: false, .. } => problems.push(problem(
                        6,
                        "anchor-to-nothing",
                        format!("{at}/subject"),
                        "an anchor to the whole subject is `{\"subject\": true}`",
                        "",
                    )),
                    _ => {}
                }
            }
        }
    }
    for (index, claim) in map.claims.iter().enumerate() {
        if claim.status != ClaimStatus::Untested {
            problems.push(problem(
                6,
                "claim-status-in-draft",
                format!("/claims/{index}/status"),
                "a draft cannot say whether a claim holds",
                "Write `\"status\": \"untested\"`. Only RW's claims check sets a status, from evidence.",
            ));
        }
        if !claim.evidence.is_empty() {
            problems.push(problem(
                6,
                "evidence-in-draft",
                format!("/claims/{index}/evidence"),
                "a draft cannot carry test results as evidence",
                "Write `\"evidence\": []`. Evidence is what RW's runner recorded on base and head.",
            ));
        }
    }
}

/// Rule 7: a map has at least one author, and a draft names RW as an author
/// only when it edits a map RW wrote. Whoever hands RW a map wrote or edited
/// it, so its last author is never RW.
fn authors(map: &RwMap, replaced: &Replaced, problems: &mut Vec<MapProblem>) {
    const ADD_YOURSELF: &str = "Add yourself to the end of `provenance.authors`: `{\"kind\": \"agent\", \"model\": \"<your model>\", \"name\": \"<your name>\"}` for a coding agent, or `{\"kind\": \"person\", \"name\": \"<your name>\"}`.";
    let authors = &map.provenance.authors;
    let Some(last) = authors.last() else {
        problems.push(problem(
            7,
            "no-authors",
            "/provenance/authors",
            "this map lists no author",
            ADD_YOURSELF,
        ));
        return;
    };
    for (index, author) in authors.iter().enumerate() {
        if !matches!(author, MapAuthor::Rw { .. }) {
            continue;
        }
        let at = format!("/provenance/authors/{index}");
        match replaced {
            Replaced::Authors(earlier) if earlier.contains(author) => {}
            Replaced::Authors(_) => problems.push(problem(
                7,
                "rw-not-an-author",
                at,
                "this map names RW as an author, and RW did not write this part of the map it replaces",
                "Only RW names itself. Keep the `rw` entries of the map you started from as they were, and add none.",
            )),
            Replaced::NotHeld(revision) => problems.push(problem(
                7,
                "rw-not-an-author",
                at,
                format!(
                    "this map names RW as an author, and RW does not hold the revision it replaces, {revision}, to check that"
                ),
                "Only RW names itself. Remove the entry, or start from a map RW holds: `rw map log` lists them.",
            )),
        }
    }
    if matches!(last, MapAuthor::Rw { .. }) {
        problems.push(problem(
            7,
            "last-author-is-rw",
            format!("/provenance/authors/{}", authors.len() - 1),
            "the last author of this map is RW, and RW did not write what was handed to it",
            ADD_YOURSELF,
        ));
    }
}

/// Length guidance: warnings, never errors.
fn guidance(nodes: &[Visit<'_>], warnings: &mut Vec<MapWarning>) {
    for visit in nodes {
        let node = visit.node;
        let title = node.title.chars().count();
        if title > TITLE_GUIDE_CHARS {
            warnings.push(MapWarning {
                code: "title-long".to_owned(),
                at: format!("{}/title", visit.at),
                message: format!(
                    "this title is {title} characters; titles read best under {TITLE_GUIDE_CHARS}"
                ),
            });
        }
        let words: usize = node
            .body
            .iter()
            .map(|item| match item {
                BodyItem::Prose(prose) => prose.split_whitespace().count(),
                _ => 0,
            })
            .sum();
        if node.level >= SHORT_FROM_LEVEL && words > DEEP_CHAPTER_GUIDE_WORDS {
            warnings.push(MapWarning {
                code: "chapter-long".to_owned(),
                at: format!("{}/body", visit.at),
                message: format!(
                    "this chapter is at level {} and has {words} words of prose; a chapter at level {SHORT_FROM_LEVEL} or deeper reads best under about {DEEP_CHAPTER_GUIDE_WORDS}",
                    node.level
                ),
            });
        }
        if !visit.is_root() && visit.is_leaf() && node.covers.is_empty() {
            warnings.push(MapWarning {
                code: "covers-nothing".to_owned(),
                at: format!("{}/covers", visit.at),
                message: format!("the chapter `{}` covers no hunks", node.title),
            });
        }
    }
}

/// Guidance about depth (D-19): warnings, never errors. A map is as deep as
/// its change needs, and every level is one more page for the reviewer.
fn depth_guidance(nodes: &[Visit<'_>], warnings: &mut Vec<MapWarning>) {
    // A level with one chapter in it divides nothing.
    for visit in nodes {
        let [only] = visit.node.children.as_slice() else { continue };
        let held_by = if visit.is_root() {
            "the only chapter of the map".to_owned()
        } else {
            format!("the only chapter under `{}`", visit.node.title)
        };
        let instead = if visit.is_root() {
            "a change with one purpose can be the overview alone, with its hunks in the root's `covers`"
        } else {
            "its text and hunks can go on the chapter that holds it"
        };
        warnings.push(MapWarning {
            code: "only-chapter".to_owned(),
            at: format!("{}/children/0", visit.at),
            message: format!(
                "the chapter `{}` is {held_by}, so this level divides nothing: {instead}",
                only.title
            ),
        });
    }
    // Said once, at the first chapter past the usual depth.
    let deepest = nodes.iter().map(|visit| visit.node.level).max().unwrap_or(0);
    if let Some(first) = nodes.iter().find(|visit| visit.node.level > DEPTH_GUIDE_LEVEL) {
        warnings.push(MapWarning {
            code: "map-deep".to_owned(),
            at: format!("{}/level", first.at),
            message: format!(
                "this map goes down to level {deepest}; two levels of chapters suit most changes, and every level is one more page for the reviewer to read"
            ),
        });
    }
}
