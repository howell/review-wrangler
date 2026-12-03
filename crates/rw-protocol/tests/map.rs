//! Map format v0 (draft): the shape in the Bible parses, and unknown fields survive.

use rw_protocol::map::{BodyItem, MapAuthor, NodeKind, RwMap, SnippetAnchor, Trust, Visibility};
use serde_json::{Value, json};

fn example_map() -> Value {
    json!({
        "format": "rw-map/0",
        "hunkFormat": "h1",
        "subject": { "base": "1111111", "head": "2222222", "pr": 7 },
        "provenance": {
            "author": "authoring-agent",
            "model": "example-model",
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
                "quote": "loop {\n"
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
                        "anchors": [{ "node": "retry" }, { "claim": 0 }, { "subject": true }],
                        "fallback": { "text": "LIN-123: fetches should retry", "url": "https://example.com/LIN-123" },
                        "trust": "reported",
                        "source": { "ref": "LIN-123" },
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
    assert_eq!(map.provenance.author, MapAuthor::AuthoringAgent);
    assert_eq!(map.subject.pr, Some(7));
    let chapter = &map.root.children[0];
    assert_eq!(chapter.kind, NodeKind::Chapter);
    assert_eq!(chapter.cites[0].range, (10, 12));
    let BodyItem::Snippet(snippet) = &chapter.body[1] else {
        panic!("the chapter's second body item is a snippet");
    };
    assert_eq!(snippet.kind, "linear/issue");
    assert_eq!(snippet.trust, Trust::Reported);
    assert_eq!(snippet.visibility, Visibility::Private);
    assert_eq!(
        snippet.source.as_ref().and_then(|s| s.reference.as_deref()),
        Some("LIN-123")
    );
    assert_eq!(
        snippet.anchors[0],
        SnippetAnchor::Node {
            node: "retry".into()
        }
    );
    assert_eq!(snippet.anchors[1], SnippetAnchor::Claim { claim: 0 });
    assert_eq!(snippet.anchors[2], SnippetAnchor::Subject { subject: true });
}

#[test]
fn unknown_fields_survive_a_round_trip() {
    let original = example_map();
    let map: RwMap = serde_json::from_value(original.clone()).expect("the example map parses");
    let written = serde_json::to_value(&map).expect("a map serializes");
    assert_eq!(
        written, original,
        "D-14: unknown fields are preserved on round trips"
    );
}

#[test]
fn a_malformed_hunk_id_is_rejected() {
    let mut map = example_map();
    map["unmapped"] = json!(["h1_not-a-hunk-id"]);
    assert!(serde_json::from_value::<RwMap>(map).is_err());
}
