//! The command line: what `rw` accepts (Specifications → CLI).

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

/// Review Wrangler: a local-first code review workbench.
#[derive(Debug, Parser)]
#[command(name = "rw", version, propagate_version = true, arg_required_else_help = true)]
pub struct Cli {
    /// Run as if rw was started in this directory
    #[arg(short = 'C', value_name = "DIR", global = true)]
    pub directory: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Print the subject's diff, with a hunk ID after each hunk header
    Diff(DiffArgs),
    /// List the subject's hunks and their IDs
    Hunks(HunksArgs),
    /// Review the subject in a browser, through its map
    Review(ReviewArgs),
    /// Start the local server and print the link to it, without opening a browser
    Serve(ServeArgs),
    /// Check the setup rw depends on, and optionally write a diagnostic bundle
    Doctor(DoctorArgs),
    /// Record the working tree so that it can be reviewed before it is committed
    Snapshot(SnapshotArgs),
    /// Write, check, store and read maps
    Map(MapArgs),
    /// See and change what you have accepted on a subject
    Brain(BrainArgs),
    /// Write, read and export your comments on a subject
    Comments(CommentsArgs),
    /// Write a note to RW's local log, such as something that got in your way
    Note(NoteArgs),
}

/// How every command that takes a subject reads it.
#[derive(Debug, Args)]
pub struct SubjectArgs {
    /// What to review. Nothing: the working tree against HEAD, untracked
    /// files included. `main..feature`: a range. A branch name: that branch
    /// against its merge base with the default branch. A number: a pull
    /// request. `snapshot:3`: a snapshot, as `rw snapshot` printed it.
    #[arg(value_name = "SUBJECT")]
    pub subject: Option<String>,

    /// Review a pull request by number, fetched read-only from the remote
    #[arg(long, value_name = "NUMBER")]
    pub pr: Option<u64>,

    /// Review a branch or revision by name, even one that is all digits
    #[arg(long, value_name = "NAME")]
    pub rev: Option<String>,

    /// Compare against this branch or revision instead of the default branch
    #[arg(long, value_name = "REV")]
    pub base: Option<String>,

    /// The remote pull requests are fetched from [default: origin]
    #[arg(long, value_name = "NAME")]
    pub remote: Option<String>,
}

#[derive(Debug, Args)]
pub struct DiffArgs {
    #[command(flatten)]
    pub subject: SubjectArgs,

