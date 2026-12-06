//! Invariants of maps, checked on generated changes (Testing RW itself →
//! Invariants → "Brains and maps").
//!
//! Each test states something that must hold for any change, and proptest
//! looks for a counterexample. The generators are the ones the diff engine's
//! invariants use.

#[path = "../../rw-core/tests/support/generate.rs"]
mod generate;
mod support;

use std::collections::HashMap;
use std::rc::Rc;

use generate::{Tree, blob_id, changes_between, trees};
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use rw_core::Result;
use rw_core::diff::FileChange;
use rw_core::git::TreeEntry;
use rw_map::trees::{Content, Text};
use rw_map::{Change, NothingHeld, Trees, check_map, cite, starting_map};
use rw_protocol::map::{BodyItem, MapAuthor, MapNode, NodeKind, RwMap, Side, UnknownFields};
use rw_protocol::{HunkId, MapReport, Revision, RevisionKind, Subject, SubjectKind};
use serde_json::Value;

// --- A change held in memory -------------------------------------------------

/// Two trees and what RW makes of the difference between them.
#[derive(Debug)]
struct Generated {
    base: Tree,
    head: Tree,
    subject: Subject,
    files: Vec<FileChange>,
}

impl Generated {
    fn new(base: Tree, head: Tree) -> Self {
        let files = changes_between(&base, &head);
        let revision = |name: &str| Revision {
            id: format!("{name}-commit"),
            kind: RevisionKind::Commit,
            tree: format!("{name}-tree"),
            name: Some(name.to_owned()),
        };
        let subject = Subject {
            kind: SubjectKind::Range,
            base: revision("base"),
            head: revision("head"),
            pr: None,
            snapshot: None,
            notes: Vec::new(),
        };
        Self { base, head, subject, files }
    }

    fn change(&self) -> Change<'_> {
        Change { subject: &self.subject, files: &self.files }
    }

    fn trees(&self) -> Memory<'_> {
        let mut blobs = HashMap::new();
        for (_, content) in self.base.values().chain(self.head.values()) {
            blobs.insert(blob_id(content), content.clone());
        }
        Memory { base: &self.base, head: &self.head, blobs }
    }

    fn hunk_ids(&self) -> Vec<HunkId> {
        self.files.iter().flat_map(|file| file.hunks.iter().map(|hunk| hunk.id.clone())).collect()
    }

    fn check(&self, map: &RwMap) -> MapReport {
        let text = serde_json::to_vec(map).expect("a map serializes");
        check_map(&text, &self.change(), &NothingHeld, &mut self.trees())
            .expect("no git to fail")
            .report
    }

    /// A map by one person with every hunk in a single chapter, which cites
    /// the given lines. `None` when neither tree has a line to cite.
    fn one_chapter_map(&self, pick: prop::sample::Index) -> Option<RwMap> {
        let mut citable: Vec<(Side, &String, u32)> = Vec::new();
        for (side, tree) in [(Side::Base, &self.base), (Side::Head, &self.head)] {
            for (path, (_, content)) in tree {
                let lines = Text::new(content.clone()).line_count() as u32;
                if lines > 0 {
                    citable.push((side, path, lines));
                }
            }
        }
        if citable.is_empty() {
            return None;
        }
        let (side, path, lines) = citable[pick.index(citable.len())];
        let last = pick.index(lines as usize) as u32 + 1;
        let first = pick.index(last as usize) as u32 + 1;
        let anchor = cite(&mut self.trees(), side, path, first, last)
            .expect("no git to fail")
            .expect("the lines are in the file");

        let mut map = starting_map(&self.change(), "2026-12-05T00:00:00Z");
        map.provenance.authors =
            vec![MapAuthor::Person { name: "Ada".to_owned(), unknown: UnknownFields::new() }];
        map.root.children.push(MapNode {
            id: "all".to_owned(),
            level: 1,
            kind: NodeKind::Chapter,
            title: "Everything".to_owned(),
            body: vec![BodyItem::Prose("All of it [[c1]].".to_owned())],
            cites: vec![anchor],
            covers: std::mem::take(&mut map.unmapped),
            see_also: None,
            risk: None,
            children: Vec::new(),
            unknown: UnknownFields::new(),
        });
        Some(map)
    }
}

/// The two trees as citations read them.
struct Memory<'a> {
    base: &'a Tree,
    head: &'a Tree,
    blobs: HashMap<String, Vec<u8>>,
}

impl Trees for Memory<'_> {
    fn entry(&mut self, side: Side, path: &str) -> Result<Option<TreeEntry>> {
        let tree = match side {
            Side::Base => self.base,
            Side::Head => self.head,
        };
        Ok(tree.get(path).map(|(mode, content)| TreeEntry { mode: *mode, id: blob_id(content) }))
    }

    fn content(&mut self, blob: &str) -> Result<Content> {
        Ok(Content::Text(Rc::new(Text::new(self.blobs[blob].clone()))))
    }
}

