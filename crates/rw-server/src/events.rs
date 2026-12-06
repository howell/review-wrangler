//! Server events over a WebSocket (D-08; Specifications → Local protocol).
//!
//! A page that is open asks to be told when the state it shows changes: a
//! map is stored, lines are accepted, a comment is written. Most of those
//! changes are made by another process, an agent running `rw map draft` or a
//! person in a terminal, so the server cannot learn of them from its own
//! requests. It looks at the files instead. Each connection keeps what it
//! last saw of `.git/rw/` and looks again twice a second.
//!
//! An event names what changed and carries nothing else. The page asks again
//! through `/rpc`, so nothing reaches it by a second path.
//!
//! The route is behind the guard like every other (D-27): a browser sends
//! its Origin and its cookies with a WebSocket handshake, and a handshake
//! from another site, or without a session, is refused before it gets here.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use rw_protocol::event::{Event, EventName};

use crate::AppState;

/// How often a connection looks at the files.
const LOOK_EVERY: Duration = Duration::from_millis(500);

/// The page has nothing to say on this socket, so it may not say much.
const LARGEST_MESSAGE: usize = 1024;

/// Directories under `.git/rw/` are two deep at most. This stops a walk that
/// something has made deeper.
const DEEPEST: usize = 4;

/// `GET /events`: upgrades to a WebSocket and sends events until the page
/// goes away or the server stops.
pub(crate) async fn upgrade(State(state): State<AppState>, upgrade: WebSocketUpgrade) -> Response {
    upgrade
        .max_message_size(LARGEST_MESSAGE)
        .max_frame_size(LARGEST_MESSAGE)
        .on_upgrade(move |socket| watch(state, socket))
}

/// The directory under `.git/rw/` whose files an event is about.
fn directory_of(name: EventName) -> &'static str {
    match name {
        EventName::MapUpdated => "maps",
        EventName::BrainUpdated => "brains",
        EventName::CommentsUpdated => "comments",
    }
}

/// One stored file as far as noticing a change goes: where it is, when it
/// was last written and how long it is.
type Entry = (PathBuf, Option<SystemTime>, u64);

/// What one kind of state looked like: its files, in order.
type Seen = Vec<Entry>;

/// The stored files under a directory. Every store writes a file under
/// another name and renames it into place, so a file here is whole. One that
/// is still being written is not counted.
fn look(directory: &Path) -> Seen {
    fn walk(directory: &Path, depth: usize, seen: &mut Seen) {
        let Ok(entries) = std::fs::read_dir(directory) else { return };
        for entry in entries.flatten() {
            // Not followed if it is a link: RW writes none here.
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            if kind.is_dir() {
                if depth < DEEPEST {
                    walk(&path, depth + 1, seen);
                }
            } else if kind.is_file()
                && path.extension().is_some_and(|extension| extension == "json")
            {
                let Ok(metadata) = entry.metadata() else { continue };
                seen.push((path, metadata.modified().ok(), metadata.len()));
            }
        }
    }
    let mut seen = Vec::new();
    walk(directory, 0, &mut seen);
    seen.sort();
    seen
}

/// What every kind of state looks like now.
async fn look_at_all(state_dir: PathBuf) -> [Seen; 3] {
    let looked = tokio::task::spawn_blocking(move || {
        EventName::ALL.map(|name| look(&state_dir.join(directory_of(name))))
    });
    // If the look itself failed, say nothing changed and look again next time.
    looked.await.unwrap_or_default()
}

/// Sends an event for each kind of state that changes, until the page goes
/// away or the server stops.
async fn watch(state: AppState, mut socket: WebSocket) {
    let state_dir = state.git.state_dir();
    let mut stopping = state.stopping.subscribe();
    let mut seen = look_at_all(state_dir.clone()).await;
    let mut ticks = tokio::time::interval(LOOK_EVERY);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = ticks.tick() => {
                let now = look_at_all(state_dir.clone()).await;
                for (index, name) in EventName::ALL.into_iter().enumerate() {
                    if now[index] == seen[index] {
                        continue;
                    }
                    let event = serde_json::to_string(&Event::new(name))
                        .expect("an event is two strings");
                    if socket.send(Message::text(event)).await.is_err() {
                        return;
                    }
                }
                seen = now;
            }
            message = socket.recv() => match message {
                // The page went away, or said something that is not a WebSocket message.
                None | Some(Err(_) | Ok(Message::Close(_))) => return,
                // Whatever else it says is not acted on. axum answers pings itself.
                Some(Ok(_)) => {}
            },
            // The server is stopping. An open socket must not keep it running.
            _ = stopping.changed() => {
                let _ = socket.send(Message::Close(None)).await;
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_sees_stored_files_and_not_ones_being_written() {
        let directory = tempfile::tempdir().expect("a directory");
        let root = directory.path();
        assert_eq!(look(&root.join("not-there")), Vec::new());
        assert_eq!(look(root), Vec::new());

        std::fs::create_dir_all(root.join("a/b")).expect("writable");
        std::fs::write(root.join("a/one.json"), "{}").expect("writable");
        std::fs::write(root.join("a/b/two.json"), "{ }").expect("writable");
        // As the stores name a file while they write it.
        std::fs::write(root.join("a/.m1_0.123.tmp"), "half").expect("writable");
        std::fs::write(root.join("a/one.123.tmp"), "half").expect("writable");
        let first = look(root);
        let names: Vec<_> = first.iter().map(|(path, _, length)| (path.clone(), *length)).collect();
        assert_eq!(names, [(root.join("a/b/two.json"), 3), (root.join("a/one.json"), 2)]);

        // Nothing changed: the same again.
        assert_eq!(look(root), first);
        // A file written again, one added and one removed each show.
        std::fs::write(root.join("a/one.json"), "{ \"more\": 1 }").expect("writable");
        assert_ne!(look(root), first);
        std::fs::write(root.join("a/one.json"), "{}").expect("writable");
        std::fs::write(root.join("a/three.json"), "{}").expect("writable");
        assert_ne!(look(root), first);
        std::fs::remove_file(root.join("a/three.json")).expect("removable");
        std::fs::remove_file(root.join("a/b/two.json")).expect("removable");
        assert_ne!(look(root), first);
    }

    #[test]
    fn a_walk_stops_at_a_depth() {
        let directory = tempfile::tempdir().expect("a directory");
        let mut path = directory.path().to_path_buf();
        for level in 0..8 {
            path.push(format!("d{level}"));
            std::fs::create_dir(&path).expect("writable");
            std::fs::write(path.join("file.json"), "{}").expect("writable");
        }
        // The files in the first levels are seen, and the walk goes no deeper.
        assert_eq!(look(directory.path()).len(), DEEPEST);
    }
}
