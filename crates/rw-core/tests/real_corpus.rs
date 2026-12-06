//! Real pull requests (Testing RW itself → Harnesses → "Real pull requests").
//!
//! The fixtures hold only the cases their author thought of. This runs RW
//! over pull requests pinned from other projects, listed in
//! `fixtures/real/manifest.json` and kept in a mirror repository, and holds
//! each diff against the second opinions in `support/oracle.rs`.
//!
//! A real pull request comes with no answer to compare against, so what is
//! pinned per case is small: how many hunks RW finds and one digest of their
//! IDs. A change that alters IDs then reads as "IDs changed in 3 of 36 pull
//! requests", not as a diff of thousands of lines.
//!
//! - `mise run corpus:fetch` downloads the mirror into `target/corpus/`.
//!   Without it this test says so and passes, unless `RW_CORPUS_REQUIRED` is
//!   set, as it is in CI.
//! - `RW_CORPUS_TIER=full` runs every case and the earlier pushes of each;
//!   the default is the cases marked `smoke`.
//! - `RW_UPDATE_CORPUS=1` writes the hunk counts and digests of new cases.

mod support;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rw_core::Git;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use support::oracle;

/// A debug build of RW must diff any one pull request in the corpus within this.
const TIME_LIMIT: Duration = Duration::from_secs(120);

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    mirror: String,
    projects: BTreeMap<String, Project>,
    cases: Vec<Case>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Project {
    upstream: String,
    license: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Case {
    project: String,
    pr: u64,
    /// The tip of the target branch, as GitHub records it for the pull request.
    base: String,
    head: String,
    /// Earlier heads, from before force-pushes, oldest first.
    pushes: Vec<String>,
    why: String,
    tier: String,
    hunks: usize,
    digest: String,
}

fn manifest_path() -> PathBuf {
    support::fixtures_dir().join("real/manifest.json")
}

fn mirror_dir() -> PathBuf {
    match std::env::var_os("RW_CORPUS_DIR") {
        Some(directory) => PathBuf::from(directory),
        None => support::fixtures_dir().join("../target/corpus/mirror.git"),
    }
}

#[test]
fn real_pull_requests_hold_up_against_git_and_a_second_implementation() {
    let text = std::fs::read_to_string(manifest_path()).expect("the manifest exists");
    let mut manifest: Manifest = serde_json::from_str(&text).expect("the manifest parses");

    let mirror = mirror_dir();
    // A directory that is not a repository must never be handed to git: git
    // would use the repository around it, which is RW's own checkout, and
    // every check here would then run against that. A restored build cache
    // can leave such a directory, empty.
    if !(mirror.join("HEAD").is_file() && mirror.join("objects").is_dir()) {
        let how = "Run `mise run corpus:fetch` to download it.";
        assert!(
            std::env::var_os("RW_CORPUS_REQUIRED").is_none(),
            "the corpus of real pull requests is not at {}. {how}",
            mirror.display()
        );
        eprintln!("skipped: the corpus of real pull requests is not downloaded. {how}");
        return;
    }
    let update = std::env::var_os("RW_UPDATE_CORPUS").is_some();
    let full = update || std::env::var("RW_CORPUS_TIER").is_ok_and(|tier| tier == "full");
    let git = Git::discover(&mirror).expect("the mirror is a repository");
    assert_eq!(
        git.git_dir().canonicalize().ok(),
        mirror.canonicalize().ok(),
        "git took another repository for the mirror"
    );

    // The hunks of `head` against its merge base with `base`, checked.
    let examine = |base: &str, head: &str| -> Result<(Vec<String>, Vec<String>), String> {
        let rev =
            |revision: String| support::try_git(&mirror, &["rev-parse", "--verify", &revision]);
        let merge_base = support::try_git(&mirror, &["merge-base", base, head])?;
        let base_tree = rev(format!("{merge_base}^{{tree}}"))?;
        let head_tree = rev(format!("{head}^{{tree}}"))?;
        let changes = rw_core::diff::diff_trees(&git, &base_tree, &head_tree)
            .map_err(|error| error.to_string())?;
        let ids = changes
            .iter()
            .flat_map(|change| &change.hunks)
            .map(|hunk| hunk.id.as_str().to_owned())
            .collect();
        Ok((ids, oracle::check_all(&mirror, &changes)))
    };

    let mut failures = Vec::new();
    let mut changed_ids = Vec::new();
    let mut ran = 0;
    for case in &mut manifest.cases {
        if !full && case.tier != "smoke" {
            continue;
        }
        ran += 1;
        let name = format!("{} #{}", case.project, case.pr);
        let started = Instant::now();
        match examine(&case.base, &case.head) {
            Err(error) => failures.push(format!("{name}: {error}")),
            Ok((ids, problems)) => {
                failures.extend(problems.into_iter().map(|problem| format!("{name}: {problem}")));
                let digest: String = Sha256::digest(ids.join("\n").as_bytes())[..16]
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect();
                if update && case.digest.is_empty() {
                    case.hunks = ids.len();
                    case.digest = digest;
                } else if (ids.len(), &digest) != (case.hunks, &case.digest) {
                    changed_ids.push(format!("{name} ({} hunks, was {})", ids.len(), case.hunks));
                }
            }
        }
        let took = started.elapsed();
        if took > TIME_LIMIT {
            failures.push(format!("{name}: took {took:.0?}, over the limit of {TIME_LIMIT:.0?}"));
        }
        if full {
            for (index, push) in case.pushes.iter().enumerate() {
                match examine(&case.base, push) {
                    Err(error) => failures.push(format!("{name}, push {}: {error}", index + 1)),
                    Ok((_, problems)) => failures.extend(
                        problems
                            .into_iter()
                            .map(|problem| format!("{name}, push {}: {problem}", index + 1)),
                    ),
                }
            }
        }
    }

    if update {
        let mut text = serde_json::to_string_pretty(&manifest).expect("serializable");
        text.push('\n');
        std::fs::write(manifest_path(), text).expect("the manifest can be written");
    }
    assert!(ran > 0, "no case ran");
    assert!(
        changed_ids.is_empty(),
        "hunk IDs changed in {} of {ran} pull requests: {}.\n\
         That is a new hunk format and needs a decision in the Bible (D-12).",
        changed_ids.len(),
        changed_ids.join("; ")
    );
    assert!(failures.is_empty(), "{} failure(s):\n{}", failures.len(), failures.join("\n"));
}
