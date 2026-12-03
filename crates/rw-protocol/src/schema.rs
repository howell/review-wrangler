//! JSON Schema export (D-08).
//!
//! One schema document holds every protocol and map type under `$defs`. It is
//! committed at `schema/rw-protocol.schema.json`; a test fails when the
//! committed file and these types disagree, and `mise run gen` rewrites it.
//! Milestone M1 publishes the map format's schema under `spec/`.

use schemars::{JsonSchema, SchemaGenerator, generate::SchemaSettings};
use serde_json::{Map, Value, json};

use crate::{diff, map, rpc, subject};

/// Where the committed schema lives, relative to this crate.
pub const SCHEMA_PATH: &str = "schema/rw-protocol.schema.json";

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
    let mut text =
        serde_json::to_string_pretty(&protocol_schema()).expect("a JSON value always serializes");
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
            "MapNode",
            "Snippet",
            "Anchor",
            "Claim",
            "Evidence",
        ] {
            assert!(
                definitions.contains_key(name),
                "schema has no definition for {name}"
            );
        }
    }

    #[test]
    fn hunk_ids_carry_their_pattern() {
        let schema = protocol_schema();
        assert_eq!(schema["$defs"]["HunkId"]["pattern"], "^h1_[0-9a-f]{32}$");
    }
}
