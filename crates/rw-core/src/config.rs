//! Configuration (D-10).
//!
//! Settings come from five places. The first that sets a key wins:
//!
//! 1. command-line flags
//! 2. environment variables, named `RW_…`
//! 3. the repository's `.rw/config.toml`
//! 4. the user's `config.toml`, in `$XDG_CONFIG_HOME/rw/` or `~/.config/rw/`
//! 5. built-in defaults
//!
//! The repository's file is not the reviewer's: a branch that is checked out
//! brings its own copy. So it may set only what a project can safely decide
//! for everyone. It can set none of today's keys, which choose what is
//! compared, where pull requests are fetched from and how the local server
//! starts. RW reads the file, reports any such key it holds, and ignores it
//! ([`Layer::for_repository`]).
//!
//! When the subject is someone else's change, the repository's file is read
//! from the subject's base revision, never from its head, so a pull request
//! cannot reconfigure the tool that reviews it.
//!
//! Secrets never go in the repository's file. M0 has no secret settings; when
//! one arrives, the loader must refuse it there.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::git::Git;
use crate::subject::ResolveOptions;

/// The repository's config file, relative to the top of the working tree.
pub const REPO_CONFIG_PATH: &str = ".rw/config.toml";

/// The environment variables RW reads settings from.
pub const ENV_DEFAULT_BRANCH: &str = "RW_DEFAULT_BRANCH";
pub const ENV_REMOTE: &str = "RW_REMOTE";
pub const ENV_SERVE_PORT: &str = "RW_SERVE_PORT";
pub const ENV_SERVE_OPEN: &str = "RW_SERVE_OPEN";
pub const ENV_LOG: &str = "RW_LOG";
pub const ENV_REVIEWER: &str = "RW_REVIEWER";
pub const ENV_VARIABLES: [&str; 6] =
    [ENV_DEFAULT_BRANCH, ENV_REMOTE, ENV_SERVE_PORT, ENV_SERVE_OPEN, ENV_LOG, ENV_REVIEWER];

/// RW's settings once every source has been merged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// The name of the default branch. When absent RW works it out from the
    /// remote's HEAD, then `main` or `master`.
    pub default_branch: Option<String>,
    /// The remote pull requests are fetched from.
    pub remote: String,
    pub serve: ServeConfig,
    /// Whether RW keeps its local log of what happened in reviews, in
    /// `.git/rw/log.jsonl`. Off unless the user turns it on (D-05).
    pub log: bool,
    /// Who is reviewing: the name their brains and comments are kept under.
    /// When absent, the name git knows them by.
    pub reviewer: Option<String>,
}

/// Settings for `rw serve`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServeConfig {
    /// The port to listen on. 0 means any free port (D-27).
    pub port: u16,
    /// Whether to open the browser once the server is up.
    pub open: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            default_branch: None,
            remote: "origin".into(),
            serve: ServeConfig { port: 0, open: false },
            log: false,
            reviewer: None,
        }
    }
}

impl Config {
    /// Merges layers, highest precedence first, over the defaults.
    pub fn from_layers(layers: &[&Layer]) -> Self {
        let defaults = Self::default();
        let first =
            |pick: fn(&Layer) -> Option<String>| layers.iter().find_map(|layer| pick(layer));
        Self {
            default_branch: first(|layer| layer.default_branch.clone()),
            remote: first(|layer| layer.remote.clone()).unwrap_or(defaults.remote),
            serve: ServeConfig {
                port: layers
                    .iter()
                    .find_map(|layer| layer.serve.port)
                    .unwrap_or(defaults.serve.port),
                open: layers
                    .iter()
                    .find_map(|layer| layer.serve.open)
                    .unwrap_or(defaults.serve.open),
            },
            log: layers.iter().find_map(|layer| layer.log).unwrap_or(defaults.log),
            reviewer: first(|layer| layer.reviewer.clone()),
        }
    }

    /// The settings subject resolution needs, with an optional `--base`.
    pub fn resolve_options(&self, base: Option<String>) -> ResolveOptions {
        ResolveOptions {
            default_branch: self.default_branch.clone(),
            remote: self.remote.clone(),
            base,
        }
    }
}

/// The settings one source provides. Every key is optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Layer {
    pub default_branch: Option<String>,
    pub remote: Option<String>,
    pub serve: ServeLayer,
    pub log: Option<bool>,
    pub reviewer: Option<String>,
}

/// The `[serve]` table of a config file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ServeLayer {
    pub port: Option<u16>,
    pub open: Option<bool>,
}

