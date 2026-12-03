//! The committed schema and the Rust types must agree (D-08).

use std::path::Path;

use rw_protocol::schema::{SCHEMA_PATH, protocol_schema_text};

#[test]
fn committed_schema_is_up_to_date() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(SCHEMA_PATH);
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    assert!(
        committed == protocol_schema_text(),
        "{} is out of date with the types in crates/rw-protocol. Run `mise run gen` and commit the result.",
        path.display()
    );
}
