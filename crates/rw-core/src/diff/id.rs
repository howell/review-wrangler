//! Hunk IDs, format `h1` (D-12; Specifications → Hunk identity).
//!
//! ```text
//! id       = "h1_" + hex(first 16 bytes of SHA-256(preimage))
//! preimage = str("h1") str(old_path) str(new_path) str(old_blob) str(new_blob)
//!            list(removed) list(added) u64(occurrence)
//! str(b)   = u64(len(b)) b            u64 = 8 bytes, big-endian
//! list(xs) = u64(count) str(x)...
//! ```
//!
//! The hunk that records a change of file mode has no lines and occurrence 0,
//! and its preimage goes on with `str(old_mode) str(new_mode)`: the two modes
//! as six octal digits in ASCII.
//!
//! This is a contract: maps and ledgers name hunks by these IDs. Any change to
//! the encoding is a new hunk format.

use rw_protocol::{HUNK_FORMAT, HunkId};
use sha2::{Digest, Sha256};

/// Everything that goes into a hunk's ID.
#[derive(Debug, Clone, Copy)]
pub struct HunkIdentity<'a> {
    /// The path at base as git stores it. Empty when the file was added.
    pub old_path: &'a [u8],
    /// The path at head. Empty when the file was deleted.
    pub new_path: &'a [u8],
    /// The blob ID at base in lowercase hex. Empty when the file was added.
    pub old_blob: &'a str,
    /// The blob ID at head in lowercase hex. Empty when the file was deleted.
    pub new_blob: &'a str,
    /// The removed lines in file order, each with its terminator.
    pub removed: &'a [&'a [u8]],
    /// The added lines in file order, each with its terminator.
    pub added: &'a [&'a [u8]],
    /// How many earlier hunks of the same file pair remove and add exactly the same lines.
    pub occurrence: u64,
    /// For the hunk that records a change of file mode: the mode at base and
    /// at head. `None` for every other hunk.
    pub modes: Option<(u32, u32)>,
}

/// The bytes that are hashed to make a hunk's ID.
pub fn preimage(identity: &HunkIdentity<'_>) -> Vec<u8> {
    let mut bytes = Vec::new();
    put_str(&mut bytes, HUNK_FORMAT.as_bytes());
    put_str(&mut bytes, identity.old_path);
    put_str(&mut bytes, identity.new_path);
    put_str(&mut bytes, identity.old_blob.as_bytes());
    put_str(&mut bytes, identity.new_blob.as_bytes());
    put_list(&mut bytes, identity.removed);
    put_list(&mut bytes, identity.added);
    put_u64(&mut bytes, identity.occurrence);
    if let Some((old_mode, new_mode)) = identity.modes {
        put_str(&mut bytes, format!("{old_mode:06o}").as_bytes());
        put_str(&mut bytes, format!("{new_mode:06o}").as_bytes());
    }
    bytes
}

/// The ID of a hunk.
pub fn hunk_id(identity: &HunkIdentity<'_>) -> HunkId {
    let digest = Sha256::digest(preimage(identity));
    let mut prefix = [0; 16];
    prefix.copy_from_slice(&digest[..16]);
    HunkId::from_digest_prefix(prefix)
}

fn put_u64(bytes: &mut Vec<u8>, value: u64) {
    bytes.extend_from_slice(&value.to_be_bytes());
}

fn put_str(bytes: &mut Vec<u8>, value: &[u8]) {
    put_u64(bytes, value.len() as u64);
    bytes.extend_from_slice(value);
}

