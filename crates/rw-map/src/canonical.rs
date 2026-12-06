//! Canonical JSON (RFC 8785) and map revision IDs.
//!
//! A revision's ID is a hash of the map as canonical JSON, so the same map has
//! the same ID on every machine and keeps it when a tool or a forge reformats
//! the file, and any edit gives a new one.
//!
//! See `docs/bible.md`: D-18 and Specifications → Map format v0, "Revision IDs".

use std::cmp::Ordering;
use std::fmt::Write;

use rw_protocol::MapRevision;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// A JSON value in the canonical form of RFC 8785: members sorted by name, no
/// spacing, and one way to write each string and number.
pub fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, value);
    out
}

/// The revision ID of a map, given as the JSON document it was written as.
///
/// The data of private snippets is left out of the hash. It is stripped when a
/// map is shared, so an author's copy and a reviewer's copy have the same ID.
pub fn revision_of(document: &Value) -> MapRevision {
    let mut shared = document.clone();
    if let Some(root) = shared.get_mut("root") {
        strip_private_data(root);
    }
    let digest = Sha256::digest(canonical_json(&shared).as_bytes());
    let mut prefix = [0; 16];
    prefix.copy_from_slice(&digest[..16]);
    MapRevision::from_digest_prefix(prefix)
}

/// Removes `data` from every snippet marked private, in a node and below it.
///
/// A snippet sits in a node's `body` as `{ "snippet": { … } }`. This reads the
/// document as it is, without requiring it to be a valid map.
pub fn strip_private_data(node: &mut Value) {
    if let Some(body) = node.get_mut("body").and_then(Value::as_array_mut) {
        for item in body {
            let Some(snippet) = item.get_mut("snippet").and_then(Value::as_object_mut) else {
                continue;
            };
            if snippet.get("visibility").and_then(Value::as_str) == Some("private") {
                snippet.remove("data");
            }
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            strip_private_data(child);
        }
    }
}

fn write_value(out: &mut String, value: &Value) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(number) => {
            // RFC 8785 reads every number as an IEEE 754 double, as JavaScript does.
            let number =
                number.as_f64().expect("a JSON number without arbitrary precision is finite");
            write_number(out, number);
        }
        Value::String(text) => write_string(out, text),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_value(out, item);
            }
            out.push(']');
        }
        Value::Object(members) => {
            let mut members: Vec<(&String, &Value)> = members.iter().collect();
            members.sort_by(|a, b| by_utf16(a.0, b.0));
            out.push('{');
            for (index, (name, member)) in members.into_iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_string(out, name);
                out.push(':');
                write_value(out, member);
            }
            out.push('}');
        }
    }
}