fn generated() -> impl Strategy<Value = Generated> {
    trees().prop_map(|(base, head)| Generated::new(base, head))
}

fn codes(report: &MapReport) -> Vec<&str> {
    report.problems.iter().map(|problem| problem.code.as_str()).collect()
}

// --- The invariants ----------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

    /// The starting map of any change is valid once someone puts their name
    /// to it, and it accounts for every hunk as unmapped.
    #[test]
    fn the_starting_map_is_valid_for_any_change(generated in generated()) {
        let mut map = starting_map(&generated.change(), "2026-12-05T00:00:00Z");
        map.provenance.authors.push(MapAuthor::Person {
            name: "Ada".to_owned(),
            unknown: UnknownFields::new(),
        });
        let report = generated.check(&map);
        prop_assert!(report.valid, "{:?}", report.problems);
        let coverage = report.coverage.expect("the map is for this change");
        prop_assert_eq!(coverage.hunks as usize, generated.hunk_ids().len());
        prop_assert_eq!((coverage.covered, coverage.unmapped), (0, coverage.hunks));
    }

    /// A citation `rw map cite` prints always resolves, and stops resolving
    /// when its quote, its blob or its side is changed.
    #[test]
    fn a_printed_citation_resolves_and_an_altered_one_does_not(
        generated in generated(),
        pick in any::<prop::sample::Index>(),
    ) {
        let Some(map) = generated.one_chapter_map(pick) else { return Ok(()) };
        let report = generated.check(&map);
        prop_assert!(report.valid, "{:?}", report.problems);

        let altered = |change: &dyn Fn(&mut rw_protocol::map::Anchor)| {
            let mut map = map.clone();
            change(&mut map.root.children[0].cites[0]);
            generated.check(&map)
        };
        let report = altered(&|anchor| anchor.quote.push('x'));
        prop_assert_eq!(codes(&report), vec!["other-text"]);
        let report = altered(&|anchor| anchor.blob_sha.push('0'));
        prop_assert_eq!(codes(&report), vec!["other-blob"]);
        let report = altered(&|anchor| anchor.range.1 += 100_000);
        prop_assert_eq!(codes(&report), vec!["range-outside-file"]);
        let report = altered(&|anchor| anchor.file.push_str(".missing"));
        prop_assert_eq!(codes(&report), vec!["no-such-file"]);
    }

    /// A map is valid only while every hunk is placed exactly once: leaving
    /// one out, or placing one twice, is always reported, and as nothing else.
    #[test]
    fn every_hunk_is_placed_exactly_once_or_the_map_is_invalid(
        generated in generated(),
        pick in any::<prop::sample::Index>(),
        to_unmapped in any::<bool>(),
    ) {
        let Some(map) = generated.one_chapter_map(pick) else { return Ok(()) };
        let ids = generated.hunk_ids();
        if ids.is_empty() {
            return Ok(());
        }
        let which = pick.index(ids.len());

        // Moving a hunk to `unmapped` keeps the map valid.
        let mut moved = map.clone();
        let hunk = moved.root.children[0].covers.remove(which);
        moved.unmapped.push(hunk.clone());
        prop_assert!(generated.check(&moved).valid);

        // Left out.
        let mut dropped = map.clone();
        dropped.root.children[0].covers.remove(which);
        let report = generated.check(&dropped);
        prop_assert_eq!(codes(&report), vec!["hunk-not-placed"]);
        prop_assert!(report.problems[0].message.contains(hunk.as_str()));

        // Placed twice.
        let mut twice = map.clone();
        if to_unmapped {
            twice.unmapped.push(hunk.clone());
        } else {
            twice.root.children[0].covers.push(hunk.clone());
        }
        let report = generated.check(&twice);
        prop_assert_eq!(codes(&report), vec!["hunk-placed-twice"]);
    }

    /// A map is as deep as its change needs (D-19): the same hunks under the
    /// same citation are a valid map at any depth down to level 8, and as
    /// the overview alone. One level further is never a map, however it
    /// is labelled.
    #[test]
    fn depth_alone_never_makes_a_map_invalid_down_to_level_eight(
        generated in generated(),
        pick in any::<prop::sample::Index>(),
        depth in 1u8..=8,
    ) {
        let Some(map) = generated.one_chapter_map(pick) else { return Ok(()) };
        let hunks = generated.hunk_ids().len() as u32;
        // The one chapter, pushed down to `depth` under chapters that hold nothing else.
        let nested = |depth: u8, label_of_the_last: u8| {
            let mut map = map.clone();
            let chapter = map.root.children.remove(0);
            let mut node = MapNode { id: format!("level-{depth}"), level: label_of_the_last, ..chapter.clone() };
            for level in (1..depth).rev() {
                node = MapNode {
                    id: format!("level-{level}"),
                    level,
                    covers: Vec::new(),
                    children: vec![node],
                    ..chapter.clone()
                };
            }
            map.root.children.push(node);
            map
        };
        let report = generated.check(&nested(depth, depth));
        prop_assert!(report.valid, "at level {depth}: {:?}", report.problems);
        let coverage = report.coverage.expect("the map is for this change");
        prop_assert_eq!((coverage.covered, coverage.unmapped), (hunks, 0));

        // The overview alone: the root covers the hunks and cites the lines itself.
        let mut alone = map.clone();
        let chapter = alone.root.children.remove(0);
        alone.root.covers = chapter.covers;
        alone.root.cites = chapter.cites;
        let report = generated.check(&alone);
        prop_assert!(report.valid, "the overview alone: {:?}", report.problems);
        let coverage = report.coverage.expect("the map is for this change");
        prop_assert_eq!((coverage.covered, coverage.unmapped), (hunks, 0));

        // A ninth level cannot be written, and a chapter under a level 8 chapter that says 8 is one too deep.
        let report = generated.check(&nested(9, 9));
        prop_assert_eq!(codes(&report), vec!["format"]);
        let report = generated.check(&nested(9, 8));
        prop_assert_eq!(codes(&report), vec!["too-deep"]);
    }

    /// A map written for other trees than the subject's is never a map of
    /// that subject, whatever it covers.
    #[test]
    fn a_map_for_other_trees_is_never_valid(
        generated in generated(),
        pick in any::<prop::sample::Index>(),
        base_side in any::<bool>(),
    ) {
        let Some(mut map) = generated.one_chapter_map(pick) else { return Ok(()) };
        if base_side {
            map.subject.base_tree.push('0');
        } else {
            map.subject.head_tree.push('0');
        }
        let report = generated.check(&map);
        prop_assert_eq!(codes(&report), vec!["other-change"]);
    }
}

