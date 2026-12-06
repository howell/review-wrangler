//! Git access, by calling the `git` binary (D-11).
//!
//! RW uses git for plumbing only: finding the repository, resolving revisions,
//! listing which paths differ between two trees, and reading objects. It never
//! asks git for diff content, so user diff settings and external diff drivers
//! cannot change what a hunk contains (D-12).

use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{Error, Result};

/// The oldest git RW is tested with.
pub const MIN_GIT_VERSION: GitVersion = GitVersion { major: 2, minor: 39, patch: 0 };

/// A repository, found from some directory inside it.
#[derive(Debug, Clone)]
pub struct Git {
    /// The top of the working tree. `None` in a bare repository.
    work_tree: Option<PathBuf>,
    git_dir: PathBuf,
    common_dir: PathBuf,
}

/// A git version number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct GitVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl std::fmt::Display for GitVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// One side of a path that differs between two trees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeEntry {
    /// The git file mode, such as `0o100644`.
    pub mode: u32,
    /// The object ID: a blob, or a commit for a submodule.
    pub id: String,
}

/// A path that differs between two trees, before rename detection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawChange {
    /// The path as git stores it: raw bytes, `/` separators.
    pub path: Vec<u8>,
    /// The entry in the base tree. `None` when the path was added.
    pub old: Option<TreeEntry>,
    /// The entry in the head tree. `None` when the path was deleted.
    pub new: Option<TreeEntry>,
}

/// The mode git gives a submodule entry.
pub const MODE_GITLINK: u32 = 0o160000;
/// The mode git gives a symbolic link.
pub const MODE_SYMLINK: u32 = 0o120000;

impl Git {
    /// Finds the repository that contains `start`.
    pub fn discover(start: impl AsRef<Path>) -> Result<Self> {
        let start = start.as_ref();
        let output = Command::new("git")
            .arg("-C")
            .arg(start)
            .args([
                "rev-parse",
                "--path-format=absolute",
                "--git-dir",
                "--git-common-dir",
                "--is-inside-work-tree",
            ])
            .output()
            .map_err(Error::GitNotFound)?;
        if !output.status.success() {
            return Err(Error::NotARepository { path: start.to_path_buf() });
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let mut lines = text.lines();
        let (Some(git_dir), Some(common_dir), Some(inside)) =
            (lines.next(), lines.next(), lines.next())
        else {
            return Err(Error::UnexpectedGitOutput {
                command: "rev-parse".into(),
                detail: text.into_owned(),
            });
        };

        let work_tree = if inside == "true" {
            let output = Command::new("git")
                .arg("-C")
                .arg(start)
                .args(["rev-parse", "--path-format=absolute", "--show-toplevel"])
                .output()
                .map_err(Error::GitNotFound)?;
            let output = check("rev-parse --show-toplevel", output)?;
            Some(PathBuf::from(text_of(&output.stdout)))
        } else {
            None
        };

        Ok(Self {
            work_tree,
            git_dir: PathBuf::from(git_dir),
            common_dir: PathBuf::from(common_dir),
        })
    }

    /// The version of the `git` binary on the PATH.
    pub fn version() -> Result<GitVersion> {
        let output = Command::new("git").arg("--version").output().map_err(Error::GitNotFound)?;
        let output = check("--version", output)?;
        let text = text_of(&output.stdout);
        parse_git_version(&text)
            .ok_or(Error::UnexpectedGitOutput { command: "--version".into(), detail: text })
    }

    /// The top of the working tree, if the repository has one.
    pub fn work_tree(&self) -> Option<&Path> {
        self.work_tree.as_deref()
    }

    /// This working tree's git directory.
    pub fn git_dir(&self) -> &Path {
        &self.git_dir
    }

    /// The git directory shared by every working tree of this clone.
    pub fn common_dir(&self) -> &Path {
        &self.common_dir
    }

    /// Where RW keeps local state: `.git/rw/`, shared by all working trees (D-09).
    pub fn state_dir(&self) -> PathBuf {
        self.common_dir.join("rw")
    }

    fn command(&self) -> Command {
        let mut command = Command::new("git");
        command.current_dir(self.work_tree.as_deref().unwrap_or(&self.git_dir));
        // Reading must not take locks or refresh the user's index behind their back.
        command.env("GIT_OPTIONAL_LOCKS", "0");
        // Replace refs swap one object for another under an unchanged ID, which
        // would give the same blob IDs different hunks on different machines.
        command.env("GIT_NO_REPLACE_OBJECTS", "1");
        command
    }

    fn run<I, S>(&self, args: I) -> Result<Output>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let args: Vec<_> = args.into_iter().map(|arg| arg.as_ref().to_os_string()).collect();
        let output = self.command().args(&args).output().map_err(Error::GitNotFound)?;
        check(&describe(&args), output)
    }

