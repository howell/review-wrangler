//! Rename and copy detection (Specifications → Hunk identity).
//!
//! RW detects renames and copies itself, at a fixed 50% similarity, because the
//! pairing decides which lines a hunk removes and adds and so feeds hunk IDs.
//! Everything here is part of hunk format `h1`.
//!
//! - **Destinations** are the files a subject adds.
//! - **Rename sources** are the files it deletes. **Copy sources** are the
//!   files it deletes or modifies, as with `git diff -C`.
//! - Two files with the same blob ID are 100% similar. Otherwise similarity is
//!   the bytes of the lines the two files share, counted as multisets, divided
//!   by the size of the larger file. Only regular text files are compared this
//!   way; binary files and symbolic links pair only when identical.
//! - Empty files and submodules never pair.
//! - Renames are assigned first, best score first, each source used once.
//!   Destinations left over then take their best copy source. Ties go to the
//!   smaller source path, then the smaller destination path.

use std::cmp::Ordering;
use std::collections::HashMap;

use super::lines::split_lines;

/// Two files pair when they are at least this similar, in percent.
pub const SIMILARITY_THRESHOLD: u64 = 50;

/// Line-by-line comparison is skipped when there are more than this many
/// source and destination pairs to score. Identical files still pair.
pub const MAX_SCORED_PAIRS: u64 = 1_000_000;

/// What kind of file a tree entry is, for pairing purposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileClass {
    /// A regular file, executable or not.
    Regular,
    SymbolicLink,
    /// A submodule. Never pairs.
    Submodule,
}

/// One side of a possible pairing.
#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    pub path: &'a [u8],
    pub blob: &'a str,
    pub class: FileClass,
    pub size: u64,
    /// The content, when the file is regular text. `None` keeps the file out
    /// of line-by-line comparison.
    pub text: Option<&'a [u8]>,
}

/// Where a paired destination came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// An index into the deleted files.
    Deleted(usize),
    /// An index into the modified files.
    Modified(usize),
}

/// A destination paired with its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pairing {
    pub source: Source,
    /// An index into the added files.
    pub destination: usize,
    /// True for a rename: the source is a deleted file no other destination took.
    pub rename: bool,
    /// How alike the two files are, in percent, rounded down.
    pub similarity: u8,
}

/// Pairs added files with the deleted or modified files they came from.
pub fn detect(
    deleted: &[Candidate<'_>],
    modified: &[Candidate<'_>],
    added: &[Candidate<'_>],
) -> Vec<Pairing> {
    let mut bags = LineBags::default();
    let mut pairings = Vec::new();
    let mut source_taken = vec![false; deleted.len()];
    let mut destination_taken = vec![false; added.len()];

    // Renames: every deleted file against every added file, best first.
    let score_lines = within_limit(deleted.len(), added.len());
    let mut scored: Vec<(Score, usize, usize)> = Vec::new();
    for (source, from) in deleted.iter().enumerate() {
        for (destination, to) in added.iter().enumerate() {
            if let Some(score) = score(from, to, score_lines, &mut bags) {
                scored.push((score, source, destination));
            }
        }
    }
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| deleted[a.1].path.cmp(deleted[b.1].path))
            .then_with(|| added[a.2].path.cmp(added[b.2].path))
    });
    for (score, source, destination) in scored {
        if source_taken[source] || destination_taken[destination] {
            continue;
        }
        source_taken[source] = true;
        destination_taken[destination] = true;
        pairings.push(Pairing {
            source: Source::Deleted(source),
            destination,
            rename: true,
            similarity: score.percent(),
        });
    }

    // Copies: each remaining added file takes its best source, deleted or modified.
    let remaining = destination_taken.iter().filter(|taken| !**taken).count();
    let score_lines = within_limit(deleted.len() + modified.len(), remaining);
    let sources = || {
        let deleted = deleted.iter().enumerate().map(|(i, c)| (Source::Deleted(i), c));
        let modified = modified.iter().enumerate().map(|(i, c)| (Source::Modified(i), c));
        deleted.chain(modified)
    };
    for (destination, to) in added.iter().enumerate() {
        if destination_taken[destination] {
            continue;
        }
        let mut best: Option<(Score, Source, &[u8])> = None;
        for (source, from) in sources() {
            let Some(score) = score(from, to, score_lines, &mut bags) else {
                continue;
            };
            let better = match &best {
                None => true,
                Some((best_score, _, best_path)) => {
                    score.cmp(best_score).then_with(|| best_path.cmp(&from.path))
                        == Ordering::Greater
                }
            };
            if better {
                best = Some((score, source, from.path));
            }
        }
        if let Some((score, source, _)) = best {
            pairings.push(Pairing {
                source,
                destination,
                rename: false,
                similarity: score.percent(),
            });
        }
    }

    pairings.sort_by_key(|pairing| pairing.destination);
    pairings
}

fn within_limit(sources: usize, destinations: usize) -> bool {
    (sources as u64).saturating_mul(destinations as u64) <= MAX_SCORED_PAIRS
}