    /// Print the diff as JSON: files, hunks, hunk IDs and lines
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct HunksArgs {
    #[command(flatten)]
    pub subject: SubjectArgs,

    /// Print the hunks as JSON, without their lines
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct ServeArgs {
    #[command(flatten)]
    pub subject: SubjectArgs,

    /// The port to listen on, on 127.0.0.1 [default: any free port]
    #[arg(long, value_name = "PORT")]
    pub port: Option<u16>,

    /// Open the sign-in link in the default browser
    #[arg(long, overrides_with = "no_open")]
    pub open: bool,

    /// Do not open a browser, even if config says to
    #[arg(long, overrides_with = "open")]
    pub no_open: bool,
}

#[derive(Debug, Args)]
pub struct ReviewArgs {
    #[command(flatten)]
    pub subject: SubjectArgs,

    /// The port to listen on, on 127.0.0.1 [default: any free port]
    #[arg(long, value_name = "PORT")]
    pub port: Option<u16>,

    /// Print the sign-in link without opening a browser
    #[arg(long)]
    pub no_open: bool,
}

#[derive(Debug, Args)]
pub struct DoctorArgs {
    /// Print the report as JSON
    #[arg(long)]
    pub json: bool,

    /// Write the report to this file, for you to share if you choose.
    /// It holds paths and versions, never file contents. Nothing is sent anywhere.
    #[arg(long, value_name = "FILE")]
    pub bundle: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct SnapshotArgs {
    /// Print what was recorded as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct MapArgs {
    #[command(subcommand)]
    pub command: MapCommand,
}

#[derive(Debug, Subcommand)]
pub enum MapCommand {
    /// Write the starting map of a subject: valid, with every hunk in Unmapped
    Init(MapInitArgs),
    /// Check a map against the subject: its format, coverage and citations
    Validate(MapValidateArgs),
    /// Check a map and, if it is valid, store it as the map of the subject
    Draft(MapDraftArgs),
    /// Print a ready-made citation of lines of a file, with the blob ID and the quote
    Cite(MapCiteArgs),
    /// Print the subject's map: the one a person or an agent wrote, or the starting map
    Show(MapShowArgs),
    /// List the revisions of the subject's map, newest first
    Log(MapLogArgs),
    /// Print the subject's map for sharing, without the data of private snippets
    Export(MapExportArgs),
}

#[derive(Debug, Args)]
pub struct MapInitArgs {
    #[command(flatten)]
    pub subject: SubjectArgs,

    /// Write the map to this file instead of printing it
    #[arg(short, long, value_name = "FILE")]
    pub output: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct MapValidateArgs {
    #[command(flatten)]
    pub subject: SubjectArgs,

    /// The map to check, or `-` to read it from standard input. Without it,
    /// the map RW has stored for the subject is checked
    #[arg(long, value_name = "FILE")]
    pub from: Option<PathBuf>,

    /// Print the report as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct MapDraftArgs {
    #[command(flatten)]
    pub subject: SubjectArgs,

    /// The map to store, or `-` to read it from standard input
    #[arg(long, value_name = "FILE")]
    pub from: PathBuf,

    /// Print the report as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct MapShowArgs {
    #[command(flatten)]
    pub subject: SubjectArgs,

    /// Show this revision instead of the newest, by its ID from `rw map log`
    #[arg(long, value_name = "ID")]
    pub revision: Option<String>,

    /// Print the map itself, as the JSON it was stored as
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct MapLogArgs {
    #[command(flatten)]
    pub subject: SubjectArgs,

    /// Print the revisions as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct MapExportArgs {
    #[command(flatten)]
    pub subject: SubjectArgs,

    /// Export this revision instead of the newest, by its ID from `rw map log`
    #[arg(long, value_name = "ID")]
    pub revision: Option<String>,

    /// Write the map to this file instead of printing it
    #[arg(short, long, value_name = "FILE")]
    pub output: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct BrainArgs {
    #[command(subcommand)]
    pub command: BrainCommand,
}

#[derive(Debug, Subcommand)]
pub enum BrainCommand {
    /// Show how much of the subject you have accepted, hunk by hunk
    Status(BrainStatusArgs),
    /// Accept hunks: record that you have read their lines at source level
    Accept(BrainTargetArgs),
    /// Forget that you accepted hunks. Nothing else removes an acceptance
    Forget(BrainTargetArgs),
}

#[derive(Debug, Args)]
pub struct BrainStatusArgs {
    #[command(flatten)]
    pub subject: SubjectArgs,

    /// Print the status as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct BrainTargetArgs {
    #[command(flatten)]
    pub subject: SubjectArgs,

    /// A hunk, by its ID. May be given more than once
    #[arg(long, value_name = "ID")]
    pub hunk: Vec<String>,

    /// Every hunk of a chapter of the subject's map, at any depth, by the node's ID
    #[arg(long, value_name = "ID")]
    pub chapter: Vec<String>,

    /// Every hunk the subject's map leaves unmapped
    #[arg(long)]
    pub unmapped: bool,

    /// Every hunk of the subject
    #[arg(long)]
    pub all: bool,

    /// How closely you read them. Only for accept
    #[arg(long, value_enum, default_value_t = Scrutiny::Read)]
    pub scrutiny: Scrutiny,

    /// Print the status afterwards as JSON
    #[arg(long)]
    pub json: bool,
}

/// How closely something was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Scrutiny {
    Skim,
    Read,
    Careful,
}

#[derive(Debug, Args)]
pub struct CommentsArgs {
    #[command(subcommand)]
    pub command: CommentsCommand,
}

#[derive(Debug, Subcommand)]
pub enum CommentsCommand {
    /// List the comments on the subject
    List(CommentListArgs),
    /// Write a comment about lines of a file or a chapter of the map
    Add(CommentAddArgs),
    /// Answer a comment
    Reply(CommentTextArgs),
    /// Replace a comment's text
    Edit(CommentTextArgs),
    /// Mark a comment as answered
    Resolve(CommentResolveArgs),
    /// Print the open comments as markdown, to paste into the author's agent
    Export(CommentExportArgs),
}

#[derive(Debug, Args)]
pub struct CommentListArgs {
    #[command(flatten)]
    pub subject: SubjectArgs,

    /// Include resolved comments
    #[arg(long)]
    pub all: bool,

    /// Print the comments as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct CommentAddArgs {
    #[command(flatten)]
    pub subject: SubjectArgs,

    /// The lines the comment is about: `<file>:<line>` or `<file>:<first>-<last>`
    #[arg(long, value_name = "FILE:LINES", conflicts_with = "chapter")]
    pub at: Option<String>,

    /// Which side of the subject the lines are read from
    #[arg(long, value_enum, default_value_t = CiteSide::Head)]
    pub side: CiteSide,

    /// The chapter of the map the comment is about, at any depth, by the node's ID
    #[arg(long, value_name = "ID")]
    pub chapter: Option<String>,

    /// The comment, or `-` to read it from standard input
    #[arg(long, value_name = "TEXT")]
    pub body: String,

    /// Print the comment as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct CommentTextArgs {
    /// The comment, by its ID from `rw comments list`
    #[arg(value_name = "ID")]
    pub id: String,

    #[command(flatten)]
    pub subject: SubjectArgs,

    /// The text, or `-` to read it from standard input
    #[arg(long, value_name = "TEXT")]
    pub body: String,

    /// Print the comment as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct CommentResolveArgs {
    /// The comment, by its ID from `rw comments list`
    #[arg(value_name = "ID")]
    pub id: String,

    #[command(flatten)]
    pub subject: SubjectArgs,

    /// Open the comment again
    #[arg(long)]
    pub reopen: bool,

    /// Print the comment as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct CommentExportArgs {
    #[command(flatten)]
    pub subject: SubjectArgs,

    /// The format to export in
    #[arg(long, value_enum, default_value_t = ExportFormat::Md)]
    pub format: ExportFormat,

    /// Include resolved comments
    #[arg(long)]
    pub all: bool,
}

/// What `rw comments export` can write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ExportFormat {
    /// Markdown, for pasting into an agent
    Md,
}

#[derive(Debug, Args)]
pub struct NoteArgs {
    /// The note
    #[arg(value_name = "TEXT")]
    pub text: String,
}

#[derive(Debug, Args)]
pub struct MapCiteArgs {
    /// The lines to cite: `<file>:<line>` or `<file>:<first>-<last>`
    #[arg(value_name = "FILE:LINES", required = true)]
    pub citations: Vec<String>,

    /// Which side of the subject the file is read from
    #[arg(long, value_enum, default_value_t = CiteSide::Head)]
    pub side: CiteSide,

    /// What is under review, as other commands take it: a branch, `main..feature`, a number
    #[arg(long, value_name = "SUBJECT")]
    pub subject: Option<String>,

    /// The subject is this pull request
    #[arg(long, value_name = "NUMBER")]
    pub pr: Option<u64>,

    /// The subject is this branch or revision, even one that is all digits
    #[arg(long, value_name = "NAME")]
    pub rev: Option<String>,

    /// Compare against this branch or revision instead of the default branch
    #[arg(long, value_name = "REV")]
    pub base: Option<String>,

    /// The remote pull requests are fetched from [default: origin]
    #[arg(long, value_name = "NAME")]
    pub remote: Option<String>,
}

impl MapCiteArgs {
    /// The subject, as every other command holds it.
    pub fn subject_args(&self) -> SubjectArgs {
        SubjectArgs {
            subject: self.subject.clone(),
            pr: self.pr,
            rev: self.rev.clone(),
            base: self.base.clone(),
            remote: self.remote.clone(),
        }
    }
}

/// A side of a subject, on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CiteSide {
    /// Before the change
    Base,
    /// After the change
    Head,
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn the_command_line_is_well_formed() {
        Cli::command().debug_assert();
    }
}
