//! The store of map revisions, and which of them is the map of a change
//! (D-18; Specifications → Map format v0, "Revisions").

mod support;

use std::process::Command;

use proptest::prelude::*;
use rw_core::Git;
use rw_map::check::Tip;
use rw_map::store::{history, replaces_problem, written_tip};
use rw_map::{Change, GitTrees, Store, Stored, draft, revision_of};
use rw_protocol::MapRevision;
use serde_json::{Value, json};
use support::{Conformance, spec_dir, without_git_environment};

const BASE: &str = "1111111111111111111111111111111111111111";
const HEAD: &str = "2222222222222222222222222222222222222222";

/// An empty repository to keep maps in.
fn repository() -> (tempfile::TempDir, Git) {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let mut init = Command::new("git");
    init.arg("init").arg("--quiet").arg(scratch.path());
    assert!(without_git_environment(&mut init).status().expect("git runs").success());
    let git = Git::discover(scratch.path()).expect("a repository");
    (scratch, git)
}

/// A map in the format, for the change from `BASE` to `HEAD`. The store keeps
/// maps; whether one is valid for a repository is `check_map`'s business.
fn map(title: &str, authors: Value, replaces: Option<&MapRevision>) -> Vec<u8> {
    let mut map = json!({
        "format": "rw-map/0",
        "hunkFormat": "h1",
        "subject": { "baseTree": BASE, "headTree": HEAD, "base": "b", "head": "h" },
        "provenance": { "authors": authors, "rwVersion": "0.1.0", "createdAt": "2026-12-05T00:00:00Z" },
        "root": { "id": "root", "level": 0, "kind": "summary", "title": title,
                  "body": [], "cites": [], "covers": [], "children": [] },
        "unmapped": [],
        "claims": []
    });
    if let Some(earlier) = replaces {
        map["provenance"]["replaces"] = json!(earlier.as_str());
    }
    serde_json::to_vec_pretty(&map).expect("JSON")
}

fn person() -> Value {
    json!([{ "kind": "person", "name": "Ada" }])
}

fn id_of(text: &[u8]) -> MapRevision {
    revision_of(&serde_json::from_slice(text).expect("JSON"))
}

/// Stores a map and returns its ID.
fn put(store: &Store, text: &[u8]) -> MapRevision {
    let id = id_of(text);
    store.put(BASE, HEAD, &id, text).expect("storable");
    id
}

fn ids(revisions: &[&Stored]) -> Vec<String> {
    revisions.iter().map(|held| held.revision.to_string()).collect()
}

#[test]
fn a_map_is_kept_as_the_bytes_it_was_handed_over_as() {
    let (_scratch, git) = repository();
    let store = Store::open(&git);
    assert!(store.of_change(BASE, HEAD).expect("readable").is_empty());

    // Odd spacing and a member RW does not know: both come back untouched.
    let text = br#"{"format":"rw-map/0",   "hunkFormat":"h1",
      "subject":{"baseTree":"1111111111111111111111111111111111111111","headTree":"2222222222222222222222222222222222222222","base":"b","head":"h"},
      "provenance":{"authors":[{"kind":"person","name":"Ada"}],"rwVersion":"0.1.0","createdAt":"t"},
      "root":{"id":"root","level":0,"kind":"summary","title":"T","body":[],"cites":[],"covers":[],"children":[]},
      "unmapped":[],"claims":[],"futureMember":{"kept":true}}"#;
    let id = id_of(text);
    assert!(store.put(BASE, HEAD, &id, text).expect("storable"), "it is new");
    assert!(!store.put(BASE, HEAD, &id, text).expect("storable"), "the second time it is held");

    let held = store.of_change(BASE, HEAD).expect("readable");
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].revision, id);
    assert_eq!(held[0].text, text);
    assert_eq!(store.find(&id).expect("readable").expect("held").text, text);
    assert!(store.of_change(HEAD, BASE).expect("readable").is_empty(), "another change has none");
    assert!(store.find(&id_of(&map("other", person(), None))).expect("readable").is_none());
}

#[test]
fn a_file_that_is_not_what_its_place_says_is_not_a_revision() {
    let (_scratch, git) = repository();
    let store = Store::open(&git);
    let kept = put(&store, &map("kept", person(), None));
    let edited = put(&store, &map("to be edited", person(), None));
    let directory = git.state_dir().join("maps").join(format!("{BASE}-{HEAD}"));

    // Edited in place: its content no longer has the ID in its name.
    let path = directory.join(format!("{edited}.json"));
    std::fs::write(&path, map("edited in place", person(), None)).expect("writable");
    // Not a map, not named as a revision, and a map of another change.
    std::fs::write(directory.join(format!("{}.json", "m1_".to_owned() + &"0".repeat(32))), "{}")
        .expect("writable");
    std::fs::write(directory.join("notes.txt"), "not a map").expect("writable");
    let elsewhere = String::from_utf8(map("elsewhere", person(), None))
        .expect("UTF-8")
        .replace(HEAD, "3333333333333333333333333333333333333333");
    std::fs::write(directory.join(format!("{}.json", id_of(elsewhere.as_bytes()))), &elsewhere)
        .expect("writable");

    let held = store.of_change(BASE, HEAD).expect("readable");
    assert_eq!(held.iter().map(|held| &held.revision).collect::<Vec<_>>(), [&kept]);
    assert!(store.find(&edited).expect("readable").is_none());
}

