//! The starting map: the map RW computes from the diff alone (D-35).
//!
//! It is valid, it holds one level 0 node, and every hunk is in `unmapped`.
//! `rw review` shows it when nobody has written a map, and a person or an
//! agent can start from it. From M2 the deterministic pre-pass adds a chapter
//! for each group it finds.

use rw_protocol::map::{
    MapAuthor, MapFormat, MapNode, MapSubject, NodeKind, Provenance, RwMap, UnknownFields,
};
use rw_protocol::{HunkFormat, SubjectKind};

use crate::rules::Change;

/// RW as the author of a map it computed without a model.
pub fn starting_authors() -> Vec<MapAuthor> {
    vec![MapAuthor::Rw { model: None, prompt_hash: None, unknown: UnknownFields::new() }]
}

/// The starting map of a change, stamped with the time it was made.
pub fn starting_map(change: &Change<'_>, created_at: &str) -> RwMap {
    let subject = change.subject;
    let short = |id: &str| id.chars().take(7).collect::<String>();
    let title = match (subject.kind, subject.pr) {
        (SubjectKind::Pr, Some(number)) => format!("Pull request {number}"),
        _ => subject.head.name.clone().unwrap_or_else(|| short(&subject.head.id)),
    };
    RwMap {
        format: MapFormat::V0,
        hunk_format: HunkFormat::H1,
        subject: MapSubject {
            base_tree: subject.base.tree.clone(),
            head_tree: subject.head.tree.clone(),
            base: subject.base.id.clone(),
            head: subject.head.id.clone(),
            forge: None,
            pr: subject.pr,
            unknown: UnknownFields::new(),
        },
        provenance: Provenance {
            authors: starting_authors(),
            replaces: None,
            rw_version: env!("CARGO_PKG_VERSION").to_owned(),
            created_at: created_at.to_owned(),
            unknown: UnknownFields::new(),
        },
        root: MapNode {
            id: "root".to_owned(),
            level: 0,
            kind: NodeKind::Summary,
            title,
            body: Vec::new(),
            cites: Vec::new(),
            covers: Vec::new(),
            see_also: None,
            risk: None,
            children: Vec::new(),
            unknown: UnknownFields::new(),
        },
        unmapped: change
            .files
            .iter()
            .flat_map(|file| file.hunks.iter().map(|hunk| hunk.id.clone()))
            .collect(),
        claims: Vec::new(),
        unknown: UnknownFields::new(),
    }
}
