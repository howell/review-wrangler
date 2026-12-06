//! What RW's fuzz targets share.
//!
//! The promises a target holds RW to are not written here. They are in the
//! support code of rw-map's tests, which this crate builds as its own module,
//! so that the conformance test holds every case to the same promises on
//! every pull request, with the pinned compiler. See `Conformance::hold`.

#[path = "../../crates/rw-map/tests/support/mod.rs"]
pub mod support;
