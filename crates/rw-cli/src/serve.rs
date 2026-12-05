//! `rw serve`: start the local server and show the subject's diff (D-07, D-27).

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use rw_core::config::{Layer, ServeLayer};
use rw_server::ServeOptions;

use crate::cli::ServeArgs;
use crate::context;
use crate::error::Result;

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
    if !rw_server::web_app_is_embedded() {
        eprintln!("rw: this rw was built without its web app; the page will say how to build it");
    }

    let open_browser = resolved.config.serve.open;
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
