//! The committed schemas and the Rust types must agree (D-08).

use std::path::Path;

use rw_protocol::schema::{MAP_SCHEMA_PATH, SCHEMA_PATH, map_schema_text, protocol_schema_text};

fn assert_up_to_date(relative: &str, generated: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    assert!(
        committed == generated,
        "{} is out of date with the types in crates/rw-protocol. Run `mise run gen` and commit the result.",
        path.display()
    );
}

#[test]
fn committed_schema_is_up_to_date() {
    assert_up_to_date(SCHEMA_PATH, &protocol_schema_text());
}

#[test]
fn published_map_schema_is_up_to_date() {
    assert_up_to_date(MAP_SCHEMA_PATH, &map_schema_text());
}