/// How alike two files are: `shared / larger`, kept as a fraction so that
/// comparisons are exact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Score {
    shared: u64,
    larger: u64,
}

impl Score {
    const IDENTICAL: Score = Score { shared: 1, larger: 1 };

    fn meets_threshold(&self) -> bool {
        u128::from(self.shared) * 100 >= u128::from(self.larger) * u128::from(SIMILARITY_THRESHOLD)
    }

    fn percent(&self) -> u8 {
        (u128::from(self.shared) * 100 / u128::from(self.larger)) as u8
    }
}

impl Ord for Score {
    fn cmp(&self, other: &Self) -> Ordering {
        let left = u128::from(self.shared) * u128::from(other.larger);
        let right = u128::from(other.shared) * u128::from(self.larger);
        left.cmp(&right)
    }
}

impl PartialOrd for Score {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The score of a pair, if the two files may pair at all.
fn score<'a>(
    from: &Candidate<'a>,
    to: &Candidate<'a>,
    score_lines: bool,
    bags: &mut LineBags<'a>,
) -> Option<Score> {
    if from.class != to.class || from.class == FileClass::Submodule {
        return None;
    }
    if from.size == 0 || to.size == 0 {
        return None;
    }
    if from.blob == to.blob {
        return Some(Score::IDENTICAL);
    }
    if !score_lines || from.class != FileClass::Regular {
        return None;
    }
    let (from_text, to_text) = (from.text?, to.text?);
    let larger = from.size.max(to.size);
    let smaller = from.size.min(to.size);
    // The shared bytes cannot exceed the smaller file, so a pair this lopsided
    // cannot reach the threshold.
    if !(Score { shared: smaller, larger }).meets_threshold() {
        return None;
    }
    let shared = bags.shared_bytes(from.blob, from_text, to.blob, to_text);
    let score = Score { shared, larger };
    score.meets_threshold().then_some(score)
}

/// Each file's lines as a multiset, built once per blob.
#[derive(Default)]
struct LineBags<'a> {
    by_blob: HashMap<&'a str, HashMap<&'a [u8], u64>>,
}

impl<'a> LineBags<'a> {
    fn bag(&mut self, blob: &'a str, text: &'a [u8]) {
        self.by_blob.entry(blob).or_insert_with(|| {
            let mut bag: HashMap<&[u8], u64> = HashMap::new();
            for line in split_lines(text) {
                *bag.entry(line).or_default() += 1;
            }
            bag
        });
    }

