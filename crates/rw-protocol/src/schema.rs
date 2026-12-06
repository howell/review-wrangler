//! JSON Schema export (D-08).
//!
//! One schema document holds every protocol and map type under `$defs`. It is
//! committed at `schema/rw-protocol.schema.json`. The map format's own schema,
//! with a map as its root, is published at `spec/map-v0.schema.json` for other
//! tools to check maps against (D-14). A test fails when a committed file and
//! these types disagree, and `mise run gen` rewrites both.

use schemars::{JsonSchema, SchemaGenerator, generate::SchemaSettings};
use serde_json::{Map, Value, json};

use crate::{brain, comment, diff, event, map, report, rpc, snippets, subject};

/// Where the committed schema lives, relative to this crate.
pub const SCHEMA_PATH: &str = "schema/rw-protocol.schema.json";

/// Where the published schema of the map format lives, relative to this crate.
pub const MAP_SCHEMA_PATH: &str = "../../spec/map-v0.schema.json";

/// The schema document for every protocol and map type.
pub fn protocol_schema() -> Value {
    let mut generator = SchemaGenerator::new(SchemaSettings::draft2020_12());

    // Each root pulls in the types it refers to.
    register::<subject::SubjectSpec>(&mut generator);
    register::<subject::Subject>(&mut generator);
    register::<diff::SubjectDiff>(&mut generator);
    register::<diff::SubjectHunks>(&mut generator);
    register::<rpc::RpcRequest>(&mut generator);
    register::<rpc::RpcResponse>(&mut generator);
    register::<rpc::SubjectParams>(&mut generator);
    register::<map::RwMap>(&mut generator);
    register::<report::MapReport>(&mut generator);
    register::<report::MapRevisions>(&mut generator);
    register::<report::MapView>(&mut generator);
    register::<rpc::MapParams>(&mut generator);
    register::<rpc::SnippetsParams>(&mut generator);
    register::<brain::ReviewerBrain>(&mut generator);
    register::<brain::BrainStatus>(&mut generator);
    register::<brain::BrainParams>(&mut generator);
    register::<comment::Comments>(&mut generator);
    register::<comment::CommentCreateParams>(&mut generator);
    register::<comment::CommentTextParams>(&mut generator);
    register::<comment::CommentResolveParams>(&mut generator);
    register::<snippets::DiffData>(&mut generator);
    register::<snippets::ContextData>(&mut generator);
    register::<snippets::TestData>(&mut generator);
    register::<snippets::ExampleData>(&mut generator);
    register::<snippets::FindingData>(&mut generator);
    register::<snippets::Snippets>(&mut generator);
    register::<event::Event>(&mut generator);

    let definitions = generator.take_definitions(true);
    sort_keys(json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "Review Wrangler protocol",
        "description": "Every type in RW's local protocol, CLI JSON output and map format. Generated from crates/rw-protocol; do not edit.",
        "$defs": definitions,
    }))
}

/// The schema document as the text that is committed: pretty-printed, with
/// sorted keys and a trailing newline.
pub fn protocol_schema_text() -> String {
    as_committed(&protocol_schema())
}

/// The schema of map format v0: a document whose root is a map.
///
/// A map that matches it passes the first of the rules that make a map valid.
/// The other rules need the repository the map describes.
pub fn map_schema() -> Value {
    let generator = SchemaGenerator::new(SchemaSettings::draft2020_12());
    let mut schema = generator.into_root_schema_for::<map::RwMap>().to_value();
    let root = schema.as_object_mut().expect("a schema for a struct is an object");
    root.insert("title".into(), json!("Review Wrangler map, format rw-map/0"));
    root.insert(
        "description".into(),
        json!(
            "A map: RW's reviewable explanation of a change. Generated from crates/rw-protocol; do not edit. Matching this schema is the first of the rules that make a map valid. The others need the repository, and are listed in docs/bible.md under Specifications, Map format v0."
        ),
    );
    sort_keys(schema)
}

/// Where the published schemas of RW's snippet kinds live, relative to this crate.
pub const SNIPPET_SCHEMAS_DIR: &str = "../../spec/snippets";

/// The schema of each built-in snippet kind's `data`, with the file it is
/// published as: `rw-diff-v1.schema.json` for version 1 of `rw/diff`.
pub fn snippet_schemas() -> Vec<(String, String)> {
    fn one<T: JsonSchema>(kind: &str, version: u32) -> (String, String) {
        let generator = SchemaGenerator::new(SchemaSettings::draft2020_12());
        let mut schema = generator.into_root_schema_for::<T>().to_value();
        let root = schema.as_object_mut().expect("a schema for a struct is an object");
        root.insert(
            "title".into(),
            json!(format!("The data of a {kind} snippet, version {version}")),
        );
        let file = format!("{}-v{version}.schema.json", kind.replace('/', "-"));
        (file, as_committed(&sort_keys(schema)))
    }
    vec![
        one::<snippets::DiffData>("rw/diff", 1),
        one::<snippets::ContextData>("rw/context", 1),
        one::<snippets::TestData>("rw/test", 1),
        one::<snippets::ExampleData>("rw/example", 1),
        one::<snippets::FindingData>("rw/finding", 1),
    ]
}

/// The map schema as the text that is committed.
pub fn map_schema_text() -> String {
    as_committed(&map_schema())
}

fn as_committed(schema: &Value) -> String {
    let mut text = serde_json::to_string_pretty(schema).expect("a JSON value always serializes");
    text.push('\n');
    text
}

fn register<T: JsonSchema>(generator: &mut SchemaGenerator) {
    // The returned reference is not needed; the call records the definition.
    let _ = generator.subschema_for::<T>();
}

/// Orders every object's keys, so the output does not depend on whether some
/// dependency turned on serde_json's `preserve_order` feature.
fn sort_keys(value: Value) -> Value {
    match value {
        Value::Object(object) => {
            let mut entries: Vec<(String, Value)> = object.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Object(
                entries
                    .into_iter()
                    .map(|(key, value)| (key, sort_keys(value)))
                    .collect::<Map<_, _>>(),
            )
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sort_keys).collect()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_defines_the_root_types() {
        let schema = protocol_schema();
        let definitions = schema["$defs"].as_object().expect("$defs is an object");
        for name in [
            "SubjectSpec",
            "Subject",
            "SubjectDiff",
            "SubjectHunks",
            "HunkId",
            "RpcRequest",
            "RpcResponse",
            "SubjectParams",
            "RwMap",
            "MapReport",
            "MapNode",
            "Snippet",
            "Anchor",
            "Claim",
            "Evidence",
        ] {
            assert!(definitions.contains_key(name), "schema has no definition for {name}");
        }
    }

    #[test]
    fn the_map_schema_has_a_map_at_its_root() {
        let schema = map_schema();
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["properties"]["format"]["$ref"], "#/$defs/MapFormat");
        let definitions = schema["$defs"].as_object().expect("$defs is an object");
        for name in ["MapNode", "Anchor", "Snippet", "HunkId", "MapRevision"] {
            assert!(definitions.contains_key(name), "the map schema has no definition for {name}");
        }
        // Nothing of the local protocol belongs in the published format.
        assert!(!definitions.contains_key("RpcRequest"));
    }

    #[test]
    fn hunk_ids_carry_their_pattern() {
        let schema = protocol_schema();
        assert_eq!(schema["$defs"]["HunkId"]["pattern"], "^h1_[0-9a-f]{32}$");
    }
}
