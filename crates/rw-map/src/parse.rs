//! Reading a map from bytes: the first of the rules that make a map valid.
//!
//! A map can come from a stranger (D-26), so reading one is strict and its
//! cost is bounded: a size limit, no member named twice in one object, and a
//! nesting depth that the JSON parser caps.

use rw_protocol::{MapProblem, RwMap};
use serde::Deserialize;
use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};

/// The largest map RW reads, in bytes. A map for ten thousand hunks is well
/// under a megabyte.
pub const MAX_MAP_BYTES: usize = 16 * 1024 * 1024;

/// A map that matches the format.
#[derive(Debug, Clone)]
pub struct Parsed {
    /// The map as the JSON document it was written as. Its revision ID is
    /// computed from this, so that nothing RW's own types leave out or spell
    /// differently can change it.
    pub document: Value,
    pub map: RwMap,
}

/// Reads a map. On failure, returns the one problem that stopped it.
pub fn parse(text: &[u8]) -> Result<Parsed, Box<MapProblem>> {
    let document = parse_document(text)?;
    let map = read_map(&document)?;
    Ok(Parsed { document, map })
}

/// Reads bytes as one JSON document, strictly.
pub fn parse_document(text: &[u8]) -> Result<Value, Box<MapProblem>> {
    if text.len() > MAX_MAP_BYTES {
        return Err(problem(
            "too-large",
            String::new(),
            format!(
                "the map is {} bytes, and RW reads maps of up to {MAX_MAP_BYTES} bytes",
                text.len()
            ),
            None,
        ));
    }
    match serde_json::from_slice::<Strict>(text) {
        Ok(Strict(document)) => Ok(document),
        Err(error) => {
            let duplicate = error.to_string().contains(DUPLICATE);
            Err(problem(
                if duplicate { "duplicate-member" } else { "not-json" },
                String::new(),
                format!("the map is not valid JSON: {error}"),
                duplicate.then(|| {
                    "Give each member of an object one value. Tools disagree about which of two they keep.".to_owned()
                }),
            ))
        }
    }
}

/// Reads a JSON document as a map, by RW's own types.
pub fn read_map(document: &Value) -> Result<RwMap, Box<MapProblem>> {
    // JSON has one kind of number, so `2.0` is as good a level as `2`.
    let whole = with_whole_numbers(document);
    serde_path_to_error::deserialize::<_, RwMap>(&whole).map_err(|error| {
        let at = pointer(error.path());
        let message = explain(&error.inner().to_string());
        problem("format", at, message, None)
    })
}

fn problem(code: &str, at: String, message: String, fix: Option<String>) -> Box<MapProblem> {
    Box::new(MapProblem { rule: 1, code: code.to_owned(), at, message, fix })
}

/// A message from the reader, in the words of the format, not of the code
/// that reads it.
fn explain(message: &str) -> String {
    if message.contains("untagged enum SnippetAnchor") {
        return "a snippet's anchor is one of: lines of code, with `file`, `side`, `blobSha`, `range` and `quote`; `{\"node\": \"<a node's id>\"}`; `{\"claim\": <index>}`; or `{\"subject\": true}`".to_owned();
    }
    if let Some(name) =
        message.strip_prefix("missing field `").and_then(|rest| rest.strip_suffix('`'))
    {
        return format!("the member `{name}` is missing");
    }
    let Some((found, expected)) = message.split_once(", expected ") else {
        return message.to_owned();
    };
    let expected = match expected {
        "u8" => "0, 1 or 2",
        "u32" | "u64" => "a whole number, 0 or more",
        "a tuple of size 2" => "two line numbers, such as [10, 14]",
        "a sequence" => "a list",
        "a string" => "text",
        other if other.starts_with("struct ") || other.contains("enum ") || other == "a map" => {
            "an object"
        }
        other => other,
    };
    // What was found is named by its first words. The rest is the value
    // itself, which is the map's own text and stays as it is.
    let found = found.strip_prefix("invalid type: ").unwrap_or(found);
    let found = found.strip_prefix("invalid value: ").unwrap_or(found);
    let found = [
        ("unknown variant ", ""),
        ("floating point ", "the number "),
        ("integer ", "the number "),
        ("string ", "the text "),
        ("boolean ", ""),
        ("invalid length ", "a list of "),
        ("sequence", "a list"),
        ("map", "an object"),
        ("null", "nothing"),
        ("unit value", "nothing"),
    ]
    .iter()
    .find_map(|(theirs, ours)| found.strip_prefix(theirs).map(|rest| format!("{ours}{rest}")))
    .unwrap_or_else(|| found.to_owned());
    format!("found {found} where the format expects {expected}")
}