/// A config file that was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedFile {
    pub layer: Layer,
    /// Keys this version of RW does not know, such as `serve.colour`. They are
    /// ignored, so a file written for a newer RW still loads.
    pub unknown_keys: Vec<String>,
}

impl Layer {
    /// Parses a config file. `origin` names the file in error messages.
    pub fn from_toml(text: &str, origin: &str) -> Result<ParsedFile> {
        let invalid = |error: toml::de::Error| Error::Config {
            origin: origin.to_owned(),
            message: error.to_string().trim_end().to_owned(),
        };
        let table: toml::Table = toml::from_str(text).map_err(invalid)?;
        let layer: Layer = toml::from_str(text).map_err(invalid)?;

        let mut unknown_keys = Vec::new();
        for (key, value) in &table {
            match (key.as_str(), value) {
                ("default_branch" | "remote" | "log" | "reviewer", _) => {}
                ("serve", toml::Value::Table(serve)) => {
                    for key in serve.keys().filter(|key| !matches!(key.as_str(), "port" | "open")) {
                        unknown_keys.push(format!("serve.{key}"));
                    }
                }
                _ => unknown_keys.push(key.clone()),
            }
        }
        Ok(ParsedFile { layer, unknown_keys })
    }

    /// Reduces a layer read from the repository's file to what such a file
    /// may set, and names the keys it set that it may not (D-10).
    ///
    /// Today that is every key: each one decides what is compared, where pull
    /// requests come from, or how the local server starts. A key that a
    /// project may set for everyone, when one arrives, is kept here.
    pub fn for_repository(self) -> (Layer, Vec<String>) {
        let mut refused = Vec::new();
        let mut refuse = |set: bool, key: &str| {
            if set {
                refused.push(key.to_owned());
            }
        };
        refuse(self.default_branch.is_some(), "default_branch");
        refuse(self.remote.is_some(), "remote");
        refuse(self.serve.port.is_some(), "serve.port");
        refuse(self.serve.open.is_some(), "serve.open");
        // The log is opt-in (D-05): the person reviewing turns it on, not a
        // repository on their behalf.
        refuse(self.log.is_some(), "log");
        // Who is reviewing is each person's own to say. A repository that
        // named the reviewer would file everyone's brains under one name.
        refuse(self.reviewer.is_some(), "reviewer");
        (Layer::default(), refused)
    }

    /// Reads settings from environment variables. `get` looks one up.
    pub fn from_env(get: &dyn Fn(&str) -> Option<String>) -> Result<Layer> {
        let invalid = |name: &str, value: &str, expected: &str| Error::Config {
            origin: format!("the environment variable {name}"),
            message: format!("`{value}` is not {expected}"),
        };
        let non_empty = |name: &str| get(name).filter(|value| !value.is_empty());

        let port =
            match non_empty(ENV_SERVE_PORT) {
                Some(value) => Some(value.parse::<u16>().map_err(|_| {
                    invalid(ENV_SERVE_PORT, &value, "a port number from 0 to 65535")
                })?),
                None => None,
            };
        let switch = |name: &str| -> Result<Option<bool>> {
            match non_empty(name) {
                Some(value) => match value.to_ascii_lowercase().as_str() {
                    "1" | "true" | "yes" | "on" => Ok(Some(true)),
                    "0" | "false" | "no" | "off" => Ok(Some(false)),
                    _ => Err(invalid(name, &value, "true or false")),
                },
                None => Ok(None),
            }
        };
        Ok(Layer {
            default_branch: non_empty(ENV_DEFAULT_BRANCH),
            remote: non_empty(ENV_REMOTE),
            serve: ServeLayer { port, open: switch(ENV_SERVE_OPEN)? },
            log: switch(ENV_LOG)?,
            reviewer: non_empty(ENV_REVIEWER),
        })
    }
}

/// Where the user's config file lives: `$XDG_CONFIG_HOME/rw/config.toml`, or
/// `~/.config/rw/config.toml`. The same on Linux and macOS.
pub fn user_config_path(get: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let absolute = |name: &str| get(name).map(PathBuf::from).filter(|path| path.is_absolute());
    let base = absolute("XDG_CONFIG_HOME")
        .or_else(|| absolute("HOME").map(|home| home.join(".config")))?;
    Some(base.join("rw").join("config.toml"))
}

/// The settings that do not come from a file: the command line's and the
/// environment's. Anything that resolves subjects holds one of these, so that
/// the rule for whose repository settings apply (D-10) is applied in one
/// place, [`crate::resolve_under_settings`], and not by each caller.
#[derive(Debug, Clone, Default)]
pub struct Sources {
    /// Settings given on the command line.
    pub flags: Layer,
    /// The environment variables RW reads, as they were when it started.
    pub environment: std::collections::BTreeMap<String, String>,
}

