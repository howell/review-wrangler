//! The command line: what `rw` accepts (Specifications → CLI).

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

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
    /// Start the local server and show the subject's diff in a browser
    Serve(ServeArgs),
    /// Check the setup rw depends on, and optionally write a diagnostic bundle
    Doctor(DoctorArgs),
}

/// How every command that takes a subject reads it.
#[derive(Debug, Args)]
pub struct SubjectArgs {
    /// What to review. Nothing: the working tree against HEAD, untracked
    /// files included. `main..feature`: a range. A branch name: that branch
    /// against its merge base with the default branch. A number: a pull request.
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
pub struct DoctorArgs {
    /// Print the report as JSON
    #[arg(long)]
    pub json: bool,

    /// Write the report to this file, for you to share if you choose.
    /// It holds paths and versions, never file contents. Nothing is sent anywhere.
    #[arg(long, value_name = "FILE")]
    pub bundle: Option<PathBuf>,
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
