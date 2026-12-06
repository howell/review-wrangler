//! Map format v0: the shape in the Bible parses, and unknown fields survive.

use rw_protocol::map::{BodyItem, MapAuthor, NodeKind, RwMap, SnippetAnchor, Trust, Visibility};
use serde_json::{Value, json};

fn example_map() -> Value {
    json!({
        "format": "rw-map/0",
        "hunkFormat": "h1",
        "subject": {
            "baseTree": "aaaaaaa", "headTree": "bbbbbbb",
            "base": "1111111", "head": "2222222", "pr": 7
        },
        "provenance": {
            "authors": [
                { "kind": "agent", "model": "example-model", "name": "example-agent" },
                { "kind": "person", "name": "Ada", "futureAuthorField": true }
            ],
            "rwVersion": "0.1.0",
            "createdAt": "2026-12-03T00:00:00Z"
        },
        "root": {
            "id": "root",
            "level": 0,
            "kind": "summary",
            "title": "Retry failed fetches",
            "body": [{ "prose": "Adds a retry loop [[c1]]." }],
            "cites": [{
                "file": "src/fetch.rs",
                "side": "head",
                "blobSha": "3333333",
                "range": [10, 12],
                "quote": "loop {\n",
                "futureAnchorField": "kept"
            }],
            "covers": [],
            "children": [{
                "id": "retry",
                "level": 1,
                "kind": "chapter",
                "title": "Retry logic",
                "body": [
                    { "prose": "The loop [[c1]]." },
                    { "snippet": {
                        "id": "s1",
                        "kind": "linear/issue",
                        "kindVersion": 1,
                        "provider": "linear",
                        "anchors": [{ "node": "retry", "futureField": 1 }, { "claim": 0 }, { "subject": true }],
                        "fallback": { "text": "LIN-123: fetches should retry", "url": "https://example.com/LIN-123", "futureField": 2 },
                        "trust": "reported",
                        "source": { "ref": "LIN-123", "futureField": 3 },
                        "visibility": "private",
                        "futureSnippetField": [1, 2, 3]
                    } }
                ],
                "cites": [{
                    "file": "src/fetch.rs",
                    "side": "head",
                    "blobSha": "3333333",
                    "range": [10, 12],
                    "quote": "loop {\n"
                }],
                "covers": ["h1_000102030405060708090a0b0c0d0e0f"],
                "seeAlso": ["h1_ffffffffffffffffffffffffffffffff"],
                "risk": "medium",
                "children": [],
                "futureNodeField": { "nested": true }
            }]
        },
        "unmapped": ["h1_ffffffffffffffffffffffffffffffff"],
        "claims": [{
            "text": "Fetches retry three times",
            "source": "issue",
            "evidence": [],
            "status": "untested"
        }],
        "futureTopLevelField": "kept"
    })
}

#[test]
fn the_bible_shape_parses() {
    let map: RwMap = serde_json::from_value(example_map()).expect("the example map parses");
    assert!(matches!(
        &map.provenance.authors[..],
        [MapAuthor::Agent { model, .. }, MapAuthor::Person { name, .. }]
            if model == "example-model" && name == "Ada"
    ));
    assert_eq!(map.subject.pr, Some(7));
    assert_eq!(map.subject.base_tree, "aaaaaaa");
    assert_eq!(map.subject.head_tree, "bbbbbbb");
    let chapter = &map.root.children[0];
    assert_eq!(chapter.kind, NodeKind::Chapter);
    assert_eq!(chapter.cites[0].range, (10, 12));
    let BodyItem::Snippet(snippet) = &chapter.body[1] else {
        panic!("the chapter's second body item is a snippet");
    };
    assert_eq!(snippet.kind, "linear/issue");
    assert_eq!(snippet.trust, Trust::Reported);
    assert_eq!(snippet.visibility, Visibility::Private);
    assert_eq!(snippet.source.as_ref().and_then(|s| s.reference.as_deref()), Some("LIN-123"));
    assert!(matches!(&snippet.anchors[0], SnippetAnchor::Node { node, .. } if node == "retry"));
    assert!(matches!(&snippet.anchors[1], SnippetAnchor::Claim { claim: 0, .. }));
    assert!(matches!(&snippet.anchors[2], SnippetAnchor::Subject { subject: true, .. }));
}

#[test]
fn unknown_fields_survive_a_round_trip() {
    let original = example_map();
    let map: RwMap = serde_json::from_value(original.clone()).expect("the example map parses");
    let written = serde_json::to_value(&map).expect("a map serializes");
    assert_eq!(written, original, "D-14: unknown fields are preserved on round trips");
}

#[test]
fn a_malformed_hunk_id_is_rejected() {
    let mut map = example_map();
    map["unmapped"] = json!(["h1_not-a-hunk-id"]);
    assert!(serde_json::from_value::<RwMap>(map).is_err());
}

/// D-35: a map needs no model. A person can write one, and RW computes the
/// starting map from the diff alone.
#[test]
fn a_map_can_be_written_without_a_model() {
    for authors in [
        json!([{ "kind": "person", "name": "Ada" }]),
        json!([{ "kind": "rw" }]),
        json!([{ "kind": "rw", "model": "example-model", "promptHash": "abc123" }]),
    ] {
        let mut map = example_map();
        map["provenance"]["authors"] = authors.clone();
        let parsed: RwMap = serde_json::from_value(map).expect("the map parses");
        let written = serde_json::to_value(&parsed.provenance.authors).expect("authors serialize");
        assert_eq!(written, authors);
    }
}

#[test]
fn an_author_of_an_unknown_kind_is_rejected() {
    let mut map = example_map();
    map["provenance"]["authors"] = json!([{ "kind": "plugin", "name": "linear" }]);
    assert!(serde_json::from_value::<RwMap>(map).is_err());

    let mut map = example_map();
    map["provenance"]["authors"] = json!([{ "kind": "agent" }]);
    assert!(serde_json::from_value::<RwMap>(map).is_err(), "an agent names its model");
}

/// D-18: a revision names the one it was made from.
#[test]
fn a_revision_names_the_one_it_replaces() {
    let first: RwMap = serde_json::from_value(example_map()).expect("the example map parses");
    assert_eq!(first.provenance.replaces, None);
    let written = serde_json::to_value(&first).expect("a map serializes");
    assert!(written["provenance"].get("replaces").is_none(), "absent, not null");

    let mut edited = example_map();
    let earlier = "m1_000102030405060708090a0b0c0d0e0f";
    edited["provenance"]["replaces"] = json!(earlier);
    let second: RwMap = serde_json::from_value(edited.clone()).expect("the edited map parses");
    assert_eq!(second.provenance.replaces.as_ref().map(|id| id.as_str()), Some(earlier));
    assert_eq!(serde_json::to_value(&second).expect("a map serializes"), edited);

    // An ID in any other shape is not a revision.
    edited["provenance"]["replaces"] = json!("an-earlier-revision");
    assert!(serde_json::from_value::<RwMap>(edited).is_err());
}

/// Level 3 is the source itself, so no node is written at it.
#[test]
fn a_level_past_two_is_rejected() {
    let mut map = example_map();
    map["root"]["children"][0]["level"] = json!(3);
    let error = serde_json::from_value::<RwMap>(map).expect_err("level 3 is not a node's level");
    assert!(error.to_string().contains("level 3 is the source itself"), "{error}");
}