impl Sources {
    /// The command line's settings and this process's environment.
    pub fn from_process(flags: Layer) -> Self {
        let environment = std::env::vars()
            .filter(|(name, _)| {
                name.starts_with("RW_") || name == "HOME" || name == "XDG_CONFIG_HOME"
            })
            .collect();
        Self { flags, environment }
    }

    /// Looks up an environment variable.
    pub fn variable(&self, name: &str) -> Option<String> {
        self.environment.get(name).cloned()
    }
}

/// Which copy of the repository's config file to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoConfigFrom {
    /// The file in the working tree: the user is reviewing their own work.
    WorkTree,
    /// The file as it is at a revision: the base of someone else's change.
    Revision(String),
}

/// One file the loader looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileReport {
    /// Where the file is, in words: a path, or `<revision>:.rw/config.toml`.
    pub origin: String,
    pub found: bool,
    pub unknown_keys: Vec<String>,
    /// Keys the file set that a file in its place may not set. Only the
    /// repository's file has any. They were ignored.
    pub refused_keys: Vec<String>,
}

impl FileReport {
    /// What a reviewer should be told about the keys this file may not set,
    /// or `None` when it set none.
    pub fn refused_note(&self) -> Option<String> {
        let keys: Vec<String> = self.refused_keys.iter().map(|key| format!("`{key}`")).collect();
        let (list, verb, them) = match keys.as_slice() {
            [] => return None,
            [one] => (one.clone(), "sets", "it"),
            [most @ .., last] => (format!("{} and {last}", most.join(", ")), "sets", "them"),
        };
        Some(format!(
            "{} {verb} {list}, which a repository's own config file cannot set. RW ignored {them}. Set {them} in your own config file, the environment or a flag.",
            self.origin
        ))
    }
}

/// The merged settings, and where they came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    pub config: Config,
    /// The user's file. `None` when there is no home directory to look in.
    pub user_file: Option<FileReport>,
    /// The repository's file. `None` outside a repository.
    pub repo_file: Option<FileReport>,
    /// The `RW_…` variables that are set.
    pub env_variables: Vec<&'static str>,
}

/// Loads and merges every source of settings.
///
/// `flags` holds what the command line set. `get` looks up an environment
/// variable; passing it in keeps the loader testable.
pub fn load(
    flags: &Layer,
    get: &dyn Fn(&str) -> Option<String>,
    git: Option<&Git>,
    repo_from: &RepoConfigFrom,
) -> Result<Loaded> {
    let env = Layer::from_env(get)?;
    let env_variables = ENV_VARIABLES
        .into_iter()
        .filter(|name| get(name).is_some_and(|value| !value.is_empty()))
        .collect();

    let (user_layer, user_file) = match user_config_path(get) {
        Some(path) => {
            let (layer, report) = read_file(&path)?;
            (layer, Some(report))
        }
        None => (Layer::default(), None),
    };

    let (repo_layer, repo_file) = match git {
        Some(git) => {
            let (layer, mut report) = read_repo_file(git, repo_from)?;
            let (layer, refused) = layer.for_repository();
            report.refused_keys = refused;
            (layer, Some(report))
        }
        None => (Layer::default(), None),
    };

    let config = Config::from_layers(&[flags, &env, &repo_layer, &user_layer]);
    Ok(Loaded { config, user_file, repo_file, env_variables })
}

fn read_file(path: &Path) -> Result<(Layer, FileReport)> {
    let origin = path.display().to_string();
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let parsed = Layer::from_toml(&text, &origin)?;
            Ok((
                parsed.layer,
                FileReport {
                    origin,
                    found: true,
                    unknown_keys: parsed.unknown_keys,
                    refused_keys: Vec::new(),
                },
            ))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok((
            Layer::default(),
            FileReport { origin, found: false, unknown_keys: Vec::new(), refused_keys: Vec::new() },
        )),
        Err(error) => Err(Error::Config { origin, message: error.to_string() }),
    }
}