/// A path through the map as a JSON Pointer (RFC 6901).
fn pointer(path: &serde_path_to_error::Path) -> String {
    use serde_path_to_error::Segment;
    let mut pointer = String::new();
    for segment in path {
        match segment {
            Segment::Seq { index } => pointer.push_str(&format!("/{index}")),
            // An item of a node's body is written `{ "<variant>": … }`, so the
            // variant is a member name like any other.
            Segment::Map { key } | Segment::Enum { variant: key } => {
                pointer.push('/');
                pointer.push_str(&escape_pointer(key));
            }
            Segment::Unknown => {}
        }
    }
    pointer
}

/// One member name as a JSON Pointer writes it.
pub fn escape_pointer(name: &str) -> String {
    name.replace('~', "~0").replace('/', "~1")
}

/// The same document with every number that has no fractional part held as an
/// integer, which is how RW's types expect a count or a line number.
fn with_whole_numbers(value: &Value) -> Value {
    match value {
        Value::Number(number) => {
            let whole = number.as_f64().filter(|float| {
                !number.is_i64()
                    && !number.is_u64()
                    && float.fract() == 0.0
                    && float.abs() <= 9_007_199_254_740_992.0
            });
            match whole {
                Some(float) if float < 0.0 => Value::Number(Number::from(float as i64)),
                Some(float) => Value::Number(Number::from(float as u64)),
                None => value.clone(),
            }
        }
        Value::Array(items) => Value::Array(items.iter().map(with_whole_numbers).collect()),
        Value::Object(members) => Value::Object(
            members
                .iter()
                .map(|(name, member)| (name.clone(), with_whole_numbers(member)))
                .collect(),
        ),
        other => other.clone(),
    }
}

const DUPLICATE: &str = "appears twice in one object";

/// A JSON value read strictly: an object that names a member twice is an
/// error. `serde_json::Value` keeps the last of two and says nothing, and
/// another tool may keep the first, so the two would read different maps.
struct Strict(Value);

impl<'de> Deserialize<'de> for Strict {
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(StrictVisitor).map(Strict)
    }
}

struct StrictVisitor;

