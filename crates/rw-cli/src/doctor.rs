//! `rw doctor`: check the setup rw depends on.
//!
//! The report is printed, and `--bundle <file>` writes it to a file for the
//! user to share if they choose. It holds versions and paths, never file
//! contents, and nothing is sent anywhere (D-05).

use std::path::Path;

use rw_core::Git;
use rw_core::config::{self, FileReport, Layer, RepoConfigFrom};
use rw_core::git::MIN_GIT_VERSION;
use rw_core::subject::{ResolveOptions, default_branch};
use rw_protocol::HUNK_FORMAT;
use serde::Serialize;

use crate::cli::DoctorArgs;
use crate::context::{env, start_directory};
use crate::error::Result;

/// How one check came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Ok,
    /// Worth knowing, but rw works.
    Warning,
    /// rw cannot work until this is fixed.
    Problem,
}

#[derive(Debug, Serialize)]
pub struct Check {
    pub name: &'static str,
    pub status: Status,
    pub detail: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub rw_version: &'static str,
    pub hunk_format: &'static str,
    pub os: &'static str,
    pub arch: &'static str,
    pub checks: Vec<Check>,
}

impl Report {
    pub fn has_problems(&self) -> bool {
        self.checks.iter().any(|check| check.status == Status::Problem)
    }
}

/// Runs every check from `directory`.
pub fn examine(directory: &Path, get: &dyn Fn(&str) -> Option<String>) -> Report {
    let mut checks = Vec::new();
    let mut add = |name, status, detail: String| checks.push(Check { name, status, detail });

    match Git::version() {
        Ok(version) if version >= MIN_GIT_VERSION => {
            add("git", Status::Ok, format!("version {version}"))
        }
        Ok(version) => add(
            "git",
            Status::Problem,
            format!("version {version} is older than {MIN_GIT_VERSION}, the oldest rw supports"),
        ),
        Err(error) => add("git", Status::Problem, error.to_string()),
    }

    let git = match Git::discover(directory) {
        Ok(git) => {
            let place = match git.work_tree() {
                Some(work_tree) => format!("working tree at {}", work_tree.display()),
                None => format!("bare repository at {}", git.git_dir().display()),
            };
            add("repository", Status::Ok, place);
            Some(git)
        }
        Err(error) => {
            add("repository", Status::Warning, format!("{error}. Most commands need one"));
            None
        }
    };

    // Settings. A file that does not parse stops every command, so it is a problem.
    let loaded = config::load(&Layer::default(), get, git.as_ref(), &RepoConfigFrom::WorkTree);
    let config = match &loaded {
        Ok(loaded) => {
            let describe = |file: &Option<FileReport>, absent: &str| match file {
                Some(file) if !file.found => (Status::Ok, format!("none at {}", file.origin)),
                Some(file) if file.unknown_keys.is_empty() => {
                    (Status::Ok, format!("read {}", file.origin))
                }
                Some(file) => (
                    Status::Warning,
                    format!(
                        "read {}, ignoring keys rw does not know: {}",
                        file.origin,
                        file.unknown_keys.join(", ")
                    ),
                ),
                None => (Status::Ok, absent.to_owned()),
            };
            let (status, detail) = describe(&loaded.user_file, "no home directory to look in");
            add("user config", status, detail);
            let (status, detail) = describe(&loaded.repo_file, "not in a repository");
            add("repository config", status, detail);
            let variables = if loaded.env_variables.is_empty() {
                "none set".to_owned()
            } else {
                format!("set: {}", loaded.env_variables.join(", "))
            };
            add("environment", Status::Ok, variables);
            Some(loaded.config.clone())
        }
        Err(error) => {
            add("config", Status::Problem, error.to_string());
            None
        }
    };

    if let Some(git) = &git {
        let state = git.state_dir();
        let exists = if state.is_dir() { "" } else { " (not created yet)" };
        add("state directory", Status::Ok, format!("{}{exists}", state.display()));

        match (git.commit("HEAD"), git.symbolic_ref("HEAD")) {
            (Ok(Some(commit)), Ok(branch)) => {
                let branch = branch.unwrap_or_else(|| "detached".to_owned());
                add("HEAD", Status::Ok, format!("{branch} at {}", &commit[..commit.len().min(7)]));
            }
            (Ok(None), _) => add("HEAD", Status::Ok, "no commits yet".to_owned()),
            (Err(error), _) | (_, Err(error)) => add("HEAD", Status::Problem, error.to_string()),
        }

        let options = config
            .as_ref()
            .map_or_else(ResolveOptions::default, |config| config.resolve_options(None));
        match default_branch(git, &options, false) {
            Ok(target) => add("default branch", Status::Ok, target.name),
            Err(error) => add("default branch", Status::Warning, error.to_string()),
        }

        match git.remotes() {
            Ok(remotes) if remotes.contains(&options.remote) => {
                add("remote", Status::Ok, options.remote.clone());
            }
            Ok(_) => add(
                "remote",
                Status::Warning,
                format!("no remote named `{}`. Pull request subjects need one", options.remote),
            ),
            Err(error) => add("remote", Status::Problem, error.to_string()),
        }
    }

    if rw_server::web_app_is_embedded() {
        add("web app", Status::Ok, "embedded in this binary".to_owned());
    } else {
        add(
            "web app",
            Status::Warning,
            "this rw was built without its web app, so `rw serve` shows a placeholder. Build with `mise run build`"
                .to_owned(),
        );
    }

    Report {
        rw_version: env!("CARGO_PKG_VERSION"),
        hunk_format: HUNK_FORMAT,
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        checks,
    }
}

/// Runs `rw doctor`. Returns whether every check passed without a problem.
pub fn run(directory: Option<&Path>, args: &DoctorArgs) -> Result<bool> {
    let directory = start_directory(directory)?;
    let report = examine(&directory, &env);

    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "rw {} (hunk format {}, {} {})",
            report.rw_version, report.hunk_format, report.os, report.arch
        );
        for check in &report.checks {
            let mark = match check.status {
                Status::Ok => "ok     ",
                Status::Warning => "warning",
                Status::Problem => "PROBLEM",
            };
            println!("{mark}  {:<18} {}", check.name, check.detail);
        }
    }

    if let Some(path) = &args.bundle {
        let mut text = serde_json::to_string_pretty(&report)?;
        text.push('\n');
        std::fs::write(path, text)?;
        // To stderr, so that --json output stays parseable.
        eprintln!(
            "rw: wrote a diagnostic bundle to {}. It holds versions and paths on this machine, no file contents. Nothing was sent anywhere.",
            path.display()
        );
    }
    Ok(!report.has_problems())
}
