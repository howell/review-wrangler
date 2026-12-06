//! Loading configuration from files in and around a repository (D-10).

mod support;

use std::collections::HashMap;
use std::path::Path;

use rw_core::Git;
use rw_core::config::{Layer, RepoConfigFrom, load};
use support::{build, git};

/// An environment with a config home, plus whatever a test adds.
fn env(config_home: &Path, extra: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let mut map: HashMap<String, String> =
        extra.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    map.insert("XDG_CONFIG_HOME".into(), config_home.display().to_string());
    move |name| map.get(name).cloned()
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a parent directory")).expect("writable");
    std::fs::write(path, text).expect("writable");
}

#[test]
fn files_are_found_and_merged_in_precedence_order() {
    let built = build("subjects");
    let work = built.root.join("work");
    let config_home = built.root.join("config-home");
    write(
        &config_home.join("rw/config.toml"),
        "remote = \"user-remote\"\n[serve]\nport = 2222\nopen = true\n",
    );
    write(
        &work.join(".rw/config.toml"),
        "remote = \"repo-remote\"\ndefault_branch = \"feature\"\n",
    );
    let repository = Git::discover(&work).expect("a repository");

    let loaded = load(
        &Layer::default(),
        &env(&config_home, &[]),
        Some(&repository),
        &RepoConfigFrom::WorkTree,
    )
    .expect("loads");
    // The repository's file may set neither key (D-10): a branch that is
    // checked out brings its own copy, and could choose its own base.
    assert_eq!(loaded.config.remote, "user-remote");
    assert_eq!(loaded.config.default_branch, None);
    assert_eq!(loaded.config.serve.port, 2222);
    assert!(loaded.config.serve.open);
    assert!(loaded.user_file.as_ref().expect("looked for").found);
    let repo_file = loaded.repo_file.as_ref().expect("looked for");
    assert!(repo_file.found);
    assert_eq!(repo_file.refused_keys, ["default_branch", "remote"]);
    assert!(loaded.user_file.as_ref().expect("looked for").refused_keys.is_empty());
    assert!(loaded.env_variables.is_empty());

    // Environment beats both files, and flags beat the environment.
    let flags = Layer { remote: Some("flag-remote".into()), ..Layer::default() };
    let environment = env(&config_home, &[("RW_REMOTE", "env-remote"), ("RW_SERVE_PORT", "3333")]);
    let loaded =
        load(&flags, &environment, Some(&repository), &RepoConfigFrom::WorkTree).expect("loads");
    assert_eq!(loaded.config.remote, "flag-remote");
    assert_eq!(loaded.config.serve.port, 3333);
    assert_eq!(loaded.env_variables, ["RW_REMOTE", "RW_SERVE_PORT"]);
}

#[test]
fn missing_files_are_not_errors() {
    let built = build("subjects");
    let repository = Git::discover(built.root.join("work")).expect("a repository");
    let loaded = load(
        &Layer::default(),
        &env(&built.root.join("empty-home"), &[]),
        Some(&repository),
        &RepoConfigFrom::WorkTree,
    )
    .expect("loads");
    assert_eq!(loaded.config, rw_core::config::Config::default());
    assert!(!loaded.user_file.expect("looked for").found);
    assert!(!loaded.repo_file.expect("looked for").found);

    // Outside a repository only the user's file is looked for.
    let loaded = load(
        &Layer::default(),
        &env(&built.root.join("empty-home"), &[]),
        None,
        &RepoConfigFrom::WorkTree,
    )
    .expect("loads");
    assert!(loaded.repo_file.is_none());
}

#[test]
fn someone_elses_change_is_configured_from_its_base_never_its_head() {
    let built = build("subjects");
    let work = built.root.join("work");
    let config_home = built.root.join("empty-home");

    // main carries a config file. The branch under review changes it, and so
    // does the working tree.
    write(&work.join(".rw/config.toml"), "remote = \"trusted\"\n");
    git(&work, &["add", ".rw/config.toml"]);
    git(&work, &["commit", "--quiet", "-m", "add config on main"]);
    let base = git(&work, &["rev-parse", "HEAD"]);

    git(&work, &["checkout", "--quiet", "-b", "hostile"]);
    write(&work.join(".rw/config.toml"), "remote = \"attacker\"\n[serve]\nopen = true\n");
    git(&work, &["commit", "--quiet", "-am", "point RW somewhere else"]);

    let repository = Git::discover(&work).expect("a repository");
    let from_base = load(
        &Layer::default(),
        &env(&config_home, &[]),
        Some(&repository),
        &RepoConfigFrom::Revision(base.clone()),
    )
    .expect("loads");
    // Neither copy can set `remote`. Which copy was read shows in what is
    // reported: the base's file sets one key, the branch's sets two.
    assert_eq!(from_base.config.remote, "origin");
    let report = from_base.repo_file.expect("looked for");
    assert!(report.found);
    assert_eq!(report.origin, format!("{base}:.rw/config.toml"));
    assert_eq!(report.refused_keys, ["remote"]);

    // Reading the working tree is for the user's own changes.
    let from_tree = load(
        &Layer::default(),
        &env(&config_home, &[]),
        Some(&repository),
        &RepoConfigFrom::WorkTree,
    )
    .expect("loads");
    assert_eq!(from_tree.config.remote, "origin");
    assert_eq!(from_tree.repo_file.expect("looked for").refused_keys, ["remote", "serve.open"]);

    // A base with no config file gives the defaults.
    let before_config = git(&work, &["rev-parse", "main~1"]);
    let loaded = load(
        &Layer::default(),
        &env(&config_home, &[]),
        Some(&repository),
        &RepoConfigFrom::Revision(before_config),
    )
    .expect("loads");
    assert_eq!(loaded.config.remote, "origin");
    assert!(!loaded.repo_file.expect("looked for").found);
}

#[test]
fn a_broken_file_is_an_error_that_names_the_file() {
    let built = build("subjects");
    let work = built.root.join("work");
    write(&work.join(".rw/config.toml"), "remote = [unclosed\n");
    let repository = Git::discover(&work).expect("a repository");
    let error = load(
        &Layer::default(),
        &env(&built.root.join("empty-home"), &[]),
        Some(&repository),
        &RepoConfigFrom::WorkTree,
    )
    .expect_err("invalid TOML");
    assert!(error.to_string().contains(".rw/config.toml"), "{error}");
}
