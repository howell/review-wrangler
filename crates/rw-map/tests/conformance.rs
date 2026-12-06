//! The public conformance suite in `spec/conformance/`: each map with the
//! verdict a validator must reach and the rule an invalid one breaks.
//!
//! RW's checker is held to every case. So is the published JSON Schema, which
//! another tool would use for the first rule, and a second implementation of
//! the revision ID (Testing RW itself → Harnesses → "Map conformance").

mod support;

use std::collections::BTreeSet;

use rw_map::{Change, GitTrees, NothingHeld, check_map, revision_of};
use rw_protocol::MapReport;
use serde_json::Value;
use support::{Case, Conformance, second_opinions, spec_dir};

fn report_for(conformance: &Conformance, case: &Case) -> MapReport {
    let change = Change { subject: &conformance.subject, files: &conformance.files };
    let mut trees = GitTrees::new(
        &conformance.git,
        &conformance.subject.base.tree,
        &conformance.subject.head.tree,
    );
    check_map(&conformance.text_of(case), &change, &NothingHeld, &mut trees)
        .unwrap_or_else(|error| panic!("case {}: {error}", case.name))
        .report
}

#[test]
fn rw_reaches_the_verdict_each_case_records() {
    let conformance = Conformance::build();
    assert!(conformance.suite.cases.len() >= 70, "the suite is loaded");
    let mut failures = Vec::new();
    let mut names = BTreeSet::new();
    for case in &conformance.suite.cases {
        assert!(names.insert(&case.name), "two cases are named {}", case.name);
        let report = report_for(&conformance, case);
        let said: Vec<String> = report
            .problems
            .iter()
            .map(|problem| {
                format!(
                    "rule {} {} at {}: {}",
                    problem.rule, problem.code, problem.at, problem.message
                )
            })
            .collect();
        if case.valid {
            if !report.valid {
                failures.push(format!(
                    "{}: should be valid, but RW said:\n  {}",
                    case.name,
                    said.join("\n  ")
                ));
            }
            continue;
        }
        let (rule, code) =
            (case.rule.expect("an invalid case names its rule"), case.code.as_deref());
        if report.valid {
            failures
                .push(format!("{}: should break rule {rule}, but RW called it valid", case.name));
            continue;
        }
        // A case breaks one rule, so that is the only rule RW may name.
        let rules: BTreeSet<u8> = report.problems.iter().map(|problem| problem.rule).collect();
        if rules != BTreeSet::from([rule]) {
            failures.push(format!(
                "{}: should break rule {rule} alone, but RW said:\n  {}",
                case.name,
                said.join("\n  ")
            ));
        }
        if let Some(code) = code
            && !report.problems.iter().any(|problem| problem.code == code)
        {
            failures.push(format!(
                "{}: should be reported as `{code}`, but RW said:\n  {}",
                case.name,
                said.join("\n  ")
            ));
        }
        // Every problem says where it is, and that place exists in the map.
        if let Ok(document) = serde_json::from_slice::<Value>(&conformance.text_of(case)) {
            for problem in &report.problems {
                // A missing member is reported at the object that lacks it.
                if document.pointer(&problem.at).is_none() {
                    failures.push(format!(
                        "{}: `{}` is reported at {}, which is not a place in the map",
                        case.name, problem.code, problem.at
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases:\n{}",
        failures.len(),
        conformance.suite.cases.len(),
        failures.join("\n")
    );
}

/// What RW says about each case, word for word. An agent fixes its map from
/// these messages, so a change to one is reviewed like a change to an
/// interface (Testing RW itself → Layers → Snapshots).
#[test]
fn what_rw_says_about_each_case() {
    let conformance = Conformance::build();
    let mut said = String::new();
    for case in &conformance.suite.cases {
        let report = report_for(&conformance, case);
        said.push_str(&format!("## {}\n", case.name));
        if report.valid && report.warnings.is_empty() {
            said.push_str("valid\n");
        }
        for problem in &report.problems {
            said.push_str(&format!(
                "rule {} ({}), at {}\n  {}\n",
                problem.rule,
                problem.code,
                if problem.at.is_empty() { "the map as a whole" } else { &problem.at },
                problem.message
            ));
            if let Some(fix) = &problem.fix {
                said.push_str(&format!("  Fix: {fix}\n"));
            }
        }
        for warning in &report.warnings {
            said.push_str(&format!(
                "warning ({}), at {}\n  {}\n",
                warning.code, warning.at, warning.message
            ));
        }
        said.push('\n');
    }
    insta::assert_snapshot!(said);
}

/// Problems the published schema catches as well as a later rule. For every
/// other case, the schema rejects a map exactly when the map breaks rule 1.
const ALSO_IN_THE_SCHEMA: [&str; 3] = ["kind-not-namespaced", "no-authors", "anchor-to-nothing"];

#[test]
fn the_published_schema_agrees_with_rw_about_the_format() {
    let conformance = Conformance::build();
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(spec_dir().join("map-v0.schema.json")).expect("the schema"),
    )
    .expect("the schema is JSON");
    let validator = jsonschema::validator_for(&schema).expect("the schema is a JSON Schema");

    let mut failures = Vec::new();
    for case in &conformance.suite.cases {
        // Text that is not one JSON document never reaches a schema.
        let Ok(document) = serde_json::from_slice::<Value>(&conformance.text_of(case)) else {
            continue;
        };
        if case.code.as_deref() == Some("duplicate-member") {
            continue;
        }
        let matches = validator.is_valid(&document);
        let breaks_the_format = case.rule == Some(1);
        let either = case.code.as_deref().is_some_and(|code| ALSO_IN_THE_SCHEMA.contains(&code));
        if matches == breaks_the_format && !(either && !matches) {
            let errors: Vec<String> =
                validator.iter_errors(&document).map(|error| error.to_string()).collect();
            failures.push(format!(
                "{}: the schema {} it, and the case {} rule 1 {}",
                case.name,
                if matches { "accepts" } else { "rejects" },
                if breaks_the_format { "breaks" } else { "does not break" },
                errors.join("; ")
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every snippet of one of RW's kinds, in every case, as a JSON value with
/// the kind's name.
fn rw_snippets_in(document: &Value) -> Vec<&Value> {
    fn visit<'a>(node: &'a Value, found: &mut Vec<&'a Value>) {
        for item in node["body"].as_array().into_iter().flatten() {
            let snippet = &item["snippet"];
            if snippet["kind"].as_str().is_some_and(|kind| kind.starts_with("rw/")) {
                found.push(snippet);
            }
        }
        for child in node["children"].as_array().into_iter().flatten() {
            visit(child, found);
        }
    }
    let mut found = Vec::new();
    visit(&document["root"], &mut found);
    found
}

/// The schema published for each of RW's snippet kinds accepts a snippet's
/// data exactly when the kind's provider reads it. Another tool that checks
/// data against `spec/snippets/` then reaches RW's verdict on its shape.
#[test]
fn the_published_snippet_schemas_agree_with_the_providers() {
    let conformance = Conformance::build();
    let mut checked = 0;
    let mut failures = Vec::new();
    for case in &conformance.suite.cases {
        let Ok(document) = serde_json::from_slice::<Value>(&conformance.text_of(case)) else {
            continue;
        };
        for snippet in rw_snippets_in(&document) {
            let kind = snippet["kind"].as_str().expect("a kind");
            let (Some(provider), Some(version)) =
                (rw_snippets::provider_of(kind), snippet["kindVersion"].as_u64())
            else {
                continue;
            };
            let file = format!("snippets/{}-v{version}.schema.json", kind.replace('/', "-"));
            let Ok(text) = std::fs::read_to_string(spec_dir().join(&file)) else { continue };
            let schema: Value = serde_json::from_str(&text).expect("a schema is JSON");
            assert_eq!(
                schema,
                provider.data_schema().clone().tap(|published| {
                    published["title"] = schema["title"].clone();
                }),
                "{file} is the provider's own schema"
            );
            let validator = jsonschema::validator_for(&schema).expect("a JSON Schema");
            // `rw/context` may leave its data out. Every other kind needs it.
            let by_schema = match snippet.get("data") {
                Some(data) => validator.is_valid(data),
                None => kind == "rw/context",
            };
            let Ok(typed) = serde_json::from_value::<rw_protocol::map::Snippet>(snippet.clone())
            else {
                continue;
            };
            let hunks = conformance
                .files
                .iter()
                .flat_map(|file| file.hunks.iter().map(|hunk| hunk.id.clone()))
                .collect();
            let faults = rw_snippets::check(&typed, &rw_snippets::Context { hunks: &hunks });
            let by_provider = !faults.iter().any(|fault| {
                fault.message.starts_with("the data is not what")
                    || fault.message.ends_with("needs `data`")
            });
            checked += 1;
            if by_schema != by_provider {
                failures.push(format!(
                    "{}: {kind} data {}: the schema says {by_schema}, the provider says {by_provider}",
                    case.name,
                    snippet.get("data").map_or_else(|| "(none)".to_owned(), Value::to_string)
                ));
            }
        }
    }
    assert!(checked > 100, "snippets were checked: {checked}");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A value changed in place and handed back, for building one in an expression.
trait Tap: Sized {
    fn tap(mut self, change: impl FnOnce(&mut Self)) -> Self {
        change(&mut self);
        self
    }
}
impl Tap for Value {}

#[test]
fn a_second_implementation_computes_the_same_revision_ids() {
    let conformance = Conformance::build();
    let documents: Vec<Value> = conformance
        .suite
        .cases
        .iter()
        .filter_map(|case| serde_json::from_slice(&conformance.text_of(case)).ok())
        .collect();
    assert!(documents.len() >= 70);
    let theirs = second_opinions(&documents);
    assert_eq!(theirs.len(), documents.len());
    for (document, theirs) in documents.iter().zip(&theirs) {
        assert_eq!(rw_map::canonical_json(document), theirs.canonical);
        assert_eq!(revision_of(document).as_str(), theirs.revision);
    }
    // Distinct maps have distinct IDs.
    let ids: BTreeSet<&str> = theirs.iter().map(|opinion| opinion.revision.as_str()).collect();
    let distinct: BTreeSet<String> = documents.iter().map(rw_map::canonical_json).collect();
    assert_eq!(ids.len(), distinct.len());
}

/// The one ID written down in the Bible, so that the encoding cannot drift
/// without a test saying so.
#[test]
fn the_full_map_has_the_revision_id_the_bible_gives() {
    let text =
        std::fs::read_to_string(spec_dir().join("conformance/maps/full.json")).expect("the map");
    let document: Value = serde_json::from_str(&text).expect("the map is JSON");
    assert_eq!(revision_of(&document).as_str(), "m1_5e5494f8efe6be0ec477cd5b4a42bfae");

    // It holds one private snippet, whose data is no part of the ID.
    let mut shared = document.clone();
    let snippet = &mut shared["root"]["children"][1]["body"][1]["snippet"];
    assert_eq!(snippet["visibility"], "private");
    assert!(snippet.as_object_mut().expect("an object").remove("data").is_some());
    assert_eq!(revision_of(&shared), revision_of(&document));
    // A shareable snippet's data is part of it.
    let mut edited = document.clone();
    let snippet = &mut edited["root"]["children"][0]["children"][0]["body"][1]["snippet"];
    assert_eq!(snippet["visibility"], "shareable");
    snippet["data"]["text"] = "something else".into();
    assert_ne!(revision_of(&edited), revision_of(&document));
}