#[test]
fn the_map_of_a_change_is_the_written_revision_nothing_replaces() {
    let (_scratch, git) = repository();
    let store = Store::open(&git);
    let held = |store: &Store| store.of_change(BASE, HEAD).expect("readable");
    assert!(written_tip(&held(&store)).is_none(), "nothing is held");

    // RW's starting map is nobody's writing.
    let starting = put(&store, &map("starting", json!([{ "kind": "rw" }]), None));
    assert!(written_tip(&held(&store)).is_none());

    let first = put(&store, &map("first", person(), None));
    assert_eq!(written_tip(&held(&store)).expect("a tip").revision, first);
    let second = put(&store, &map("second", person(), Some(&first)));
    let third = put(&store, &map("third", person(), Some(&second)));
    let revisions = held(&store);
    let tip = written_tip(&revisions).expect("a tip");
    assert_eq!(tip.revision, third);
    assert_eq!(
        ids(&history(tip, &revisions)),
        [third.to_string(), second.to_string(), first.to_string()]
    );
    assert!(
        revisions.iter().any(|held| held.revision == starting),
        "the starting map is still held"
    );
}

/// `rw map draft` never leaves two, but files can be copied in by hand. Every
/// machine holding the same files must then pick the same map.
#[test]
fn of_two_unreplaced_revisions_the_longer_history_wins_then_the_smaller_id() {
    let (_scratch, git) = repository();
    let store = Store::open(&git);
    let first = put(&store, &map("first", person(), None));
    let second = put(&store, &map("second", person(), Some(&first)));
    let stray = put(&store, &map("a stray with no history", person(), None));
    let revisions = store.of_change(BASE, HEAD).expect("readable");
    assert_eq!(written_tip(&revisions).expect("a tip").revision, second);

    // Two with equal histories: the smaller ID, whatever order they are read in.
    let (_scratch, git) = repository();
    let store = Store::open(&git);
    let a = put(&store, &map("a", person(), None));
    let b = put(&store, &map("b", person(), None));
    let mut revisions = store.of_change(BASE, HEAD).expect("readable");
    let expected = a.clone().min(b.clone());
    assert_eq!(written_tip(&revisions).expect("a tip").revision, expected);
    revisions.reverse();
    assert_eq!(written_tip(&revisions).expect("a tip").revision, expected);
    assert_ne!(stray, expected);
}

#[test]
fn a_revision_that_names_one_rw_does_not_hold_still_has_a_history() {
    let (_scratch, git) = repository();
    let store = Store::open(&git);
    let missing = id_of(&map("never stored", person(), None));
    let only = put(&store, &map("refreshed after a push", person(), Some(&missing)));
    let revisions = store.of_change(BASE, HEAD).expect("readable");
    let tip = written_tip(&revisions).expect("a tip");
    assert_eq!(ids(&history(tip, &revisions)), [only.to_string()]);
}

/// The rule for replacing a map, as a table: the draft's own ID, what it says
/// it replaces, the canonical revision, and the problem if there is one.
#[test]
fn a_draft_replaces_the_canonical_map_by_naming_it() {
    let id = |title: &str| id_of(&map(title, person(), None));
    let (canonical, draft, older) = (id("canonical"), id("draft"), id("older"));
    let tip = Tip {
        revision: canonical.clone(),
        authors: serde_json::from_value(person()).expect("authors"),
    };
    let problem = |revision: &MapRevision, replaces: Option<&MapRevision>, tip: Option<&Tip>| {
        replaces_problem(revision, replaces, tip).map(|problem| (problem.rule, problem.code))
    };

    // Nobody has written a map: a first draft names nothing, or anything.
    assert_eq!(problem(&draft, None, None), None);
    assert_eq!(problem(&draft, Some(&older), None), None);
    // Someone has: the draft names the canonical revision.
    assert_eq!(problem(&draft, Some(&canonical), Some(&tip)), None);
    assert_eq!(problem(&draft, None, Some(&tip)), Some((8, "replaces-nothing".to_owned())));
    assert_eq!(
        problem(&draft, Some(&older), Some(&tip)),
        Some((8, "replaces-out-of-date".to_owned()))
    );
    // The canonical map handed over again is no change.
    assert_eq!(problem(&canonical, None, Some(&tip)), None);

    let said = replaces_problem(&draft, None, Some(&tip)).expect("a problem");
    assert!(
        said.message.contains(canonical.as_str()) && said.message.contains("Ada"),
        "{}",
        said.message
    );
    assert!(said.fix.expect("a fix").contains(canonical.as_str()));
}

