//! Snippets: the provider interface, and RW's five built-in kinds as its
//! first providers (D-32; M1 scope).
//!
//! A snippet is one piece of evidence or context in a map. Its envelope is
//! open: any `namespace/name` kind may appear, and what has no view shows its
//! fallback. A provider is what knows a kind: its version, the shape of its
//! data, how far it may be trusted, and what it needs to be anchored to.
//! RW's own kinds go through the same interface a plugin's will (M6), which
//! keeps the interface honest.
//!
//! In M1 snippets are written into maps by their authors, and a provider's
//! job is to check them. Finding snippets for a review, and fetching and
//! caching their data, arrive with plugins.

use std::collections::HashSet;

use rw_protocol::HunkId;
use rw_protocol::map::{Snippet, SnippetAnchor, Trust};
use rw_protocol::snippets::{ContextData, DiffData, ExampleData, FindingData, TestData};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// The namespace of RW's own kinds, and the name its providers go by.
pub const RW: &str = "rw";

/// What a provider is told about the review when it checks a snippet. A
/// provider receives only what it has declared it needs (D-34); the
/// built-ins need the subject's hunk IDs and nothing else.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub hunks: &'a HashSet<HunkId>,
}

/// Something wrong with a snippet, in words, with where in the snippet it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    /// A JSON Pointer from the snippet, such as `/data/hunk`. Empty for the
    /// snippet as a whole.
    pub at: String,
    pub message: String,
}

impl Fault {
    fn new(at: &str, message: impl Into<String>) -> Self {
        Self { at: at.to_owned(), message: message.into() }
    }
}

/// What knows one kind of snippet.
pub trait Provider: Sync {
    /// The kind, as `namespace/name`.
    fn kind(&self) -> &'static str;

    /// The version of the kind this provider knows.
    fn version(&self) -> u32;

    /// The JSON Schema of the kind's `data`.
    fn data_schema(&self) -> Value;

    /// The trust labels a snippet of this kind may carry in a draft.
    fn trust(&self) -> &'static [Trust];

    /// Checks one snippet of this kind. Returns what is wrong with it.
    fn check(&self, snippet: &Snippet, context: &Context<'_>) -> Vec<Fault>;
}

/// Reads a snippet's data as the kind's own type.
fn data_of<T: DeserializeOwned>(snippet: &Snippet, faults: &mut Vec<Fault>) -> Option<T> {
    let Some(data) = &snippet.data else {
        // A missing member is reported at the object that lacks it.
        faults.push(Fault::new("", format!("a `{}` snippet needs `data`", snippet.kind)));
        return None;
    };
    match serde_json::from_value(data.clone()) {
        Ok(data) => Some(data),
        Err(error) => {
            faults.push(Fault::new(
                "/data",
                format!("the data is not what a `{}` snippet holds: {error}", snippet.kind),
            ));
            None
        }
    }
}

fn schema_of<T: JsonSchema>() -> Value {
    schemars::schema_for!(T).to_value()
}

fn has_code_anchor(snippet: &Snippet) -> bool {
    snippet.anchors.iter().any(|anchor| matches!(anchor, SnippetAnchor::Code(_)))
}

fn needs_code(snippet: &Snippet, what: &str, faults: &mut Vec<Fault>) {
    if !has_code_anchor(snippet) {
        faults.push(Fault::new(
            "/anchors",
            format!(
                "a `{}` snippet is {what}, so it needs an anchor to lines of code. `rw map cite` prints one",
                snippet.kind
            ),
        ));
    }
}

/// `rw/diff`: one hunk of the change.
#[derive(Debug)]
pub struct DiffProvider;

impl Provider for DiffProvider {
    fn kind(&self) -> &'static str {
        "rw/diff"
    }
    fn version(&self) -> u32 {
        1
    }
    fn data_schema(&self) -> Value {
        schema_of::<DiffData>()
    }
    fn trust(&self) -> &'static [Trust] {
        &[Trust::Derived]
    }
    fn check(&self, snippet: &Snippet, context: &Context<'_>) -> Vec<Fault> {
        let mut faults = Vec::new();
        if let Some(data) = data_of::<DiffData>(snippet, &mut faults)
            && !context.hunks.contains(&data.hunk)
        {
            faults.push(Fault::new(
                "/data/hunk",
                format!("`{}` is not a hunk of this subject. `rw hunks` lists them", data.hunk),
            ));
        }
        faults
    }
}

/// `rw/context`: code worth seeing beside the change.
#[derive(Debug)]
pub struct ContextProvider;

impl Provider for ContextProvider {
    fn kind(&self) -> &'static str {
        "rw/context"
    }
    fn version(&self) -> u32 {
        1
    }
    fn data_schema(&self) -> Value {
        schema_of::<ContextData>()
    }
    fn trust(&self) -> &'static [Trust] {
        &[Trust::Derived]
    }
    fn check(&self, snippet: &Snippet, _: &Context<'_>) -> Vec<Fault> {
        let mut faults = Vec::new();
        // The data is optional: the anchors are the code.
        if snippet.data.is_some() {
            data_of::<ContextData>(snippet, &mut faults);
        }
        needs_code(snippet, "the code its anchors quote", &mut faults);
        faults
    }
}

