//! Writes what the map fuzzer starts from, out of the conformance suite.
//!
//! - **Seeds:** every case, as the bytes RW is handed. A case that breaks
//!   one rule takes the fuzzer straight to the code that checks that rule.
//! - **A dictionary:** every member name and short text the cases hold, so
//!   that the fuzzer tries the words of the format and not only bytes.
//!
//! Both are written afresh on each run, so neither can fall behind the suite.
//!
//! Usage: `cargo run --example seeds -- <directory for seeds> <dictionary file>`

use std::collections::BTreeSet;
use std::path::PathBuf;

use rw_fuzz::support::Conformance;
use serde_json::Value;

/// Texts longer than this are prose and quotes, which are no words of the format.
const LONGEST_WORD: usize = 48;

fn main() {
    let mut arguments = std::env::args_os().skip(1).map(PathBuf::from);
    let (Some(seeds), Some(dictionary)) = (arguments.next(), arguments.next()) else {
        panic!("usage: seeds <directory for seeds> <dictionary file>");
    };
    std::fs::create_dir_all(&seeds).expect("the directory can be made");

    let conformance = Conformance::build();
    let mut words = BTreeSet::new();
    for case in &conformance.suite.cases {
        let text = conformance.text_of(case);
        if let Ok(document) = serde_json::from_slice::<Value>(&text) {
            collect(&document, &mut words);
        }
        std::fs::write(seeds.join(&case.name), text).expect("a seed can be written");
    }
    let entries: Vec<String> = words.iter().map(|word| entry(word)).collect();
    std::fs::write(&dictionary, entries.join("\n") + "\n").expect("the dictionary can be written");
    println!(
        "{} seeds are in {}, and {} words in {}.",
        conformance.suite.cases.len(),
        seeds.display(),
        words.len(),
        dictionary.display()
    );
}

/// Every member name and short text in a document.
fn collect(value: &Value, words: &mut BTreeSet<String>) {
    match value {
        Value::String(text) if text.len() <= LONGEST_WORD => {
            words.insert(text.clone());
        }
        Value::Array(items) => items.iter().for_each(|item| collect(item, words)),
        Value::Object(members) => {
            for (name, member) in members {
                words.insert(name.clone());
                collect(member, words);
            }
        }
        _ => {}
    }
}

/// One line of a libFuzzer dictionary: the word as JSON writes it, quotes
/// included, inside the dictionary's own quotes.
fn entry(word: &str) -> String {
    let json = serde_json::to_string(word).expect("a text serializes");
    let mut line = String::from("\"");
    for byte in json.bytes() {
        match byte {
            b'"' => line.push_str("\\\""),
            b'\\' => line.push_str("\\\\"),
            0x20..=0x7e => line.push(char::from(byte)),
            other => line.push_str(&format!("\\x{other:02x}")),
        }
    }
    line.push('"');
    line
}