impl<'de> Visitor<'de> for StrictVisitor {
    type Value = Value;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(Value::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(Value::Number(value.into()))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(Value::Number(value.into()))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Value, E> {
        Number::from_f64(value).map(Value::Number).ok_or_else(|| E::custom("a number is finite"))
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(Value::String(value.to_owned()))
    }

    fn visit_string<E>(self, value: String) -> Result<Value, E> {
        Ok(Value::String(value))
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut items = Vec::new();
        while let Some(Strict(item)) = seq.next_element()? {
            items.push(item);
        }
        Ok(Value::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut members = Map::new();
        while let Some(name) = map.next_key::<String>()? {
            if members.contains_key(&name) {
                return Err(de::Error::custom(format!("the member `{name}` {DUPLICATE}")));
            }
            let Strict(member) = map.next_value()?;
            members.insert(name, member);
        }
        Ok(Value::Object(members))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn minimal() -> Value {
        json!({
            "format": "rw-map/0",
            "hunkFormat": "h1",
            "subject": { "baseTree": "a", "headTree": "b", "base": "c", "head": "d" },
            "provenance": {
                "authors": [{ "kind": "person", "name": "Ada" }],
                "rwVersion": "0.1.0",
                "createdAt": "2026-12-05T00:00:00Z"
            },
            "root": {
                "id": "root", "level": 0, "kind": "summary", "title": "A change",
                "body": [], "cites": [], "covers": [],
                "children": [{
                    "id": "one", "level": 1, "kind": "chapter", "title": "One",
                    "body": [{ "prose": "Text [[c1]]." }],
                    "cites": [{ "file": "a.txt", "side": "head", "blobSha": "e", "range": [1, 2], "quote": "x" }],
                    "covers": [], "children": []
                }]
            },
            "unmapped": [],
            "claims": []
        })
    }

    fn failure(document: &Value) -> MapProblem {
        *parse(document.to_string().as_bytes()).expect_err("the map does not match the format")
    }

    #[test]
    fn a_map_in_the_format_is_read() {
        let parsed = parse(minimal().to_string().as_bytes()).expect("the map matches the format");
        assert_eq!(parsed.map.root.children[0].title, "One");
        assert_eq!(parsed.document, minimal());
    }

    #[test]
    fn a_problem_says_where_in_the_map_it_is() {
        let mut map = minimal();
        map["root"]["children"][0]["cites"][0]["range"] = json!("1-2");
        let problem = failure(&map);
        assert_eq!((problem.rule, problem.code.as_str()), (1, "format"));
        assert_eq!(problem.at, "/root/children/0/cites/0/range");

        let mut map = minimal();
        map["root"]["children"][0]["body"][0] = json!({ "prose": 7 });
        assert_eq!(failure(&map).at, "/root/children/0/body/0/prose");

        let mut map = minimal();
        map["root"]["children"][0].as_object_mut().expect("an object").remove("title");
        let problem = failure(&map);
        assert_eq!(problem.at, "/root/children/0");
        assert_eq!(problem.message, "the member `title` is missing");

        let mut map = minimal();
        map["provenance"]["authors"][0] = json!({ "kind": "committee" });
        let problem = failure(&map);
        assert_eq!(problem.at, "/provenance/authors/0/kind");
        assert!(problem.message.contains("`person`"), "{}", problem.message);

        let mut map = minimal();
        map["unmapped"] = json!(["h1_short"]);
        let problem = failure(&map);
        assert_eq!(problem.at, "/unmapped/0");
        assert!(problem.message.contains("is not a hunk ID"), "{}", problem.message);
    }

    #[test]
    fn a_whole_number_may_be_written_with_a_fraction_of_zero() {
        let text = minimal().to_string().replace("\"level\":1", "\"level\":1.0");
        assert!(text.contains("1.0"));
        assert!(parse(text.as_bytes()).is_ok());
        let text = minimal().to_string().replace("\"level\":1", "\"level\":1.5");
        assert!(parse(text.as_bytes()).is_err());
    }

    #[test]
    fn text_that_is_not_json_is_refused_with_its_position() {
        let problem = *parse(b"{ \"format\": ").expect_err("not JSON");
        assert_eq!((problem.rule, problem.code.as_str()), (1, "not-json"));
        assert!(problem.message.contains("line 1"), "{}", problem.message);
        assert!(parse(b"").is_err());
        assert!(parse(b"{} trailing").is_err());
    }

    #[test]
    fn a_member_named_twice_is_refused() {
        let text = minimal().to_string().replace(
            "\"unmapped\":[]",
            "\"unmapped\":[],\"unmapped\":[\"h1_000102030405060708090a0b0c0d0e0f\"]",
        );
        let problem = *parse(text.as_bytes()).expect_err("a member named twice");
        assert_eq!(problem.code, "duplicate-member");
        assert!(problem.message.contains("`unmapped`"), "{}", problem.message);
    }

    #[test]
    fn nesting_past_the_parser_limit_is_an_error_not_a_crash() {
        let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
        assert_eq!(parse(deep.as_bytes()).expect_err("too deep").code, "not-json");
    }

    #[test]
    fn a_map_past_the_size_limit_is_not_read() {
        let huge = vec![b' '; MAX_MAP_BYTES + 1];
        assert_eq!(parse(&huge).expect_err("too large").code, "too-large");
    }

    #[test]
    fn pointer_segments_are_escaped() {
        assert_eq!(escape_pointer("a/b~c"), "a~1b~0c");
    }
}