/// `rw/test`: a test that bears on the chapter.
#[derive(Debug)]
pub struct TestProvider;

impl Provider for TestProvider {
    fn kind(&self) -> &'static str {
        "rw/test"
    }
    fn version(&self) -> u32 {
        1
    }
    fn data_schema(&self) -> Value {
        schema_of::<TestData>()
    }
    fn trust(&self) -> &'static [Trust] {
        // It exists, and was not run: RW says no more until it runs tests itself.
        &[Trust::Derived, Trust::Illustrative]
    }
    fn check(&self, snippet: &Snippet, _: &Context<'_>) -> Vec<Fault> {
        let mut faults = Vec::new();
        if let Some(data) = data_of::<TestData>(snippet, &mut faults)
            && data.name.trim().is_empty()
        {
            faults.push(Fault::new("/data/name", "the test has no name"));
        }
        needs_code(snippet, "about a test in the repository", &mut faults);
        faults
    }
}

/// `rw/example`: an example written by the map's author.
#[derive(Debug)]
pub struct ExampleProvider;

impl Provider for ExampleProvider {
    fn kind(&self) -> &'static str {
        "rw/example"
    }
    fn version(&self) -> u32 {
        1
    }
    fn data_schema(&self) -> Value {
        schema_of::<ExampleData>()
    }
    fn trust(&self) -> &'static [Trust] {
        &[Trust::Illustrative]
    }
    fn check(&self, snippet: &Snippet, _: &Context<'_>) -> Vec<Fault> {
        let mut faults = Vec::new();
        if let Some(data) = data_of::<ExampleData>(snippet, &mut faults)
            && data.text.trim().is_empty()
        {
            faults.push(Fault::new("/data/text", "the example is empty"));
        }
        faults
    }
}

/// `rw/finding`: something another tool said.
#[derive(Debug)]
pub struct FindingProvider;

impl Provider for FindingProvider {
    fn kind(&self) -> &'static str {
        "rw/finding"
    }
    fn version(&self) -> u32 {
        1
    }
    fn data_schema(&self) -> Value {
        schema_of::<FindingData>()
    }
    fn trust(&self) -> &'static [Trust] {
        &[Trust::Reported]
    }
    fn check(&self, snippet: &Snippet, _: &Context<'_>) -> Vec<Fault> {
        let mut faults = Vec::new();
        if let Some(data) = data_of::<FindingData>(snippet, &mut faults) {
            if data.tool.trim().is_empty() {
                faults
                    .push(Fault::new("/data/tool", "the finding does not say which tool made it"));
            }
            if data.message.trim().is_empty() {
                faults.push(Fault::new("/data/message", "the finding says nothing"));
            }
        }
        faults
    }
}

/// RW's built-in providers, one for each of its kinds.
pub fn built_in() -> [&'static dyn Provider; 5] {
    [&DiffProvider, &ContextProvider, &TestProvider, &ExampleProvider, &FindingProvider]
}

/// The provider for a kind, if RW has one.
pub fn provider_of(kind: &str) -> Option<&'static dyn Provider> {
    built_in().into_iter().find(|provider| provider.kind() == kind)
}

fn trust_name(trust: Trust) -> &'static str {
    match trust {
        Trust::Executed => "executed",
        Trust::Derived => "derived",
        Trust::Illustrative => "illustrative",
        Trust::Reported => "reported",
    }
}

/// Checks a snippet against what RW knows of its kind.
///
/// A kind outside RW's namespace is none of RW's business here: it is shown
/// as its fallback, and its own provider checks it once plugins arrive. A
/// kind inside RW's namespace must be one RW has.
pub fn check(snippet: &Snippet, context: &Context<'_>) -> Vec<Fault> {
    let Some((namespace, _)) = snippet.kind.split_once('/') else { return Vec::new() };
    if namespace != RW {
        return Vec::new();
    }
    let Some(provider) = provider_of(&snippet.kind) else {
        let kinds: Vec<&str> = built_in().iter().map(|provider| provider.kind()).collect();
        return vec![Fault::new(
            "/kind",
            format!("RW has no kind `{}`. Its kinds are {}", snippet.kind, kinds.join(", ")),
        )];
    };
    let mut faults = Vec::new();
    if snippet.kind_version != provider.version() {
        faults.push(Fault::new(
            "/kindVersion",
            format!(
                "this RW knows version {} of `{}`, not version {}",
                provider.version(),
                snippet.kind,
                snippet.kind_version
            ),
        ));
        return faults;
    }
    if snippet.provider != RW {
        faults.push(Fault::new(
            "/provider",
            format!("a `{}` snippet's provider is `rw`, not `{}`", snippet.kind, snippet.provider),
        ));
    }
    // A draft labelled `executed` is refused for every kind, by the rule
    // about what a draft may claim. This is about the labels this kind takes.
    if snippet.trust != Trust::Executed && !provider.trust().contains(&snippet.trust) {
        let allowed: Vec<&str> = provider.trust().iter().map(|trust| trust_name(*trust)).collect();
        faults.push(Fault::new(
            "/trust",
            format!(
                "a `{}` snippet is `{}`, not `{}`",
                snippet.kind,
                allowed.join("` or `"),
                trust_name(snippet.trust)
            ),
        ));
    }
    faults.extend(provider.check(snippet, context));
    faults
}