// --- Canonical JSON, against a second implementation -------------------------

/// Any JSON value: odd strings, numbers of every size, nested lists and objects.
fn json() -> impl Strategy<Value = Value> {
    let text = prop_oneof![
        4 => "[a-z]{0,6}",
        2 => "\\PC{0,8}",
        1 => "[\\x00-\\x1f\"\\\\/\\u{7f}\\u{80}\\u{20ac}\\u{fb33}\\u{1f600}]{0,6}",
    ];
    let number = prop_oneof![
        any::<i64>().prop_map(Value::from),
        any::<u64>().prop_map(Value::from),
        (-1000i32..1000).prop_map(Value::from),
        any::<f64>()
            .prop_filter("JSON has no infinity", |float| float.is_finite())
            .prop_map(Value::from),
        (any::<i32>(), -30i32..30).prop_map(|(mantissa, exponent)| {
            Value::from(f64::from(mantissa) * 10f64.powi(exponent))
        }),
    ];
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        number,
        text.clone().prop_map(Value::from),
    ];
    leaf.prop_recursive(4, 48, 6, move |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..6).prop_map(Value::from),
            prop::collection::btree_map(text.clone(), inner, 0..6)
                .prop_map(|members| Value::Object(members.into_iter().collect())),
        ]
    })
}

/// RW's canonical JSON and revision IDs equal those of a second
/// implementation, in another language, for any JSON value.
#[test]
fn canonical_json_matches_a_second_implementation() {
    let mut runner = TestRunner::deterministic();
    let strategy = json();
    let values: Vec<Value> = (0..400)
        .map(|_| strategy.new_tree(&mut runner).expect("a value is generated").current())
        .collect();
    let theirs = support::second_opinions(&values);
    assert_eq!(theirs.len(), values.len());
    for (value, theirs) in values.iter().zip(&theirs) {
        assert_eq!(rw_map::canonical_json(value), theirs.canonical, "for {value}");
        assert_eq!(rw_map::revision_of(value).as_str(), theirs.revision, "for {value}");
    }
}

proptest! {
    /// A revision ID does not depend on how the map is laid out as text, and
    /// reading canonical JSON back gives the same value.
    #[test]
    fn a_revision_id_survives_reformatting(value in json()) {
        let canonical = rw_map::canonical_json(&value);
        let read_back: Value = serde_json::from_str(&canonical).expect("canonical JSON is JSON");
        prop_assert_eq!(rw_map::canonical_json(&read_back), canonical);
        let pretty: Value =
            serde_json::from_str(&serde_json::to_string_pretty(&value).expect("it serializes"))
                .expect("pretty JSON is JSON");
        prop_assert_eq!(rw_map::revision_of(&pretty), rw_map::revision_of(&value));
    }
}