/// Orders member names by their UTF-16 code units, as RFC 8785 requires. This
/// differs from byte order for characters outside the Basic Multilingual Plane.
fn by_utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// Writes a string as `JSON.stringify` does: the two-character escapes where
/// JSON has them, `\u00xx` for other control characters, and everything else
/// as it is.
fn write_string(out: &mut String, text: &str) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if control < '\u{20}' => {
                write!(out, "\\u{:04x}", control as u32).expect("writing to a String cannot fail");
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

/// Writes a number as ECMAScript's `Number.prototype.toString` does, which is
/// what RFC 8785 specifies: the shortest digits that read back as the same
/// double, as a plain decimal from 1e-6 up to 1e21 and with an exponent beyond.
///
/// Rust's own formatting is not used. Where two shortest forms are equally
/// near, ECMAScript takes the even digit and Rust the upper one.
fn write_number(out: &mut String, number: f64) {
    out.push_str(ryu_js::Buffer::new().format_finite(number));
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn number(bits: u64) -> String {
        let mut out = String::new();
        write_number(&mut out, f64::from_bits(bits));
        out
    }

    /// The table in RFC 8785, appendix B: a double by its bits, and how it is written.
    #[test]
    fn numbers_are_written_as_the_rfc_lists_them() {
        for (bits, expected) in [
            (0x0000_0000_0000_0000, "0"),
            (0x8000_0000_0000_0000, "0"),
            (0x0000_0000_0000_0001, "5e-324"),
            (0x8000_0000_0000_0001, "-5e-324"),
            (0x7fef_ffff_ffff_ffff, "1.7976931348623157e+308"),
            (0xffef_ffff_ffff_ffff, "-1.7976931348623157e+308"),
            (0x4340_0000_0000_0000, "9007199254740992"),
            (0xc340_0000_0000_0000, "-9007199254740992"),
            (0x4430_0000_0000_0000, "295147905179352830000"),
            (0x44b5_2d02_c7e1_4af5, "9.999999999999997e+22"),
            (0x44b5_2d02_c7e1_4af6, "1e+23"),
            (0x44b5_2d02_c7e1_4af7, "1.0000000000000001e+23"),
            (0x444b_1ae4_d6e2_ef4e, "999999999999999700000"),
            (0x444b_1ae4_d6e2_ef4f, "999999999999999900000"),
            (0x444b_1ae4_d6e2_ef50, "1e+21"),
            (0x3eb0_c6f7_a0b5_ed8c, "9.999999999999997e-7"),
            (0x3eb0_c6f7_a0b5_ed8d, "0.000001"),
            (0x41b3_de43_5555_5553, "333333333.3333332"),
            (0x41b3_de43_5555_5554, "333333333.33333325"),
            (0x41b3_de43_5555_5555, "333333333.3333333"),
            (0x41b3_de43_5555_5556, "333333333.3333334"),
            (0x41b3_de43_5555_5557, "333333333.33333343"),
            (0xbecb_f647_612f_3696, "-0.0000033333333333333333"),
            (0x4314_3ff3_c1cb_0959, "1424953923781206.2"),
        ] {
            assert_eq!(number(bits), expected, "for the double {bits:#018x}");
        }
    }

    #[test]
    fn an_integer_past_what_a_double_holds_is_written_as_the_double() {
        // 2^53 + 1 is not a double. JavaScript reads it as 2^53, and so does this.
        let value: Value = serde_json::from_str("9007199254740993").expect("valid JSON");
        assert_eq!(canonical_json(&value), "9007199254740992");
        let value: Value = serde_json::from_str("1.0").expect("valid JSON");
        assert_eq!(canonical_json(&value), "1");
        let value: Value = serde_json::from_str("-0").expect("valid JSON");
        assert_eq!(canonical_json(&value), "0");
    }

    /// The example in RFC 8785, section 3.2.2.2.
    #[test]
    fn strings_are_escaped_as_the_rfc_shows() {
        let value = json!("\u{20ac}$\u{0f}\nA'B\"\\\\\"/");
        assert_eq!(canonical_json(&value), "\"\u{20ac}$\\u000f\\nA'B\\\"\\\\\\\\\\\"/\"");
        let value = json!("\u{08}\u{0c}\r\t\u{7f}\u{1f}");
        assert_eq!(canonical_json(&value), "\"\\b\\f\\r\\t\u{7f}\\u001f\"");
    }

    /// The example in RFC 8785, section 3.2.3: members are ordered by UTF-16
    /// code units, so U+1F600 (a surrogate pair) sorts before U+FB33.
    #[test]
    fn members_are_ordered_by_utf16_code_units() {
        let value = json!({
            "\u{20ac}": "Euro Sign",
            "\r": "Carriage Return",
            "\u{fb33}": "Hebrew Letter Dalet With Dagesh",
            "1": "One",
            "\u{1f600}": "Emoji: Grinning Face",
            "\u{80}": "Control",
            "\u{f6}": "Latin Small Letter O With Diaeresis"
        });
        let written = canonical_json(&value);
        let order: Vec<&str> = [
            "Carriage Return",
            "One",
            "Control",
            "Latin Small Letter O With Diaeresis",
            "Euro Sign",
            "Emoji: Grinning Face",
            "Hebrew Letter Dalet With Dagesh",
        ]
        .to_vec();
        let mut last = 0;
        for name in order {
            let at = written.find(name).expect("every member is written");
            assert!(at >= last, "`{name}` is out of order in {written}");
            last = at;
        }
    }

    /// The numbers of the sample object in RFC 8785, section 3.2.2.
    #[test]
    fn numbers_lose_their_spelling() {
        let value: Value = serde_json::from_str(
            "[333333333.33333329, 1E30, 4.50, 2e-3, 0.000000000000000000000000001]",
        )
        .expect("valid JSON");
        assert_eq!(canonical_json(&value), "[333333333.3333333,1e+30,4.5,0.002,1e-27]");
    }

    #[test]
    fn a_whole_object_has_no_spacing_and_sorted_members() {
        let value: Value =
            serde_json::from_str(r#"{ "b": [ 1, { "z": null, "a": true } ], "a": "x", "c": { } }"#)
                .expect("valid JSON");
        assert_eq!(canonical_json(&value), r#"{"a":"x","b":[1,{"a":true,"z":null}],"c":{}}"#);
    }

    #[test]
    fn a_revision_id_ignores_formatting_and_notices_any_edit() {
        let map =
            json!({ "format": "rw-map/0", "root": { "title": "A", "body": [], "children": [] } });
        let reordered: Value = serde_json::from_str(
            r#"{ "root": { "children": [], "body": [], "title": "A" }, "format": "rw-map/0" }"#,
        )
        .expect("valid JSON");
        assert_eq!(revision_of(&map), revision_of(&reordered));

        let mut edited = map.clone();
        edited["root"]["title"] = json!("B");
        assert_ne!(revision_of(&map), revision_of(&edited));
        assert!(revision_of(&map).as_str().starts_with("m1_"));
    }

    #[test]
    fn a_revision_id_leaves_out_the_data_of_private_snippets() {
        let with = |visibility: &str, data: Option<Value>| {
            let mut snippet =
                json!({ "id": "s1", "kind": "linear/issue", "visibility": visibility });
            if let Some(data) = data {
                snippet["data"] = data;
            }
            json!({ "root": { "body": [], "children": [
                { "body": [{ "prose": "text" }, { "snippet": snippet }], "children": [] }
            ] } })
        };
        // Private: the data is not part of the ID, so a shared copy agrees.
        assert_eq!(
            revision_of(&with("private", Some(json!({ "title": "secret" })))),
            revision_of(&with("private", None))
        );
        // Shareable: the data is part of the map.
        assert_ne!(
            revision_of(&with("shareable", Some(json!({ "title": "a" })))),
            revision_of(&with("shareable", Some(json!({ "title": "b" }))))
        );
    }
}
