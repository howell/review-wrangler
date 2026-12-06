//! `rw serve` and `rw review`: start the local server and show the subject
//! in a browser (D-07, D-27).
//!
//! `rw review` is the command for reviewing: it finds the subject's map,
//! says which map that is, and opens the browser. `rw serve` only serves, and
//! prints the link for whoever wants it.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use rw_core::config::{Layer, ServeLayer};
use rw_core::log::Log;
use rw_map::store::describe_authors;
use rw_protocol::MapSource;
use rw_server::ServeOptions;
use serde_json::json;

use crate::cli::{ReviewArgs, ServeArgs};
use crate::context::{self, Resolved};
use crate::error::Result;
use crate::render::visible;

pub fn run(directory: Option<&Path>, args: &ServeArgs) -> Result<()> {
    let open = match (args.open, args.no_open) {
        (true, _) => Some(true),
        (_, true) => Some(false),
        _ => None,
    };
    let flags = Layer { serve: ServeLayer { port: args.port, open }, ..Layer::default() };

    // Resolving once up front turns a bad subject into an error now, not a
    // broken page later.
    let resolved = context::resolve(directory, &args.subject, flags)?;
    eprintln!("rw: serving {}", context::describe(&resolved.subject));
    let open_browser = resolved.config.serve.open;
    serve(resolved, open_browser)
}

/// `rw review`: find the subject's map, say which it is, and open the browser.
pub fn review(directory: Option<&Path>, args: &ReviewArgs) -> Result<()> {
    let flags = Layer { serve: ServeLayer { port: args.port, open: None }, ..Layer::default() };
    let resolved = context::resolve(directory, &args.subject, flags)?;
    eprintln!("rw: reviewing {}", context::describe(&resolved.subject));

    // The page asks for the map itself. Looking it up here says which map it
    // will be before the browser opens, and stores the starting map if that
    // is the one.
    let view = rw_map::view::view(&resolved.git, resolved.subject.clone())?;
    match (view.source, &view.map, &view.revision) {
        (MapSource::Written, Some(map), Some(revision)) => {
            eprintln!(
                "rw: its map is revision {revision}, by {}",
                visible(&describe_authors(&map.provenance.authors))
            );
            if let Some(report) = view.report.as_ref().filter(|report| !report.valid) {
                eprintln!(
                    "rw: note: that map no longer passes RW's checks ({} problems). `rw map validate` lists them.",
                    report.problems.len()
                );
            }
        }
        (MapSource::Starting, _, _) => eprintln!(
            "rw: nobody has written a map of it yet, so RW shows its starting map: every hunk is in Unmapped"
        ),
        _ => eprintln!(
            "rw: the working tree has no map, so RW shows its diff. `rw snapshot` records it for review with a map."
        ),
    }
    let recorded = Log::new(&resolved.git, resolved.config.log).record(
        "review.opened",
        json!({ "subject": &view.subject, "map": view.source, "revision": &view.revision }),
    );
    if let Err(error) = recorded {
        eprintln!("rw: note: this review was not logged: {error}");
    }
    serve(resolved, !args.no_open)
}

/// Serves a resolved subject until Ctrl-C.
fn serve(resolved: Resolved, open_browser: bool) -> Result<()> {
    if !rw_server::web_app_is_embedded() {
        eprintln!("rw: this rw was built without its web app; the page will say how to build it");
    }
    let options = ServeOptions {
        git: resolved.git,
        spec: resolved.spec,
        sources: resolved.sources,
        base: resolved.options.base,
        port: resolved.config.serve.port,
    };
    rw_server::serve_blocking(options, |address, link| {
        // The link alone goes to stdout, so a script can read it.
        println!("{link}");
        let _ = std::io::stdout().flush();
        eprintln!(
            "rw: listening on http://{address}. The link above signs one browser in and works once."
        );
        eprintln!("rw: press Ctrl-C to stop");
        if open_browser && !launch_browser(link) {
            eprintln!("rw: could not open a browser; open the link yourself");
        }
    })?;
    Ok(())
}

/// Asks the desktop to open a link. Returns whether a launcher could be started.
fn launch_browser(link: &str) -> bool {
    let launcher = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    Command::new(launcher)
        .arg(link)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}
