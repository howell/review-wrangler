//! Writes the JSON Schema for every protocol and map type to
//! `crates/rw-protocol/schema/rw-protocol.schema.json`, and the schema of the
//! map format to `spec/map-v0.schema.json`.
//!
//! Run through `mise run gen`, which also regenerates the TypeScript types.

use std::path::Path;

use rw_protocol::schema::{MAP_SCHEMA_PATH, SCHEMA_PATH, map_schema_text, protocol_schema_text};

fn main() -> std::io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (path, text) in
        [(SCHEMA_PATH, protocol_schema_text()), (MAP_SCHEMA_PATH, map_schema_text())]
    {
        let path = root.join(path);
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        std::fs::write(&path, text)?;
        println!("wrote {}", path.display());
    }
    Ok(())
}