    /// The bytes of the lines two files have in common, counting a line that
    /// appears several times as many times as it appears in both.
    fn shared_bytes(&mut self, a: &'a str, a_text: &'a [u8], b: &'a str, b_text: &'a [u8]) -> u64 {
        self.bag(a, a_text);
        self.bag(b, b_text);
        let (a, b) = (&self.by_blob[a], &self.by_blob[b]);
        let (small, large) = if a.len() <= b.len() { (a, b) } else { (b, a) };
        small
            .iter()
            .map(|(line, count)| {
                let both = (*count).min(large.get(line).copied().unwrap_or(0));
                both * line.len() as u64
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text<'a>(path: &'a str, blob: &'a str, content: &'a str) -> Candidate<'a> {
        Candidate {
            path: path.as_bytes(),
            blob,
            class: FileClass::Regular,
            size: content.len() as u64,
            text: Some(content.as_bytes()),
        }
    }

    fn binary<'a>(path: &'a str, blob: &'a str, size: u64) -> Candidate<'a> {
        Candidate { path: path.as_bytes(), blob, class: FileClass::Regular, size, text: None }
    }

    /// Ten distinct ten-byte lines.
    const TEN: &str = "line   01\nline   02\nline   03\nline   04\nline   05\nline   06\nline   07\nline   08\nline   09\nline   10\n";

    fn replace_lines(content: &str, count: usize) -> String {
        content
            .lines()
            .enumerate()
            .map(
                |(i, line)| {
                    if i < count { format!("other  {i:02}\n") } else { format!("{line}\n") }
                },
            )
            .collect()
    }

    #[test]
    fn an_identical_file_is_a_pure_rename() {
        let deleted = [text("old.txt", "aaa", TEN)];
        let added = [text("new.txt", "aaa", TEN)];
        assert_eq!(
            detect(&deleted, &[], &added),
            vec![Pairing {
                source: Source::Deleted(0),
                destination: 0,
                rename: true,
                similarity: 100
            }]
        );
    }

    #[test]
    fn similarity_is_shared_line_bytes_over_the_larger_file() {
        let edited = replace_lines(TEN, 3);
        let deleted = [text("old.txt", "aaa", TEN)];
        let added = [text("new.txt", "bbb", &edited)];
        let pairings = detect(&deleted, &[], &added);
        assert_eq!(pairings.len(), 1);
        assert_eq!(pairings[0].similarity, 70);
        assert!(pairings[0].rename);
    }

    #[test]
    fn exactly_half_pairs_and_just_under_half_does_not() {
        let half = replace_lines(TEN, 5);
        let deleted = [text("old.txt", "aaa", TEN)];
        let added = [text("new.txt", "bbb", &half)];
        assert_eq!(detect(&deleted, &[], &added)[0].similarity, 50);

        let under = replace_lines(TEN, 6);
        let added = [text("new.txt", "ccc", &under)];
        assert_eq!(detect(&deleted, &[], &added), vec![]);
    }

    #[test]
    fn the_larger_file_sets_the_scale() {
        // Every line of the small file is in the large one, but the large
        // file is more than twice the size.
        let small = "line   01\nline   02\n";
        let deleted = [text("old.txt", "aaa", TEN)];
        let added = [text("new.txt", "bbb", small)];
        assert_eq!(detect(&deleted, &[], &added), vec![]);
    }

    #[test]
    fn repeated_lines_count_as_often_as_both_files_have_them() {
        let old = "x\nx\nx\nx\n";
        let new = "x\nx\ny\ny\n";
        let deleted = [text("old.txt", "aaa", old)];
        let added = [text("new.txt", "bbb", new)];
        assert_eq!(detect(&deleted, &[], &added)[0].similarity, 50);
    }

    #[test]
    fn the_best_match_wins_and_each_source_renames_once() {
        let close = replace_lines(TEN, 1);
        let far = replace_lines(TEN, 4);
        let deleted = [text("old.txt", "aaa", TEN)];
        let added = [text("a-far.txt", "bbb", &far), text("b-close.txt", "ccc", &close)];
        assert_eq!(
            detect(&deleted, &[], &added),
            vec![
                // The source is already taken, so the weaker match is a copy.
                Pairing {
                    source: Source::Deleted(0),
                    destination: 0,
                    rename: false,
                    similarity: 60
                },
                Pairing {
                    source: Source::Deleted(0),
                    destination: 1,
                    rename: true,
                    similarity: 90
                },
            ]
        );
    }

    #[test]
    fn ties_go_to_the_smaller_paths() {
        let deleted = [text("b-old.txt", "aaa", TEN), text("a-old.txt", "aaa", TEN)];
        let added = [text("z-new.txt", "aaa", TEN), text("y-new.txt", "aaa", TEN)];
        assert_eq!(
            detect(&deleted, &[], &added),
            vec![
                Pairing {
                    source: Source::Deleted(0),
                    destination: 0,
                    rename: true,
                    similarity: 100
                },
                Pairing {
                    source: Source::Deleted(1),
                    destination: 1,
                    rename: true,
                    similarity: 100
                },
            ],
            "a-old pairs with y-new, then b-old with z-new"
        );
    }

    #[test]
    fn a_modified_file_can_be_copied_but_not_renamed() {
        let modified = [text("kept.txt", "aaa", TEN)];
        let added = [text("copy.txt", "aaa", TEN)];
        assert_eq!(
            detect(&[], &modified, &added),
            vec![Pairing {
                source: Source::Modified(0),
                destination: 0,
                rename: false,
                similarity: 100
            }]
        );
    }

    #[test]
    fn a_rename_is_preferred_to_a_better_copy() {
        let close = replace_lines(TEN, 1);
        let far = replace_lines(TEN, 4);
        let deleted = [text("gone.txt", "aaa", &far)];
        let modified = [text("kept.txt", "bbb", &close)];
        let added = [text("new.txt", "ccc", TEN)];
        let pairings = detect(&deleted, &modified, &added);
        assert_eq!(pairings.len(), 1);
        assert_eq!(pairings[0].source, Source::Deleted(0));
        assert!(pairings[0].rename);
    }

    #[test]
    fn binary_files_pair_only_when_identical() {
        let deleted = [binary("old.png", "aaa", 100)];
        assert_eq!(detect(&deleted, &[], &[binary("new.png", "aaa", 100)]).len(), 1);
        assert_eq!(detect(&deleted, &[], &[binary("new.png", "bbb", 100)]), vec![]);
    }

    #[test]
    fn empty_files_and_other_kinds_never_pair() {
        let empty_old = [text("old.txt", "eee", "")];
        let empty_new = [text("new.txt", "eee", "")];
        assert_eq!(detect(&empty_old, &[], &empty_new), vec![]);

        let link = Candidate {
            path: b"link",
            blob: "aaa",
            class: FileClass::SymbolicLink,
            size: TEN.len() as u64,
            text: None,
        };
        let file = [text("file.txt", "aaa", TEN)];
        assert_eq!(detect(&[link], &[], &file), vec![], "a link and a file are different kinds");

        let module = Candidate { class: FileClass::Submodule, ..link };
        assert_eq!(detect(&[module], &[], &[module]), vec![]);
    }

    #[test]
    fn scores_compare_exactly() {
        let third = Score { shared: 1, larger: 3 };
        let half = Score { shared: 5, larger: 10 };
        assert!(half > third);
        assert_eq!(Score { shared: 2, larger: 4 }.cmp(&half), Ordering::Equal);
        assert!(half.meets_threshold());
        assert!(!Score { shared: 499, larger: 1000 }.meets_threshold());
        assert_eq!(Score { shared: 999, larger: 1000 }.percent(), 99);
    }
}