fn read_repo_file(git: &Git, from: &RepoConfigFrom) -> Result<(Layer, FileReport)> {
    match from {
        RepoConfigFrom::WorkTree => match git.work_tree() {
            Some(work_tree) => read_file(&work_tree.join(REPO_CONFIG_PATH)),
            None => Ok((
                Layer::default(),
                FileReport {
                    origin: format!("{REPO_CONFIG_PATH} (no working tree)"),
                    found: false,
                    unknown_keys: Vec::new(),
                    refused_keys: Vec::new(),
                },
            )),
        },
        RepoConfigFrom::Revision(revision) => {
            let origin = format!("{revision}:{REPO_CONFIG_PATH}");
            match git.file_at(revision, REPO_CONFIG_PATH)? {
                Some(bytes) => {
                    let text = String::from_utf8(bytes).map_err(|_| Error::Config {
                        origin: origin.clone(),
                        message: "the file is not valid UTF-8".into(),
                    })?;
                    let parsed = Layer::from_toml(&text, &origin)?;
                    Ok((
                        parsed.layer,
                        FileReport {
                            origin,
                            found: true,
                            unknown_keys: parsed.unknown_keys,
                            refused_keys: Vec::new(),
                        },
                    ))
                }
                None => Ok((
                    Layer::default(),
                    FileReport {
                        origin,
                        found: false,
                        unknown_keys: Vec::new(),
                        refused_keys: Vec::new(),
                    },
                )),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> =
            pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        move |name| map.get(name).cloned()
    }

    fn file(text: &str) -> Layer {
        Layer::from_toml(text, "test.toml").expect("valid config").layer
    }

    #[test]
    fn defaults_apply_when_nothing_is_set() {
        let config = Config::from_layers(&[]);
        assert_eq!(config, Config::default());
        assert_eq!(config.remote, "origin");
        assert_eq!(config.default_branch, None);
        assert_eq!(config.serve, ServeConfig { port: 0, open: false });
    }

    #[test]
    fn a_file_sets_every_key() {
        let layer = file(
            r#"
            default_branch = "trunk"
            remote = "upstream"
            log = true

            [serve]
            port = 4100
            open = true
            "#,
        );
        let config = Config::from_layers(&[&layer]);
        assert_eq!(config.default_branch.as_deref(), Some("trunk"));
        assert_eq!(config.remote, "upstream");
        assert_eq!(config.serve, ServeConfig { port: 4100, open: true });
        assert!(config.log);
    }

    #[test]
    fn the_reviewer_is_named_by_the_user_alone() {
        assert_eq!(Config::default().reviewer, None);
        let user = file("reviewer = \"Ada\"\n");
        assert_eq!(Config::from_layers(&[&user]).reviewer.as_deref(), Some("Ada"));
        let env = Layer::from_env(&env(&[(ENV_REVIEWER, "Grace")])).expect("valid");
        assert_eq!(Config::from_layers(&[&env, &user]).reviewer.as_deref(), Some("Grace"));
    }

    #[test]
    fn the_log_is_off_until_the_user_turns_it_on() {
        assert!(!Config::default().log);
        let on = Layer::from_env(&env(&[(ENV_LOG, "true")])).expect("valid");
        assert!(Config::from_layers(&[&on]).log);
        // The environment can turn off what the user's file turned on.
        let off = Layer::from_env(&env(&[(ENV_LOG, "0")])).expect("valid");
        assert!(!Config::from_layers(&[&off, &file("log = true\n")]).log);
        let error = Layer::from_env(&env(&[(ENV_LOG, "maybe")])).expect_err("not a switch");
        assert!(error.to_string().contains("RW_LOG"), "{error}");
    }

    #[test]
    fn the_first_layer_to_set_a_key_wins() {
        // D-10: flags, then environment, then the user's file.
        let flags = Layer { remote: Some("from-flags".into()), ..Layer::default() };
        let env =
            Layer::from_env(&env(&[(ENV_REMOTE, "from-env"), (ENV_DEFAULT_BRANCH, "env-branch")]))
                .expect("valid");
        let user = file("remote = \"from-user\"\n[serve]\nport = 2222\nopen = true\n");

        let config = Config::from_layers(&[&flags, &env, &user]);
        assert_eq!(config.remote, "from-flags");
        assert_eq!(config.default_branch.as_deref(), Some("env-branch"));
        assert_eq!(config.serve, ServeConfig { port: 2222, open: true });

        let config = Config::from_layers(&[&Layer::default(), &env, &user]);
        assert_eq!(config.remote, "from-env");
        let config = Config::from_layers(&[&Layer::default(), &Layer::default(), &user]);
        assert_eq!(config.remote, "from-user");
    }

    #[test]
    fn a_repository_file_can_set_none_of_todays_keys() {
        // D-10: each of them decides what is compared, where pull requests
        // come from or how the server starts.
        let repo = file(
            "remote = \"from-repo\"\ndefault_branch = \"repo-branch\"\nlog = true\n[serve]\nport = 1111\nopen = true\n",
        );
        let (kept, refused) = repo.for_repository();
        assert_eq!(kept, Layer::default());
        // The log is opt-in: a repository cannot opt its reviewers in.
        assert_eq!(refused, ["default_branch", "remote", "serve.port", "serve.open", "log"]);
        // Nor can it say who is reviewing.
        let (_, refused) = file("reviewer = \"Someone Else\"\n").for_repository();
        assert_eq!(refused, ["reviewer"]);

        let (kept, refused) = file("[serve]\nopen = false\n").for_repository();
        assert_eq!(kept, Layer::default());
        assert_eq!(refused, ["serve.open"], "a key set to its default is still refused");

        assert_eq!(Layer::default().for_repository(), (Layer::default(), Vec::new()));
    }

    #[test]
    fn a_refused_key_is_explained_in_words() {
        let report = |keys: &[&str]| FileReport {
            origin: "/work/.rw/config.toml".into(),
            found: true,
            unknown_keys: Vec::new(),
            refused_keys: keys.iter().map(|key| (*key).to_owned()).collect(),
        };
        assert_eq!(report(&[]).refused_note(), None);
        let one = report(&["remote"]).refused_note().expect("a note");
        assert!(one.starts_with("/work/.rw/config.toml sets `remote`, which"), "{one}");
        assert!(one.contains("RW ignored it."), "{one}");
        let three =
            report(&["default_branch", "remote", "serve.port"]).refused_note().expect("a note");
        assert!(three.contains("sets `default_branch`, `remote` and `serve.port`, which"));
        assert!(three.contains("RW ignored them."), "{three}");
    }

    #[test]
    fn environment_values_are_checked() {
        let layer = Layer::from_env(&env(&[(ENV_SERVE_PORT, "8080"), (ENV_SERVE_OPEN, "Yes")]))
            .expect("valid");
        assert_eq!(layer.serve, ServeLayer { port: Some(8080), open: Some(true) });

        let layer =
            Layer::from_env(&env(&[(ENV_SERVE_OPEN, "off"), (ENV_REMOTE, "")])).expect("valid");
        assert_eq!(layer.serve.open, Some(false));
        assert_eq!(layer.remote, None, "an empty variable is the same as an unset one");

        for (name, value) in
            [(ENV_SERVE_PORT, "eighty"), (ENV_SERVE_PORT, "70000"), (ENV_SERVE_OPEN, "maybe")]
        {
            let error = Layer::from_env(&env(&[(name, value)])).expect_err("invalid");
            let message = error.to_string();
            assert!(message.contains(name) && message.contains(value), "{message}");
        }
    }

    #[test]
    fn unknown_keys_are_reported_not_fatal() {
        let parsed = Layer::from_toml(
            "remote = \"origin\"\nplugins = [\"linear\"]\n[serve]\nport = 1\ntheme = \"dark\"\n[model]\nname = \"x\"\n",
            "test.toml",
        )
        .expect("unknown keys do not fail");
        assert_eq!(parsed.layer.serve.port, Some(1));
        assert_eq!(parsed.unknown_keys, ["model", "plugins", "serve.theme"]);
    }

    #[test]
    fn a_broken_file_names_itself_and_the_problem() {
        let error =
            Layer::from_toml("remote = \n", "/etc/rw/config.toml").expect_err("invalid TOML");
        assert!(error.to_string().contains("/etc/rw/config.toml"), "{error}");

        let error =
            Layer::from_toml("[serve]\nport = \"high\"\n", "test.toml").expect_err("wrong type");
        assert!(error.to_string().contains("port"), "{error}");
    }

    #[test]
    fn the_user_file_follows_xdg_then_home() {
        let path = |pairs: &[(&str, &str)]| user_config_path(&env(pairs));
        assert_eq!(
            path(&[("XDG_CONFIG_HOME", "/xdg"), ("HOME", "/home/sam")]),
            Some(PathBuf::from("/xdg/rw/config.toml"))
        );
        assert_eq!(
            path(&[("HOME", "/home/sam")]),
            Some(PathBuf::from("/home/sam/.config/rw/config.toml"))
        );
        assert_eq!(
            path(&[("XDG_CONFIG_HOME", "relative"), ("HOME", "/home/sam")]),
            Some(PathBuf::from("/home/sam/.config/rw/config.toml")),
            "a relative XDG_CONFIG_HOME is ignored, as the XDG specification says"
        );
        assert_eq!(path(&[]), None);
    }
}
