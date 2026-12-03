//! Writes the JSON Schema for every protocol and map type to
//! `crates/rw-protocol/schema/rw-protocol.schema.json`.
//!
//! Run through `mise run gen`, which also regenerates the TypeScript types.

use std::path::Path;

use rw_protocol::schema::{SCHEMA_PATH, protocol_schema_text};

fn main() -> std::io::Result<()> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(SCHEMA_PATH);
    std::fs::write(&path, protocol_schema_text())?;
    println!("wrote {}", path.display());
    Ok(())
}
