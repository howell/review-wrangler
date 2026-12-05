# Review Wrangler design docs

| File | What it is |
|---|---|
| [bible.md](bible.md) | The RW Bible: principles, milestones, dogfood gates, design decisions D-01 to D-37, and specifications. The source of truth for RW's design. |
| [research-and-architecture.md](research-and-architecture.md) | The analysis behind the Bible: red team, prior art, research survey and the first architecture sketch. Background only; where it disagrees with the Bible, the Bible wins. |
| [mockups/](mockups/) | UI mockups as PNGs, one per screen. `mockups/html/` holds their HTML source. |

## Mockups

1. `01-Main.png`: bird's-eye overview (zoom level 0)
2. `02-Chapter.png`: chapter with sketches (levels 1 and 2)
3. `03-Snippets.png`: source and behavior snippets (level 3)
4. `04-Files.png`: classic file view with the map overlay
5. `05-Comment.png`: a comment linking several snippets, and its sinks
6. `06-Synthesis.png`: synthesis setup and progress
7. `07-Terminal.png`: CLI and TUI
8. `08-Since.png`: since your last review, after a push

The mockups predate snippet plugins (M6) and use made-up data for an example PR.

## Changing these docs

Change a design decision by editing its entry in `bible.md` in a pull request, and say in the PR what changed and why. Once RW can review its own PRs (milestone M3), review those PRs in RW.
