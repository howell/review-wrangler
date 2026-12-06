//! `rw doctor`: check the setup rw depends on.
//!
//! The report is printed, and `--bundle <file>` writes it to a file for the
//! user to share if they choose. The file holds versions and paths, never file
//! contents, and nothing is sent anywhere (D-05). So where a check's detail
//! quotes a settings file, the file gets a version of it that does not.

use std::io::Write;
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

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub name: &'static str,
    pub status: Status,
    pub detail: String,
    /// The detail to write to a bundle, when `detail` quotes a settings file.
    #[serde(skip)]
    pub shareable: Option<String>,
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

    /// The report as a bundle may hold it: nothing quoted from a settings file.
    pub fn shareable(&self) -> Report {
        let checks = self
            .checks
            .iter()
            .map(|check| Check {
                detail: check.shareable.clone().unwrap_or_else(|| check.detail.clone()),
                ..check.clone()
            })
            .collect();
        Report { checks, ..*self }
    }
}

/// Runs every check from `directory`.
pub fn examine(directory: &Path, get: &dyn Fn(&str) -> Option<String>) -> Report {
    let checks = std::cell::RefCell::new(Vec::new());
    let add = |name, status, detail: String| {
        checks.borrow_mut().push(Check { name, status, detail, shareable: None });
    };
    // For a detail that quotes a settings file: what a bundle says in its place.
    let add_quoting = |name, status, detail: String, shareable: String| {
        checks.borrow_mut().push(Check { name, status, detail, shareable: Some(shareable) });
    };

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
            let describe = |name, file: &Option<FileReport>, absent: &str| match file {
                Some(file) if !file.found => {
                    add(name, Status::Ok, format!("none at {}", file.origin))
                }
                Some(file) if !file.refused_keys.is_empty() => add_quoting(
                    name,
                    Status::Warning,
                    format!(
                        "read {}, ignoring keys a repository's own file cannot set: {}. Set them in your own config file, the environment or a flag",
                        file.origin,
                        file.refused_keys.join(", ")
                    ),
                    format!(
                        "read {}, ignoring {} key(s) a repository's own file cannot set",
                        file.origin,
                        file.refused_keys.len()
                    ),
                ),
                Some(file) if file.unknown_keys.is_empty() => {
                    add(name, Status::Ok, format!("read {}", file.origin));
                }
                Some(file) => add_quoting(
                    name,
                    Status::Warning,
                    format!(
                        "read {}, ignoring keys rw does not know: {}",
                        file.origin,
                        file.unknown_keys.join(", ")
                    ),
                    format!(
                        "read {}, ignoring {} key(s) rw does not know",
                        file.origin,
                        file.unknown_keys.len()
                    ),
                ),
                None => add(name, Status::Ok, absent.to_owned()),
            };
            describe("user config", &loaded.user_file, "no home directory to look in");
            describe("repository config", &loaded.repo_file, "not in a repository");
            let variables = if loaded.env_variables.is_empty() {
                "none set".to_owned()
            } else {
                format!("set: {}", loaded.env_variables.join(", "))
            };
            add("environment", Status::Ok, variables);
            Some(loaded.config.clone())
        }
        Err(error) => {
            // The message quotes the line that did not parse.
            let shareable = match error {
                rw_core::Error::Config { origin, .. } => {
                    format!("{origin} could not be read as settings. `rw doctor` prints why")
                }
                other => other.to_string(),
            };
            add_quoting("config", Status::Problem, error.to_string(), shareable);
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
        match default_branch(git, &options) {
            Ok(found) => add("default branch", Status::Ok, found.preferred().name.clone()),
            Err(error) => add("default branch", Status::Warning, error.to_string()),
        }

        match git.remotes() {
            Ok(remotes) if remotes.contains(&options.remote) => {
                add("remote", Status::Ok, options.remote.clone());
            }
            // The setting may hold anything, including a URL with a password in it.
            Ok(_) => add_quoting(
                "remote",
                Status::Warning,
                format!("no remote named `{}`. Pull request subjects need one", options.remote),
                "the remote rw is set to use is not one of this repository's remotes. Pull request subjects need one"
                    .to_owned(),
            ),
            Err(error) => add("remote", Status::Problem, error.to_string()),
        }
    }

    if let Some(git) = &git {
        let on = config.as_ref().is_some_and(|config| config.log);
        let path = rw_core::log::Log::new(git, on).path().display().to_string();
        let detail = if on {
            format!("on, at {path}. It stays on this machine")
        } else {
            "off. `log = true` in your own config file, or RW_LOG=1, keeps one in this repository's .git/rw/"
                .to_owned()
        };
        add("log", Status::Ok, detail);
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
        checks: checks.into_inner(),
    }
}

/// Runs `rw doctor`. Returns whether every check passed without a problem.
pub fn run(directory: Option<&Path>, args: &DoctorArgs) -> Result<bool> {
    let directory = start_directory(directory)?;
    let report = examine(&directory, &env);

    // Written through a handle, not `println!`, so that a reader who goes away
    // (`rw doctor | head`) ends the command quietly instead of with a panic.
    let mut out = std::io::stdout().lock();
    if args.json {
        writeln!(out, "{}", serde_json::to_string_pretty(&report)?)?;
    } else {
        writeln!(
            out,
            "rw {} (hunk format {}, {} {})",
            report.rw_version, report.hunk_format, report.os, report.arch
        )?;
        for check in &report.checks {
            let mark = match check.status {
                Status::Ok => "ok     ",
                Status::Warning => "warning",
                Status::Problem => "PROBLEM",
            };
            writeln!(out, "{mark}  {:<18} {}", check.name, check.detail)?;
        }
    }
    out.flush()?;

    if let Some(path) = &args.bundle {
        let mut text = serde_json::to_string_pretty(&report.shareable())?;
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
