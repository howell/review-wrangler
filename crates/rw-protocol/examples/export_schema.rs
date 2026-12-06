//! Writes the JSON Schema for every protocol and map type to
//! `crates/rw-protocol/schema/rw-protocol.schema.json`, the schema of the
//! map format to `spec/map-v0.schema.json`, and of each built-in snippet kind
//! to `spec/snippets/`.
//!
//! Run through `mise run gen`, which also regenerates the TypeScript types.

use std::path::Path;

use rw_protocol::schema::{
    MAP_SCHEMA_PATH, SCHEMA_PATH, SNIPPET_SCHEMAS_DIR, map_schema_text, protocol_schema_text,
    snippet_schemas,
};

fn main() -> std::io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![
        (SCHEMA_PATH.to_owned(), protocol_schema_text()),
        (MAP_SCHEMA_PATH.to_owned(), map_schema_text()),
    ];
    for (file, text) in snippet_schemas() {
        files.push((format!("{SNIPPET_SCHEMAS_DIR}/{file}"), text));
    }
    for (path, text) in files {
        let path = root.join(&path);
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        std::fs::write(&path, text)?;
        println!("wrote {}", path.display());
    }
    Ok(())
}