#[test]
fn the_starting_map_keeps_one_id_however_often_it_is_asked_for() {
    let conformance = support::Conformance::build();
    let change = rw_map::Change { subject: &conformance.subject, files: &conformance.files };
    let store = Store::open(&conformance.git);
    let first = store.starting(&change).expect("computable");
    assert!(!first.is_written());
    assert_eq!(first.map.unmapped.len(), 11);
    // A second later it would carry another time, and so another ID.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let again = store.starting(&change).expect("computable");
    assert_eq!(again.revision, first.revision);
    assert_eq!(again.text, first.text);
    let held = store
        .of_change(&conformance.subject.base.tree, &conformance.subject.head.tree)
        .expect("readable");
    assert_eq!(held.len(), 1, "one starting map is held");
    assert_eq!(revision_of(&held[0].document), first.revision);
}

/// What a draft in a generated sequence says it replaces.
#[derive(Debug, Clone, Copy)]
enum Names {
    Nothing,
    TheCanonicalMap,
    AnEarlierRevision,
    ARevisionRwDoesNotHold,
}

fn names() -> impl Strategy<Value = Names> {
    prop_oneof![
        2 => Just(Names::Nothing),
        4 => Just(Names::TheCanonicalMap),
        2 => Just(Names::AnEarlierRevision),
        1 => Just(Names::ARevisionRwDoesNotHold),
    ]
}

/// The conformance repository is built once for every generated sequence.
fn conformance() -> &'static Conformance {
    thread_local! {
        static BUILT: &'static Conformance = Box::leak(Box::new(Conformance::build()));
    }
    BUILT.with(|built| *built)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 40, ..ProptestConfig::default() })]

    /// Whatever drafts are handed over, in whatever order: RW never loses or
    /// alters a revision it stored, a draft is stored exactly when it names
    /// the canonical map (or there is none yet), and the change is left with
    /// one written revision that nothing replaces, which is the last stored.
    #[test]
    fn any_sequence_of_drafts_leaves_one_canonical_map_and_every_revision_kept(
        sequence in prop::collection::vec(names(), 1..10),
    ) {
        let built = conformance();
        let change = Change { subject: &built.subject, files: &built.files };
        let scratch = tempfile::tempdir().expect("a temporary directory");
        let store = Store::at(scratch.path().join("maps"));
        let full: Value = serde_json::from_str(
            &std::fs::read_to_string(spec_dir().join("conformance/maps/full.json")).expect("the map"),
        )
        .expect("JSON");

        let mut kept: Vec<(MapRevision, Vec<u8>)> = Vec::new();
        for (step, names) in sequence.iter().enumerate() {
            let canonical = kept.last().map(|(id, _)| id.clone());
            let replaces = match names {
                Names::Nothing => None,
                Names::TheCanonicalMap => canonical.clone(),
                Names::AnEarlierRevision => kept.first().map(|(id, _)| id.clone()),
                Names::ARevisionRwDoesNotHold => {
                    Some(MapRevision::new(format!("m1_{:032x}", step + 1)).expect("an ID"))
                }
            };
            let mut map = full.clone();
            map["root"]["title"] = json!(format!("Draft {step}"));
            if let Some(replaces) = &replaces {
                map["provenance"]["replaces"] = json!(replaces.as_str());
            }
            let text = serde_json::to_vec_pretty(&map).expect("JSON");
            let mut trees = GitTrees::new(&built.git, &built.subject.base.tree, &built.subject.head.tree);
            let drafted = draft(&text, &change, &store, &mut trees).expect("no git failure");

            let may_replace = canonical.is_none() || replaces == canonical;
            prop_assert_eq!(drafted.report.stored, may_replace, "step {}: {:?}", step, drafted.report.problems);
            if drafted.report.stored {
                kept.push((drafted.report.revision.clone().expect("a stored map has an ID"), text));
            } else {
                prop_assert!(drafted.report.problems.iter().all(|problem| problem.rule == 8));
            }

            let held = store.of_change(&built.subject.base.tree, &built.subject.head.tree).expect("readable");
            prop_assert_eq!(held.len(), kept.len());
            for (id, text) in &kept {
                let found = held.iter().find(|held| held.revision == *id);
                prop_assert_eq!(found.map(|held| &held.text), Some(text), "a stored revision changed");
            }
            let tip = written_tip(&held).map(|tip| &tip.revision);
            prop_assert_eq!(tip, kept.last().map(|(id, _)| id));
            let replaced: Vec<&MapRevision> =
                held.iter().filter_map(|held| held.map.provenance.replaces.as_ref()).collect();
            let unreplaced = held.iter().filter(|held| !replaced.contains(&&held.revision)).count();
            prop_assert_eq!(unreplaced, usize::from(!kept.is_empty()));
        }
    }
}