    /// Runs a command whose failure is an answer rather than an error, such as
    /// asking whether a revision exists. Returns its output only on success.
    fn probe<I, S>(&self, args: I) -> Result<Option<Vec<u8>>>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let output = self.command().args(args).output().map_err(Error::GitNotFound)?;
        Ok(output.status.success().then_some(output.stdout))
    }

    /// The commit a revision names, or `None` if there is no such revision.
    pub fn commit(&self, revision: &str) -> Result<Option<String>> {
        let expression = format!("{revision}^{{commit}}");
        let found =
            self.probe(["rev-parse", "--verify", "--quiet", "--end-of-options", &expression])?;
        Ok(found.map(|stdout| text_of(&stdout)))
    }

    /// The tree of a commit.
    pub fn tree_of(&self, commit: &str) -> Result<String> {
        let expression = format!("{commit}^{{tree}}");
        let output = self.run(["rev-parse", "--verify", "--end-of-options", &expression])?;
        Ok(text_of(&output.stdout))
    }

    /// The best common ancestor of two commits, or `None` if they share no history.
    pub fn merge_base(&self, a: &str, b: &str) -> Result<Option<String>> {
        Ok(self.probe(["merge-base", a, b])?.map(|stdout| text_of(&stdout)))
    }

    /// Whether `ancestor` is `descendant` or one of the commits it builds on.
    pub fn is_ancestor(&self, ancestor: &str, descendant: &str) -> Result<bool> {
        Ok(self.probe(["merge-base", "--is-ancestor", ancestor, descendant])?.is_some())
    }

    /// What a symbolic ref points at, in short form: `main` for `HEAD`, or
    /// `origin/main` for `refs/remotes/origin/HEAD`.
    pub fn symbolic_ref(&self, name: &str) -> Result<Option<String>> {
        Ok(self.probe(["symbolic-ref", "--quiet", "--short", name])?.map(|stdout| text_of(&stdout)))
    }

    /// Whether a fully qualified ref such as `refs/heads/main` exists.
    pub fn ref_exists(&self, name: &str) -> Result<bool> {
        Ok(self.probe(["show-ref", "--verify", "--quiet", name])?.is_some())
    }

    /// One value of the user's git configuration, such as `user.name`, or
    /// `None` when it is not set.
    pub fn config_value(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .probe(["config", "--get", key])?
            .map(|stdout| text_of(&stdout))
            .filter(|value| !value.is_empty()))
    }

    /// The names of the configured remotes.
    pub fn remotes(&self) -> Result<Vec<String>> {
        let output = self.run(["remote"])?;
        Ok(String::from_utf8_lossy(&output.stdout).lines().map(str::to_owned).collect())
    }

    /// The repository's object format: `sha1` or `sha256`.
    pub fn object_format(&self) -> Result<String> {
        let output = self.run(["rev-parse", "--show-object-format"])?;
        Ok(text_of(&output.stdout))
    }

    /// The ID of the empty tree in this repository's object format. It stands
    /// in for the base of a repository that has no commits yet.
    pub fn empty_tree(&self) -> Result<String> {
        let mut child = self
            .command()
            .args(["hash-object", "-t", "tree", "--stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(Error::GitNotFound)?;
        drop(child.stdin.take());
        let output = child.wait_with_output().map_err(Error::GitNotFound)?;
        let output = check("hash-object -t tree --stdin", output)?;
        Ok(text_of(&output.stdout))
    }

    /// Records the working tree as a tree object.
    ///
    /// The tree holds what `git add --all` would stage: tracked files as they
    /// are on disk, plus untracked files that are not ignored. It is built in a
    /// temporary index, so the user's index, HEAD and refs are untouched. The
    /// objects it writes are unreachable and git's garbage collection removes
    /// them in time.
    pub fn snapshot_work_tree(&self) -> Result<Snapshot> {
        let work_tree = self.work_tree.as_deref().ok_or(Error::NoWorkTree)?;

        let scratch = self.state_dir().join("tmp");
        std::fs::create_dir_all(&scratch)
            .map_err(|e| Error::io(format!("cannot create {}", scratch.display()), e))?;
        sweep_stale_scratch(&scratch);
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let index = TempFile(scratch.join(format!(
            "index-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        )));

        // Start from the real index so files git already knows are unchanged
        // are not hashed again.
        let real_index =
            self.run(["rev-parse", "--path-format=absolute", "--git-path", "index"])?;
        let real_index = PathBuf::from(text_of(&real_index.stdout));
        if real_index.exists() {
            copy_index(&real_index, &index.0)?;
        }

        // Paths git refuses to record. Each is left out and reported.
        let mut skipped: Vec<Vec<u8>> = Vec::new();
        loop {
            let mut add = self.command();
            add.current_dir(work_tree).env("GIT_INDEX_FILE", &index.0);
            // Nothing is being committed, so git's check that line endings
            // would survive a round trip has nothing to protect.
            add.args(["-c", "core.safecrlf=false"]);
            // `--sparse` records files that exist outside a sparse checkout's
            // cone; without it git refuses the whole snapshot.
            add.args(["add", "--all", "--sparse", "--", "."]);
            for path in &skipped {
                let mut exclude = b":(exclude,literal)".to_vec();
                exclude.extend_from_slice(path);
                add.arg(os_string(exclude));
            }
            let output = add.output().map_err(Error::GitNotFound)?;
            if output.status.success() {
                break;
            }
            // A directory holding a repository with no commits cannot be
            // recorded as a submodule or as files. Leave it out and say so.
            match unborn_repository(&output.stderr) {
                Some(path) if !skipped.contains(&path) && skipped.len() < 64 => skipped.push(path),
                _ => {
                    check("add --all (into a temporary index)", output)?;
                }
            }
        }

        let tree = self
            .command()
            .env("GIT_INDEX_FILE", &index.0)
            .arg("write-tree")
            .output()
            .map_err(Error::GitNotFound)?;
        let tree = check("write-tree (from a temporary index)", tree)?;
        let notes = skipped
            .iter()
            .map(|path| {
                format!(
                    "`{}` holds a git repository with no commits, which git cannot record. It is not part of this diff.",
                    String::from_utf8_lossy(path)
                )
            })
            .collect();
        Ok(Snapshot { tree: text_of(&tree.stdout), notes })
    }

    /// Records a tree as a commit, and returns the commit's ID. The commit is
    /// RW's own: it carries RW's name, not the user's, so that it never
    /// depends on their git identity being set and is never signed with
    /// their key. Nothing points at it until a ref is made.
    pub fn commit_tree(&self, tree: &str, parent: Option<&str>, message: &str) -> Result<String> {
        let mut command = self.command();
        command
            .args(["-c", "commit.gpgsign=false", "commit-tree", tree, "-m", message])
            .env("GIT_AUTHOR_NAME", "Review Wrangler")
            .env("GIT_AUTHOR_EMAIL", "rw@review-wrangler.invalid")
            .env("GIT_COMMITTER_NAME", "Review Wrangler")
            .env("GIT_COMMITTER_EMAIL", "rw@review-wrangler.invalid");
        if let Some(parent) = parent {
            command.args(["-p", parent]);
        }
        let output = command.output().map_err(Error::GitNotFound)?;
        let output = check("commit-tree", output)?;
        Ok(text_of(&output.stdout))
    }

    /// Makes a ref that does not exist yet. Returns false when it does.
    pub fn create_ref(&self, name: &str, commit: &str) -> Result<bool> {
        // An empty old value means: only if there is no such ref.
        Ok(self.probe(["update-ref", "--no-deref", name, commit, ""])?.is_some())
    }

    /// The refs under a prefix such as `refs/rw/snapshots/`, with the object
    /// each points at.
    pub fn refs_under(&self, prefix: &str) -> Result<Vec<(String, String)>> {
        let output = self.run(["for-each-ref", "--format=%(refname) %(objectname)", prefix])?;
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(name, id)| (name.to_owned(), id.to_owned()))
            .collect())
    }

    /// A commit's parents, first parent first.
    pub fn parents_of(&self, commit: &str) -> Result<Vec<String>> {
        let output = self.run(["rev-list", "--parents", "-n", "1", "--end-of-options", commit])?;
        Ok(text_of(&output.stdout).split(' ').skip(1).map(str::to_owned).collect())
    }

    /// A commit's message, as text.
    pub fn message_of(&self, commit: &str) -> Result<String> {
        let output = self.run(["show", "-s", "--format=%B", "--end-of-options", commit])?;
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// Fetches a pull request's head into `refs/rw/pr/<number>/head`, and with
    /// it the branch it is compared against into `refs/rw/pr/<number>/target`.
    ///
    /// `target` names that branch as the remote does: `HEAD` for the remote's
    /// default branch, or `refs/heads/<name>`. Fetching it with the head means
    /// the comparison never rests on a remote-tracking branch that was last
    /// updated before the pull request branched off, which would show other
    /// people's merged work as part of the pull request. Pass `None` when the
    /// user named the base themselves.
    ///
    /// Nothing is written to the forge, to the user's own refs or to
    /// `FETCH_HEAD`.
    pub fn fetch_pull_request(
        &self,
        remote: &str,
        number: u64,
        target: Option<&str>,
    ) -> Result<FetchedPullRequest> {
        let head_ref = format!("refs/rw/pr/{number}/head");
        let target_ref = format!("refs/rw/pr/{number}/target");
        let head_spec = format!("+refs/pull/{number}/head:{head_ref}");
        let target_spec = target.map(|source| format!("+{source}:{target_ref}"));

        let fetch = |refspecs: &[&str]| -> Result<bool> {
            // Credential prompts and progress belong to the user's terminal.
            let status = self
                .command()
                // FETCH_HEAD belongs to the user's own fetches and pulls.
                .args([
                    "fetch",
                    "--no-tags",
                    "--no-write-fetch-head",
                    "--quiet",
                    "--end-of-options",
                ])
                .arg(remote)
                .args(refspecs)
                .stdout(Stdio::null())
                .status()
                .map_err(Error::GitNotFound)?;
            Ok(status.success())
        };
        let no_pull_request = || Error::Git {
            command: format!("fetch {remote} {head_spec}"),
            stderr: format!(
                "could not fetch pull request {number} from `{remote}`; git's own message is above"
            ),
        };

        let Some(target_spec) = target_spec else {
            if !fetch(&[&head_spec])? {
                return Err(no_pull_request());
            }
            let head = self.commit(&head_ref)?.ok_or(Error::UnknownRevision(head_ref))?;
            return Ok(FetchedPullRequest { head, target: None });
        };
        if !fetch(&[&head_spec, &target_spec])? {
            // One fetch failed for both. Asking for the head alone tells which
            // of the two the remote does not have.
            if !fetch(&[&head_spec])? {
                return Err(no_pull_request());
            }
            return Err(Error::NoPullRequestTarget {
                remote: remote.to_owned(),
                target: target.unwrap_or_default().to_owned(),
                number,
            });
        }
        let head = self.commit(&head_ref)?.ok_or(Error::UnknownRevision(head_ref))?;
        let target = self.commit(&target_ref)?.ok_or(Error::UnknownRevision(target_ref))?;
        Ok(FetchedPullRequest { head, target: Some(target) })
    }

    /// The content of a file as it is at a revision, or `None` if the
    /// revision has no such file.
    pub fn file_at(&self, revision: &str, path: &str) -> Result<Option<Vec<u8>>> {
        let object = format!("{revision}:{path}");
        self.probe(["cat-file", "blob", "--end-of-options", &object])
    }

    /// The paths that differ between two trees, without rename detection.
    pub fn changed_entries(&self, base_tree: &str, head_tree: &str) -> Result<Vec<RawChange>> {
        let args = [
            "diff-tree",
            "-r",
            "-z",
            "--raw",
            "--no-abbrev",
            "--no-renames",
            "--no-ext-diff",
            "--ignore-submodules=none",
            "--end-of-options",
            base_tree,
            head_tree,
        ];
        let output = self.run(args)?;
        parse_raw_diff(&output.stdout).map_err(|detail| Error::UnexpectedGitOutput {
            command: "diff-tree --raw".into(),
            detail,
        })
    }

    /// Every file in a tree, at any depth, by its path as git stores it. A
    /// submodule is listed with the commit it points at.
    pub fn tree_files(&self, tree: &str) -> Result<Vec<(Vec<u8>, TreeEntry)>> {
        let output = self.run(["ls-tree", "-r", "-z", "--full-tree", "--end-of-options", tree])?;
        parse_tree_listing(&output.stdout)
            .map_err(|detail| Error::UnexpectedGitOutput { command: "ls-tree -r".into(), detail })
    }

    /// Starts a reader for objects. One `git cat-file --batch-command` process
    /// serves every question: an object's size alone, or its content.
    pub fn objects(&self) -> Result<ObjectReader> {
        let mut child = self
            .command()
            .args(["cat-file", "--batch-command"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(Error::GitNotFound)?;
        let stdin = child.stdin.take().expect("stdin was piped");
        let stdout = BufReader::new(child.stdout.take().expect("stdout was piped"));
        Ok(ObjectReader { child, stdin: Some(stdin), stdout })
    }
}

/// Reads blobs through one long-lived `git cat-file --batch-command` process.
#[derive(Debug)]
pub struct ObjectReader {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl ObjectReader {
    /// Sends one command and reads the line that answers it: `<id> <type>
    /// <size>`, or `<id> missing`. Returns the size of a blob.
    fn ask(&mut self, command: &str, id: &str) -> Result<u64> {
        let unexpected = |detail: String| Error::UnexpectedGitOutput {
            command: "cat-file --batch-command".into(),
            detail,
        };
        let io = |e| Error::io("cannot talk to `git cat-file --batch-command`", e);

        let stdin = self.stdin.as_mut().expect("stdin is open until drop");
        stdin.write_all(format!("{command} {id}\n").as_bytes()).map_err(io)?;
        stdin.flush().map_err(io)?;

        let mut header = String::new();
        self.stdout.read_line(&mut header).map_err(io)?;
        let fields: Vec<&str> = header.split_whitespace().collect();
        match fields.as_slice() {
            [_, "blob", size] => size.parse().map_err(|_| unexpected(header.clone())),
            [_, "missing"] => Err(Error::MissingObject { id: id.to_owned() }),
            _ => Err(unexpected(format!("for object {id}: {}", header.trim_end()))),
        }
    }

    /// The size of a blob in bytes, without reading it.
    pub fn size(&mut self, id: &str) -> Result<u64> {
        self.ask("info", id)
    }

    /// The content of a blob.
    pub fn blob(&mut self, id: &str) -> Result<Vec<u8>> {
        let io = |e| Error::io("cannot talk to `git cat-file --batch-command`", e);
        let size = self.ask("contents", id)?;
        let size = usize::try_from(size).map_err(|_| Error::UnexpectedGitOutput {
            command: "cat-file --batch-command".into(),
            detail: format!("object {id} is {size} bytes, more than this machine can hold"),
        })?;
        let mut content = vec![0; size];
        self.stdout.read_exact(&mut content).map_err(io)?;
        let mut newline = [0; 1];
        self.stdout.read_exact(&mut newline).map_err(io)?;
        Ok(content)
    }
}

impl Drop for ObjectReader {
    fn drop(&mut self) {
        // Closing stdin tells git to exit; then reap it.
        drop(self.stdin.take());
        let _ = self.child.wait();
    }
}

/// What fetching a pull request brought in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedPullRequest {
    /// The commit at the pull request's head.
    pub head: String,
    /// The commit at the tip of the branch it is compared against, when that
    /// was fetched too.
    pub target: Option<String>,
}

/// The working tree, recorded as a tree object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// The tree's ID.
    pub tree: String,
    /// What could not be recorded, in words. See [`rw_protocol::Subject::notes`].
    pub notes: Vec<String>,
}

/// Copies the user's index to a scratch file, keeping its modification time.
///
/// Git treats an index entry as possibly stale when the file's timestamp is
/// not older than the index's own, and checks its content. A copy with a
/// fresh timestamp makes every entry look older than the index, so a file
/// edited in the same second it was last staged would be taken as unchanged
/// and the edit left out of the snapshot. `std::fs::copy` keeps the timestamp
/// on macOS and not on Linux.
fn copy_index(from: &Path, to: &Path) -> Result<()> {
    let failed = |e| Error::io(format!("cannot copy {}", from.display()), e);
    std::fs::copy(from, to).map_err(failed)?;
    let modified = std::fs::metadata(from).and_then(|meta| meta.modified()).map_err(failed)?;
    std::fs::File::options()
        .write(true)
        .open(to)
        .and_then(|file| file.set_modified(modified))
        .map_err(failed)
}

/// The path git names when it refuses to add a directory that holds a
/// repository with no commits: `error: '<path>' does not have a commit checked out`.
fn unborn_repository(stderr: &[u8]) -> Option<Vec<u8>> {
    stderr.split(|byte| *byte == b'\n').find_map(|line| {
        let path = line.strip_prefix(b"error: '")?;
        let path = path.strip_suffix(b"' does not have a commit checked out")?;
        Some(path.strip_suffix(b"/").unwrap_or(path).to_vec())
    })
}

#[cfg(unix)]
fn os_string(bytes: Vec<u8>) -> std::ffi::OsString {
    use std::os::unix::ffi::OsStringExt;
    std::ffi::OsString::from_vec(bytes)
}

#[cfg(not(unix))]
fn os_string(bytes: Vec<u8>) -> std::ffi::OsString {
    String::from_utf8_lossy(&bytes).into_owned().into()
}

/// Removes scratch files an `rw` that was killed left behind. Anything older
/// than an hour cannot belong to a snapshot still being taken.
fn sweep_stale_scratch(scratch: &Path) {
    let Ok(entries) = std::fs::read_dir(scratch) else { return };
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > std::time::Duration::from_secs(3600));
        if old && entry.file_name().to_string_lossy().starts_with("index-") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Removes a scratch file when it goes out of scope.
struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        // git leaves `<index>.lock` behind only if it was killed mid-write.
        let mut lock = self.0.clone().into_os_string();
        lock.push(".lock");
        let _ = std::fs::remove_file(lock);
    }
}

fn describe(args: &[std::ffi::OsString]) -> String {
    args.iter().map(|arg| arg.to_string_lossy()).collect::<Vec<_>>().join(" ")
}

fn check(command: &str, output: Output) -> Result<Output> {
    if output.status.success() {
        Ok(output)
    } else {
        Err(Error::Git {
            command: command.to_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        })
    }
}

fn text_of(stdout: &[u8]) -> String {
    String::from_utf8_lossy(stdout).trim_end_matches(['\n', '\r']).to_owned()
}

/// Parses `git --version` output such as `git version 2.39.3 (Apple Git-146)`.
pub fn parse_git_version(text: &str) -> Option<GitVersion> {
    let number = text.strip_prefix("git version ")?.split_whitespace().next()?;
    let mut parts = number.split('.').map(|part| {
        // Tolerate suffixes such as `2.52.0-rc1` or `2.47.1.windows.1`.
        let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<u32>().ok()
    });
    Some(GitVersion {
        major: parts.next()??,
        minor: parts.next()??,
        patch: parts.next().flatten().unwrap_or(0),
    })
}

/// Parses `git diff-tree -r -z --raw --no-abbrev` output:
/// `:<old mode> <new mode> <old id> <new id> <status>\0<path>\0`, repeated.
fn parse_raw_diff(output: &[u8]) -> std::result::Result<Vec<RawChange>, String> {
    let mut changes = Vec::new();
    let mut fields = output.split(|&byte| byte == 0);
    while let Some(meta) = fields.next() {
        if meta.is_empty() {
            continue; // the empty field after the final NUL
        }
        let meta = std::str::from_utf8(meta).map_err(|_| "entry header is not UTF-8".to_owned())?;
        let path = fields.next().ok_or_else(|| format!("no path after `{meta}`"))?;
        let parts: Vec<&str> = meta.split(' ').collect();
        let [old_mode, new_mode, old_id, new_id, _status] = parts.as_slice() else {
            return Err(format!("cannot parse entry header `{meta}`"));
        };
        let old_mode = old_mode.strip_prefix(':').ok_or_else(|| format!("no `:` in `{meta}`"))?;
        let entry = |mode: &str, id: &str| -> std::result::Result<Option<TreeEntry>, String> {
            let mode = u32::from_str_radix(mode, 8).map_err(|_| format!("bad mode in `{meta}`"))?;
            Ok((mode != 0).then(|| TreeEntry { mode, id: id.to_owned() }))
        };
        changes.push(RawChange {
            path: path.to_vec(),
            old: entry(old_mode, old_id)?,
            new: entry(new_mode, new_id)?,
        });
    }
    Ok(changes)
}

/// Parses `git ls-tree -r -z` output: `<mode> <type> <id>\t<path>\0`, repeated.
fn parse_tree_listing(output: &[u8]) -> std::result::Result<Vec<(Vec<u8>, TreeEntry)>, String> {
    let mut files = Vec::new();
    for record in output.split(|&byte| byte == 0).filter(|record| !record.is_empty()) {
        let tab = record
            .iter()
            .position(|&byte| byte == b'\t')
            .ok_or_else(|| format!("no tab in `{}`", String::from_utf8_lossy(record)))?;
        let meta = std::str::from_utf8(&record[..tab])
            .map_err(|_| "entry header is not UTF-8".to_owned())?;
        let parts: Vec<&str> = meta.split(' ').collect();
        let [mode, _kind, id] = parts.as_slice() else {
            return Err(format!("cannot parse entry header `{meta}`"));
        };
        let mode = u32::from_str_radix(mode, 8).map_err(|_| format!("bad mode in `{meta}`"))?;
        files.push((record[tab + 1..].to_vec(), TreeEntry { mode, id: (*id).to_owned() }));
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tree_listings() {
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let output = format!(
            "100644 blob {a}\tsrc/main.rs\0100755 blob {b}\tbin/a tool\twith a tab\0160000 commit {a}\tvendor/lib\0"
        );
        let files = parse_tree_listing(output.as_bytes()).expect("well-formed output");
        assert_eq!(files.len(), 3);
        assert_eq!(
            files[0],
            (b"src/main.rs".to_vec(), TreeEntry { mode: 0o100644, id: a.clone() })
        );
        // Only the first tab separates; a path may hold one.
        assert_eq!(files[1].0, b"bin/a tool\twith a tab");
        assert_eq!(files[2].1, TreeEntry { mode: MODE_GITLINK, id: a });
        assert_eq!(parse_tree_listing(b"").expect("an empty tree"), vec![]);
        assert!(parse_tree_listing(b"100644 blob\tpath\0").is_err());
    }

    #[test]
    fn parses_git_versions() {
        let version = |text| parse_git_version(text).map(|v| (v.major, v.minor, v.patch));
        assert_eq!(version("git version 2.39.3 (Apple Git-146)"), Some((2, 39, 3)));
        assert_eq!(version("git version 2.52.0"), Some((2, 52, 0)));
        assert_eq!(version("git version 2.47.1.windows.1"), Some((2, 47, 1)));
        assert_eq!(version("git version 2.50.0-rc1"), Some((2, 50, 0)));
        assert_eq!(version("git version 3.0"), Some((3, 0, 0)));
        assert_eq!(version("not git"), None);
        assert!(GitVersion { major: 2, minor: 39, patch: 3 } >= MIN_GIT_VERSION);
        assert!(GitVersion { major: 2, minor: 38, patch: 9 } < MIN_GIT_VERSION);
    }

    #[test]
    fn parses_raw_diff_entries() {
        let zeros = "0".repeat(40);
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let output = format!(
            ":100644 100644 {a} {b} M\0src/main.rs\0:000000 100755 {zeros} {b} A\0bin/new tool\0:100644 000000 {a} {zeros} D\0old.txt\0"
        );
        let changes = parse_raw_diff(output.as_bytes()).expect("well-formed output");
        assert_eq!(changes.len(), 3);

        assert_eq!(changes[0].path, b"src/main.rs");
        assert_eq!(changes[0].old, Some(TreeEntry { mode: 0o100644, id: a.clone() }));
        assert_eq!(changes[0].new, Some(TreeEntry { mode: 0o100644, id: b.clone() }));

        assert_eq!(changes[1].path, b"bin/new tool");
        assert_eq!(changes[1].old, None);
        assert_eq!(changes[1].new, Some(TreeEntry { mode: 0o100755, id: b }));

        assert_eq!(changes[2].path, b"old.txt");
        assert_eq!(changes[2].old, Some(TreeEntry { mode: 0o100644, id: a }));
        assert_eq!(changes[2].new, None);
    }

    #[test]
    fn rejects_malformed_raw_diff() {
        assert!(parse_raw_diff(b":100644 100644 M\0path\0").is_err());
        assert!(parse_raw_diff(b":100644 100644 aa bb M").is_err());
        assert_eq!(parse_raw_diff(b"").expect("empty output is no changes"), vec![]);
    }
}