fn put_list(bytes: &mut Vec<u8>, values: &[&[u8]]) {
    put_u64(bytes, values.len() as u64);
    for value in values {
        put_str(bytes, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD_BLOB: &str = "1111111111111111111111111111111111111111";
    const NEW_BLOB: &str = "2222222222222222222222222222222222222222";

    fn example<'a>(removed: &'a [&'a [u8]], added: &'a [&'a [u8]]) -> HunkIdentity<'a> {
        HunkIdentity {
            old_path: b"src/a.txt",
            new_path: b"src/a.txt",
            old_blob: OLD_BLOB,
            new_blob: NEW_BLOB,
            removed,
            added,
            occurrence: 0,
            modes: None,
        }
    }

    /// The worked example in the Bible, Specifications → Hunk identity. Its
    /// preimage and ID were computed by hand, outside this code.
    #[test]
    fn matches_the_test_vector_in_the_bible() {
        let removed: [&[u8]; 1] = [b"b\n"];
        let added: [&[u8]; 2] = [b"B\n", b"c\n"];
        let identity = example(&removed, &added);

        let expected_preimage = [
            "0000000000000002",
            "6831", // "h1"
            "0000000000000009",
            "7372632f612e747874", // "src/a.txt"
            "0000000000000009",
            "7372632f612e747874", // "src/a.txt"
            "0000000000000028",
            &"31".repeat(40), // old blob ID
            "0000000000000028",
            &"32".repeat(40), // new blob ID
            "0000000000000001",
            "0000000000000002",
            "620a", // removed: "b\n"
            "0000000000000002",
            "0000000000000002",
            "420a", // added: "B\n",
            "0000000000000002",
            "630a",             //        "c\n"
            "0000000000000000", // occurrence
        ]
        .concat();
        assert_eq!(hex(&preimage(&identity)), expected_preimage);
        assert_eq!(hunk_id(&identity).as_str(), "h1_fe719e5790a33335eae9e8c88b173eae");
    }

    /// The second worked example in the Bible: a file made executable, its
    /// content unchanged. Its ID was computed outside this code.
    #[test]
    fn a_change_of_mode_matches_the_test_vector_in_the_bible() {
        let identity = HunkIdentity {
            old_path: b"run.sh",
            new_path: b"run.sh",
            old_blob: OLD_BLOB,
            new_blob: OLD_BLOB,
            removed: &[],
            added: &[],
            occurrence: 0,
            modes: Some((0o100644, 0o100755)),
        };
        let expected_preimage = [
            "0000000000000002",
            "6831", // "h1"
            "0000000000000006",
            "72756e2e7368", // "run.sh"
            "0000000000000006",
            "72756e2e7368", // "run.sh"
            "0000000000000028",
            &"31".repeat(40), // old blob ID
            "0000000000000028",
            &"31".repeat(40),   // new blob ID, the same
            "0000000000000000", // no removed lines
            "0000000000000000", // no added lines
            "0000000000000000", // occurrence
            "0000000000000006",
            "313030363434", // "100644"
            "0000000000000006",
            "313030373535", // "100755"
        ]
        .concat();
        assert_eq!(hex(&preimage(&identity)), expected_preimage);
        assert_eq!(hunk_id(&identity).as_str(), "h1_8a394a70a4dda61c8388e403a3cf274a");

        // Without the modes it is the ID of a hunk with no lines, which is
        // another hunk: a pure rename or a binary file has that one.
        let no_modes = HunkIdentity { modes: None, ..identity };
        assert_ne!(hunk_id(&no_modes), hunk_id(&identity));
        // The direction of the change matters.
        let back = HunkIdentity { modes: Some((0o100755, 0o100644)), ..identity };
        assert_ne!(hunk_id(&back), hunk_id(&identity));
    }

    #[test]
    fn every_field_changes_the_id() {
        let removed: [&[u8]; 1] = [b"b\n"];
        let added: [&[u8]; 1] = [b"B\n"];
        let base = example(&removed, &added);
        let base_id = hunk_id(&base);

        let other_removed: [&[u8]; 1] = [b"x\n"];
        let other_added: [&[u8]; 1] = [b"X\n"];
        let variants = [
            HunkIdentity { old_path: b"src/b.txt", ..base },
            HunkIdentity { new_path: b"src/b.txt", ..base },
            HunkIdentity { old_blob: NEW_BLOB, ..base },
            HunkIdentity { new_blob: OLD_BLOB, ..base },
            HunkIdentity { removed: &other_removed, ..base },
            HunkIdentity { added: &other_added, ..base },
            HunkIdentity { occurrence: 1, ..base },
        ];
        for variant in &variants {
            assert_ne!(hunk_id(variant), base_id, "{variant:?}");
        }
    }

    #[test]
    fn line_boundaries_and_sides_are_part_of_the_id() {
        // The same bytes split differently, or moved between removed and
        // added, are different hunks. Length prefixes keep them apart.
        let one: [&[u8]; 1] = [b"ab\ncd\n"];
        let two: [&[u8]; 2] = [b"ab\n", b"cd\n"];
        let none: [&[u8]; 0] = [];
        assert_ne!(hunk_id(&example(&one, &none)), hunk_id(&example(&two, &none)));
        assert_ne!(hunk_id(&example(&two, &none)), hunk_id(&example(&none, &two)));

        let first: [&[u8]; 1] = [b"ab\n"];
        let second: [&[u8]; 1] = [b"cd\n"];
        assert_ne!(hunk_id(&example(&two, &none)), hunk_id(&example(&first, &second)));
    }

    #[test]
    fn terminators_are_part_of_the_id() {
        let none: [&[u8]; 0] = [];
        let lf: [&[u8]; 1] = [b"a\n"];
        let crlf: [&[u8]; 1] = [b"a\r\n"];
        let bare: [&[u8]; 1] = [b"a"];
        let ids = [
            hunk_id(&example(&none, &lf)),
            hunk_id(&example(&none, &crlf)),
            hunk_id(&example(&none, &bare)),
        ];
        assert_ne!(ids[0], ids[1]);
        assert_ne!(ids[0], ids[2]);
        assert_ne!(ids[1], ids[2]);
    }

    #[test]
    fn a_hunk_with_no_lines_has_an_id() {
        let none: [&[u8]; 0] = [];
        let rename = HunkIdentity {
            old_path: b"old.txt",
            new_path: b"new.txt",
            old_blob: OLD_BLOB,
            new_blob: OLD_BLOB,
            removed: &none,
            added: &none,
            occurrence: 0,
            modes: None,
        };
        let id = hunk_id(&rename);
        assert!(HunkId::new(id.as_str()).is_ok());
        assert_ne!(id, hunk_id(&HunkIdentity { new_path: b"other.txt", ..rename }));
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}
