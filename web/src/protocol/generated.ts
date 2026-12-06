// Generated from crates/rw-protocol by `mise run gen`. Do not edit.
// The Rust types are the source of truth (D-08); change them and regenerate.

/**
 * Whether an accepted line was added or removed by the change.
 */
export type AcceptedKind = 'added' | 'removed'
/**
 * A content hash that names a hunk: `h1_` followed by 32 lowercase hex digits. The same change gives the same ID on any machine.
 */
export type HunkId = string
/**
 * Which revision of a subject.
 */
export type Side = 'base' | 'head'
/**
 * One item in a node's body: an object with exactly one of these keys.
 */
export type BodyItem =
  | {
      prose: string
    }
  | {
      diagram: Diagram
    }
  | {
      snippet: Snippet
    }
/**
 * What a snippet attaches to: lines of code, a map node, a claim, or the whole subject.
 */
export type SnippetAnchor =
  | Anchor
  | {
      /**
       * A map node's `id`.
       */
      node: string
      [k: string]: unknown
    }
  | {
      /**
       * An index into the map's `claims`, counting from 0.
       */
      claim: number
      [k: string]: unknown
    }
  | {
      /**
       * Always `true`.
       */
      subject: true
      [k: string]: unknown
    }
/**
 * How evidence was obtained.
 */
export type Trust = 'executed' | 'derived' | 'illustrative' | 'reported'
/**
 * Whether a snippet's data may leave this machine inside a shared map.
 */
export type Visibility = 'shareable' | 'private'
/**
 * What to review, before RW has looked anything up.
 */
export type SubjectSpec =
  | {
      kind: 'worktree'
    }
  | {
      kind: 'branch'
      /**
       * The branch name or revision.
       */
      name: string
    }
  | {
      /**
       * The revision the range starts from.
       */
      base: string
      /**
       * The revision the range ends at.
       */
      head: string
      kind: 'range'
    }
  | {
      kind: 'pr'
      /**
       * The pull request number.
       */
      number: number
    }
  | {
      kind: 'snapshot'
      /**
       * The snapshot's number, as `rw snapshot` printed it.
       */
      number: number
    }
/**
 * What a revision's ID names.
 */
export type RevisionKind = 'commit' | 'tree'
/**
 * Which form of subject this is.
 */
export type SubjectKind = 'worktree' | 'branch' | 'range' | 'pr' | 'snapshot'
/**
 * The result of one test run.
 */
export type Outcome = 'pass' | 'fail' | 'error' | 'skipped'
/**
 * Whether a test belongs to the project or was written by RW.
 */
export type TestAuthor = 'project' | 'rw'
/**
 * Where a claim was taken from.
 */
export type ClaimSource = 'pr' | 'issue' | 'map' | 'goals' | 'plugin'
/**
 * Whether the evidence bears a claim out. Only RW's claims check sets this.
 */
export type ClaimStatus = 'supported' | 'contradicted' | 'untested'
/**
 * What a comment is about.
 */
export type CommentAnchor =
  | Anchor
  | {
      /**
       * The map revision it was written against, so that the comment
       * keeps the text it was about when the chapter is reworded.
       */
      map?: MapRevision | null
      /**
       * The node's `id`.
       */
      node: string
      [k: string]: unknown
    }
  | {
      snippet: string
      [k: string]: unknown
    }
/**
 * Names one revision of a map: `m1_` followed by 32 lowercase hex digits, taken from a hash of the map's canonical JSON. An edited map never keeps its ID, and a reformatted one never loses it.
 */
export type MapRevision = string
export type ForgeKind = 'github' | 'gitlab'
/**
 * Where a comment is in its life.
 */
export type CommentState = 'draft' | 'pending' | 'posted' | 'resolved' | 'orphaned'
/**
 * Whether a line is unchanged, removed or added.
 */
export type LineKind = 'context' | 'removed' | 'added'
/**
 * What changed.
 */
export type EventName = 'map.updated' | 'brain.updated' | 'comments.updated'
/**
 * How a file changed between base and head.
 */
export type FileStatus = ('added' | 'deleted') | 'modified' | 'renamed' | 'copied'
/**
 * How serious a tool says its finding is.
 */
export type FindingSeverity = 'note' | 'warning' | 'error'
/**
 * The version of the rule that turns a hunk into an ID. Every map records it.
 */
export type HunkFormat = 'h1'
/**
 * One author of a map: a person, a coding agent, or RW itself (D-35).
 *
 * The format and the checks are the same whoever wrote a map. Only RW names
 * itself as an author.
 */
export type MapAuthor =
  | {
      kind: 'person'
      name: string
      [k: string]: unknown
    }
  | {
      kind: 'agent'
      /**
       * The model the agent says it ran on.
       */
      model: string
      /**
       * The agent itself, such as `claude-code`.
       */
      name?: string | null
      [k: string]: unknown
    }
  | {
      kind: 'rw'
      model?: string | null
      /**
       * The hash of the prompt a model was given (D-30).
       */
      promptHash?: string | null
      [k: string]: unknown
    }
/**
 * The map format version.
 */
export type MapFormat = 'rw-map/0'
/**
 * What a map node is.
 */
export type NodeKind = 'summary' | 'chapter' | 'pattern' | 'snippet'
/**
 * How much care a chapter calls for.
 */
export type Risk = 'low' | 'medium' | 'high'
/**
 * Where the map RW shows for a subject came from.
 */
export type MapSource = 'written' | 'starting' | 'none'
/**
 * A request ID, echoed in the response.
 */
export type RpcId = number | string | null

export interface RwProtocolSchema {
  [k: string]: unknown
}
/**
 * An accepted hunk that has no lines: a binary file swapped, a submodule
 * moved, a pure rename or copy, a mode change, a file too large to diff.
 */
export interface AcceptedHunk {
  acceptedAt: string
  base: string
  head: string
  /**
   * True for the hunk that is the file's change of mode, which a file with
   * edits has beside its other hunks.
   */
  modeChange?: boolean
  newBlob: string
  /**
   * The path at head.
   */
  newFile: string
  newFileHash?: string | null
  newMode: string
  /**
   * The blob at base, or for a submodule the commit it points at.
   */
  oldBlob: string
  /**
   * The path at base. Empty for a side the change does not have.
   */
  oldFile: string
  oldFileHash?: string | null
  /**
   * The mode at base, in octal. Empty for a side the change does not have.
   */
  oldMode: string
  scrutiny: number
  [k: string]: unknown
}
/**
 * One added or removed line a reviewer has read at source level.
 */
export interface AcceptedLine {
  acceptedAt: string
  /**
   * The base revision it was read against.
   */
  base: string
  context: LineContext
  /**
   * The exemplar, when it was accepted through a pattern chapter.
   */
  coveredBy?: string | null
  /**
   * The file's path on the line's own side: at head for an added line, at
   * base for a removed one.
   */
  file: string
  /**
   * SHA-256 of the path's bytes, in hex, when the path is not valid UTF-8.
   * Where it is present, matching compares it and not `file`.
   */
  fileHash?: string | null
  /**
   * The head revision it was read against.
   */
  head: string
  /**
   * The hunk it was accepted in. This is no part of what the line is: a
   * line is matched by its content. It only settles which of several
   * identical lines, with identical lines around them, an acceptance
   * belongs to, for as long as that hunk exists.
   */
  hunk?: HunkId | null
  kind: AcceptedKind
  /**
   * How closely it was read: 1 skim, 2 read, 3 careful.
   */
  scrutiny: number
  /**
   * The enclosing function or class, once RW parses code (M2).
   */
  symbol?: string | null
  /**
   * The line, without its line ending.
   */
  text: string
  /**
   * SHA-256 of the line's bytes, in hex, when the line is not valid UTF-8.
   */
  textHash?: string | null
  [k: string]: unknown
}
/**
 * The lines around an accepted line, on its own side of the change: up to
 * three before and three after, each without its line ending.
 */
export interface LineContext {
  after: string[]
  before: string[]
}
/**
 * A link to lines of code. It resolves when `file` is a path in its side's
 * tree, the blob at that path is `blobSha`, the range lies inside the file,
 * and the quote equals those lines.
 */
export interface Anchor {
  /**
   * The ID of the blob at that path.
   */
  blobSha: string
  /**
   * The file's path in its side's tree, with `/` separators.
   */
  file: string
  /**
   * The text of those lines as the file has them, each with its line
   * ending. The last line's ending may be left off, and `rw map cite`
   * leaves it off.
   */
  quote: string
  /**
   * The first and last line, 1-based and inclusive.
   *
   * @minItems 2
   * @maxItems 2
   */
  range: [number, number]
  side: Side
  [k: string]: unknown
}
/**
 * A diagram, as source text in a named language. Until RW draws diagrams it
 * shows the source.
 */
export interface Diagram {
  /**
   * The diagram language, such as `mermaid`.
   */
  format: string
  source: string
  [k: string]: unknown
}
/**
 * One piece of evidence or context in a map, in an open envelope (D-32).
 *
 * Built-in kinds are `rw/diff`, `rw/context`, `rw/test`, `rw/example` and
 * `rw/finding`; plugins add their own, such as `linear/issue`.
 */
export interface Snippet {
  anchors: SnippetAnchor[]
  /**
   * Matches the kind's published schema. Absent when the snippet is private and the map is shared.
   */
  data?: {
    [k: string]: unknown
  }
  fallback: Fallback
  id: string
  /**
   * `namespace/name`, such as `rw/diff`.
   */
  kind: string
  kindVersion: number
  /**
   * `rw`, or the name of the plugin that supplied the snippet.
   */
  provider: string
  source?: SnippetSource | null
  trust: Trust
  /**
   * A standard view, or `app` for an MCP Apps view.
   */
  view?: string | null
  visibility: Visibility
  [k: string]: unknown
}
/**
 * The plain-text version every snippet carries.
 */
export interface Fallback {
  text: string
  url?: string | null
  [k: string]: unknown
}
/**
 * Where a snippet's data came from.
 */
export interface SnippetSource {
  fetchedAt?: string | null
  /**
   * The outside system's own reference, such as `LIN-123`.
   */
  ref?: string | null
  url?: string | null
  [k: string]: unknown
}
/**
 * Params of `brain.accept` and `brain.forget`.
 */
export interface BrainParams {
  base?: string | null
  /**
   * The hunks to accept or forget, by ID.
   */
  hunks: HunkId[]
  /**
   * For `brain.accept`: 1 skim, 2 read, 3 careful. Read when left out.
   */
  scrutiny?: number | null
  /**
   * The subject. When absent, the subject `rw serve` was started with.
   */
  spec?: SubjectSpec | null
}
/**
 * How much of a subject one reviewer has accepted: what `rw brain status
 * --json` prints, and `brain.status`, `brain.accept` and `brain.forget` return.
 *
 * Progress counts only source: each changed line is one, and each hunk with
 * no lines is one (D-20).
 */
export interface BrainStatus {
  /**
   * How many lines and line-less hunks are accepted.
   */
  accepted: number
  /**
   * Every hunk of the subject, in the diff's order.
   */
  hunks: HunkProgress[]
  reviewer: string
  subject: Subject
  /**
   * How many there are.
   */
  total: number
  /**
   * Accepted lines and hunks in the brain that match nothing in this
   * revision: they were edited or taken back since.
   */
  unmatched: number
}
/**
 * How much of one hunk is accepted.
 */
export interface HunkProgress {
  accepted: number
  id: HunkId
  /**
   * The least scrutiny among what is accepted: 1 skim, 2 read, 3 careful.
   */
  scrutiny?: number | null
  /**
   * Its changed lines, or 1 for a hunk with no lines.
   */
  total: number
}
/**
 * A subject resolved to the two revisions it compares.
 */
export interface Subject {
  base: Revision
  head: Revision
  kind: SubjectKind
  /**
   * Anything a reviewer should know about how RW arrived at this subject,
   * in words: something it had to leave out, such as a directory in the
   * working tree that git cannot record, or a setting it ignored. Every
   * surface shows these, so nothing happens silently.
   */
  notes?: string[]
  /**
   * The pull request number, when the subject is one.
   */
  pr?: number | null
  /**
   * The snapshot's number, when the subject is one.
   */
  snapshot?: number | null
}
/**
 * One side of a subject.
 */
export interface Revision {
  /**
   * The revision's ID: a commit ID, or a tree ID when `kind` is `tree`.
   */
  id: string
  kind: RevisionKind
  /**
   * The name this revision was resolved from, such as a branch, when it has one.
   */
  name?: string | null
  /**
   * The ID of the tree this revision compares. Equal to `id` when `kind` is `tree`.
   */
  tree: string
}
/**
 * The subject a brain belongs to. It names the line of work, not one
 * revision of it, so that the brain carries across pushes.
 */
export interface BrainSubject {
  /**
   * The branch under review, or the revision it was named by when that is
   * not a branch. A snapshot belongs to the branch it was taken on.
   */
  branch?: string | null
  /**
   * The pull request, when the subject is one.
   */
  pr?: number | null
  /**
   * The repository, by the name of its directory.
   */
  repo: string
}
/**
 * A statement about behavior that RW tries to support with evidence.
 */
export interface Claim {
  evidence: Evidence[]
  source: ClaimSource
  status: ClaimStatus
  text: string
  [k: string]: unknown
}
/**
 * A test result tied to a claim, recorded on both base and head.
 */
export interface Evidence {
  base: Outcome
  covers: HunkId[]
  /**
   * The hash of the recipe the test ran in.
   */
  env: string
  head: Outcome
  test: string
  written: TestAuthor
  [k: string]: unknown
}
/**
 * One comment.
 */
export interface Comment {
  /**
   * What it is about. The first is the primary anchor. A reply has none
   * of its own: it is about what the comment it answers is about.
   */
  anchors: CommentAnchor[]
  /**
   * Who wrote it: the reviewer's name.
   */
  author: string
  /**
   * The comment itself, as text. It is shown as text, never as HTML.
   */
  body: string
  createdAt: string
  /**
   * Where it is on a forge, once it has been posted to one.
   */
  forge?: ForgeComment | null
  id: string
  /**
   * The comment this one answers.
   */
  replyTo?: string | null
  /**
   * The map revision that answered it, when one did (D-36).
   */
  resolvedBy?: MapRevision | null
  state: CommentState
  [k: string]: unknown
}
/**
 * A comment's place on a forge.
 */
export interface ForgeComment {
  id: string
  kind: ForgeKind
  url: string
}
/**
 * Params of `comments.create`.
 */
export interface CommentCreateParams {
  anchor: CommentAnchor
  base?: string | null
  body: string
  spec?: SubjectSpec | null
}
/**
 * Params of `comments.resolve`.
 */
export interface CommentResolveParams {
  base?: string | null
  id: string
  /**
   * False opens the comment again. Left out, it resolves it.
   */
  resolved?: boolean | null
  spec?: SubjectSpec | null
}
/**
 * Params of `comments.update` and `comments.reply`: a comment, and text.
 * For an update the text replaces the comment's body; for a reply it is the
 * body of a new comment that answers it.
 */
export interface CommentTextParams {
  base?: string | null
  body: string
  id: string
  spec?: SubjectSpec | null
}
/**
 * The comments on a subject: what `rw comments list --json` prints and
 * `comments.list` returns.
 */
export interface Comments {
  /**
   * Oldest first. A reply comes after the comment it answers.
   */
  comments: PlacedComment[]
  subject: Subject
}
/**
 * A comment, and whether what it is about is still there.
 */
export interface PlacedComment {
  comment: Comment
  /**
   * Whether its anchor resolves in the revision at hand: the lines are
   * still that file's lines, or the chapter is still in the map. A comment
   * that is not placed was written about an earlier revision. For a
   * reply, this is whether the comment it answers is placed.
   */
  placed: boolean
}
/**
 * `rw/context`, version 1: code worth seeing beside the change, which the
 * change may not touch. The code is the snippet's own anchors: each names
 * lines of a file and quotes them, and RW checks the quote as it checks a
 * citation.
 */
export interface ContextData {
  /**
   * Why this code is worth seeing, in a sentence.
   */
  note?: string | null
}
/**
 * `rw/diff`, version 1: one hunk of the change, shown in place. The lines
 * are RW's own, taken from the hunk; the snippet only says which hunk.
 */
export interface DiffData {
  hunk: HunkId
}
/**
 * One line of a hunk.
 */
export interface DiffLine {
  kind: LineKind
  /**
   * True when the line is not valid UTF-8 and `text` has replacement characters.
   */
  lossy?: boolean
  /**
   * The 1-based line number at head. Absent for a removed line.
   */
  newLine?: number | null
  /**
   * The 1-based line number at base. Absent for an added line.
   */
  oldLine?: number | null
  /**
   * The line, including its terminator. A file's last line has none when the
   * file does not end in a newline.
   */
  text: string
}
/**
 * One event, as it is sent: `{"jsonrpc":"2.0","method":"map.updated"}`.
 *
 * It has no params yet. A later version may add some, so a reader ignores
 * members it does not know.
 */
export interface Event {
  /**
   * Always `2.0`.
   */
  jsonrpc: string
  method: EventName
}
/**
 * `rw/example`, version 1: an example of use or behaviour, written by the
 * map's author and not run.
 */
export interface ExampleData {
  /**
   * The language of `text`, such as `rust` or `text`.
   */
  language?: string | null
  /**
   * The example itself, as text.
   */
  text: string
  /**
   * What it shows, in a few words.
   */
  title?: string | null
}
/**
 * One changed file and its hunks.
 */
export interface FileDiff {
  /**
   * Whether either side is binary. A binary file has one hunk with no lines.
   */
  binary: boolean
  /**
   * The file's hunks, in order. Never empty: a change with no changed lines,
   * such as a pure rename, has one hunk with no lines. A change of mode is
   * a hunk of its own, with no lines, after the others.
   */
  hunks: Hunk[]
  /**
   * The blob ID at head.
   */
  newBlob?: string | null
  /**
   * The git file mode at head, in octal.
   */
  newMode?: string | null
  /**
   * The path at head. Absent for a deleted file.
   */
  newPath?: string | null
  /**
   * The blob ID at base. For a submodule this is the commit it points at.
   */
  oldBlob?: string | null
  /**
   * The git file mode at base, in octal, such as `100644`.
   */
  oldMode?: string | null
  /**
   * The path at base. Absent for an added file. A path that is not valid
   * UTF-8 has its invalid bytes replaced.
   */
  oldPath?: string | null
  /**
   * True when a path here is not valid UTF-8, so `oldPath` or `newPath` has
   * replacement characters and does not name the file exactly. Two such
   * files can show the same path; their hunk IDs still differ.
   */
  pathLossy?: boolean
  /**
   * For a rename or copy, how alike the two files are, as a percentage from 50 to 100.
   */
  similarity?: number | null
  status: FileStatus
  /**
   * True when either side is too large to diff line by line: over 50 MiB,
   * or text of more than 500,000 lines. Such a file has one hunk with no
   * lines, as a binary file does.
   */
  tooLarge?: boolean
}
/**
 * One block of changed lines in one file, with the context around it.
 */
export interface Hunk {
  /**
   * How many lines the hunk adds.
   */
  added: number
  id: HunkId
  /**
   * The hunk's lines in display order: context, removed and added.
   */
  lines: DiffLine[]
  /**
   * Present when this hunk is the file's change of mode. It then has no lines.
   */
  modeChange?: ModeChange | null
  /**
   * How many head lines the hunk spans, counting context.
   */
  newLines: number
  /**
   * The 1-based number of the hunk's first line at head, counting context.
   */
  newStart: number
  /**
   * How many base lines the hunk spans, counting context.
   */
  oldLines: number
  /**
   * The 1-based number of the hunk's first line at base, counting context.
   * When `oldLines` is 0 this is the line the hunk follows, as in a unified diff.
   */
  oldStart: number
  /**
   * How many lines the hunk removes.
   */
  removed: number
}
/**
 * A file's mode at base and at head, in octal, such as `100644` and `100755`.
 */
export interface ModeChange {
  new: string
  old: string
}
/**
 * `rw/finding`, version 1: something another tool said about the code, such
 * as a linter or an AI reviewer. RW reports it and does not vouch for it (D-01).
 */
export interface FindingData {
  /**
   * What it said.
   */
  message: string
  /**
   * The tool's own name for the rule, when it has one.
   */
  rule?: string | null
  severity?: FindingSeverity | null
  /**
   * The tool that said it.
   */
  tool: string
}
/**
 * A hunk without its lines.
 */
export interface HunkSummary {
  added: number
  binary: boolean
  id: HunkId
  /**
   * Present when this hunk is the file's change of mode.
   */
  modeChange?: ModeChange | null
  newLines: number
  newPath?: string | null
  newStart: number
  oldLines: number
  oldPath?: string | null
  oldStart: number
  /**
   * True when a path here is not valid UTF-8 and so is not exact.
   */
  pathLossy?: boolean
  removed: number
  status: FileStatus
  /**
   * True when the file is too large to diff line by line.
   */
  tooLarge?: boolean
}
/**
 * One snippet of a map with where it is: what `snippets.list` returns.
 */
export interface ListedSnippet {
  /**
   * Whether the kind is one RW knows. If not, it is shown as its fallback.
   */
  known: boolean
  /**
   * The `id` of the node whose body holds it.
   */
  node: string
  snippet: Snippet
}
/**
 * How a map accounts for a subject's hunks.
 */
export interface MapCoverage {
  /**
   * How many of them a chapter covers.
   */
  covered: number
  /**
   * How many hunks the subject has.
   */
  hunks: number
  /**
   * How many of them the map lists as unmapped.
   */
  unmapped: number
}
/**
 * One node of a map.
 */
export interface MapNode {
  body: BodyItem[]
  children: MapNode[]
  /**
   * What the prose cites. Prose refers to these as `[[c1]]`, `[[c2]]`, and so on.
   */
  cites: Anchor[]
  /**
   * The hunks this node accounts for. Leaves only: a node with children covers nothing itself.
   */
  covers: HunkId[]
  /**
   * Stable across revisions and refreshes where possible.
   */
  id: string
  kind: NodeKind
  /**
   * How deep the node is: 0 for the root, which is the overview, and one
   * more than its parent's for every chapter below it, 8 at most (D-19).
   * The source is below every node and is never authored.
   */
  level: number
  risk?: Risk | null
  /**
   * Cross-references. These do not count as coverage.
   */
  seeAlso?: HunkId[] | null
  title: string
  [k: string]: unknown
}
/**
 * Params of `map.validate` and `map.putDraft`: a subject, and a map to hold
 * against it.
 */
export interface MapParams {
  /**
   * A branch or revision to compare against instead of the default branch.
   */
  base?: string | null
  /**
   * The map, as the JSON document it was written as. It is checked as a
   * file would be, so anything may be sent here.
   */
  map: {
    [k: string]: unknown
  }
  /**
   * The subject to look up. When absent, the subject `rw serve` was started with.
   */
  spec?: SubjectSpec | null
}
/**
 * One reason a map is not valid.
 */
export interface MapProblem {
  /**
   * Where in the map, as a JSON Pointer (RFC 6901) such as
   * `/root/children/1/cites/0/quote`. Empty for the map as a whole.
   */
  at: string
  /**
   * RW's short name for this kind of problem, such as `hunk-not-covered`.
   */
  code: string
  /**
   * What to do about it, when RW can tell.
   */
  fix?: string | null
  /**
   * What is wrong, in words.
   */
  message: string
  /**
   * The rule this breaks: its number, 1 to 8, in the Bible's list of what
   * makes a map valid. Rules 1 to 7 need only the map and the repository.
   * Rule 8, that a revision names the one it replaces, depends on the
   * maps RW holds.
   */
  rule: number
}
/**
 * The result of checking one map against one subject.
 */
export interface MapReport {
  /**
   * How the map accounts for the subject's hunks. Absent when the map
   * could not be read, or was written for another change.
   */
  coverage?: MapCoverage | null
  /**
   * Why the map is not valid. Empty when it is.
   */
  problems: MapProblem[]
  /**
   * The map's revision ID. Absent when the file could not be read as JSON.
   */
  revision?: MapRevision | null
  /**
   * True when `rw map draft` kept the map as a revision, which makes it
   * the canonical map of the change. Checking alone never stores.
   */
  stored?: boolean
  subject: Subject
  /**
   * Whether the map is a valid map of the subject: no problems.
   */
  valid: boolean
  /**
   * Things worth a look that do not make the map invalid.
   */
  warnings: MapWarning[]
}
/**
 * Something worth a look that does not make a map invalid.
 */
export interface MapWarning {
  /**
   * Where in the map, as a JSON Pointer.
   */
  at: string
  /**
   * RW's short name for this kind of warning, such as `title-long`.
   */
  code: string
  message: string
}
/**
 * One revision of a map, without its content.
 */
export interface MapRevisionSummary {
  authors: MapAuthor[]
  /**
   * Whether this is the map RW shows for the change.
   */
  canonical: boolean
  /**
   * How many chapters it has, at levels 1 and 2 together.
   */
  chapters: number
  /**
   * When its author says it was written.
   */
  createdAt: string
  /**
   * The revision it was made from, when it names one.
   */
  replaces?: MapRevision | null
  revision: MapRevision
  /**
   * How many hunks it leaves unmapped.
   */
  unmapped: number
}
/**
 * The revisions of one change's map that RW holds: what `rw map log --json`
 * prints and `map.revisions` returns.
 */
export interface MapRevisions {
  /**
   * The canonical map's history first, newest to oldest, then any other
   * revision RW holds for the change, such as its starting map.
   */
  revisions: MapRevisionSummary[]
  subject: Subject
}
/**
 * The change a map describes.
 *
 * A map belongs to a pair of trees (D-18): hunk IDs depend on nothing else, so
 * RW checks a map against the two trees and files it under them. The
 * revisions are kept for the record.
 */
export interface MapSubject {
  /**
   * The base revision its author wrote the map against.
   */
  base: string
  /**
   * The ID of the base tree.
   */
  baseTree: string
  forge?: string | null
  /**
   * The head revision its author wrote the map against.
   */
  head: string
  /**
   * The ID of the head tree.
   */
  headTree: string
  pr?: number | null
  [k: string]: unknown
}
/**
 * The map RW shows for a subject: what `map.get` returns.
 */
export interface MapView {
  /**
   * The map. Absent when `source` is `none`.
   */
  map?: RwMap | null
  /**
   * Why the subject has no map, in words, when `source` is `none`.
   */
  reason?: string | null
  /**
   * What checking a written map against the subject found. A map RW
   * stored was valid then; this says whether it still is.
   */
  report?: MapReport | null
  /**
   * The map's revision ID. Absent when `source` is `none`.
   */
  revision?: MapRevision | null
  source: MapSource
  subject: Subject
}
/**
 * RW's reviewable explanation of a subject: a tree of chapters at several
 * levels of detail, with citations and a coverage ledger.
 */
export interface RwMap {
  claims: Claim[]
  format: MapFormat
  hunkFormat: HunkFormat
  provenance: Provenance
  root: MapNode
  subject: MapSubject
  /**
   * Hunks no chapter covers. Together with every leaf's `covers`, this is the coverage ledger.
   */
  unmapped: HunkId[]
  [k: string]: unknown
}
/**
 * Who wrote a map, and when (D-35).
 */
export interface Provenance {
  /**
   * Everyone who wrote part of the map, oldest first. Never empty. In a
   * draft this is the author's own statement, as untrusted as the rest.
   *
   * @minItems 1
   */
  authors: [MapAuthor, ...MapAuthor[]]
  /**
   * When the map was written, as an RFC 3339 timestamp.
   */
  createdAt: string
  /**
   * The revision this map was made from (D-18): an earlier revision for the
   * same change, or the map of an earlier head. Absent for a first map.
   */
  replaces?: MapRevision | null
  rwVersion: string
  [k: string]: unknown
}
/**
 * What one reviewer has accepted on one subject. It stays on this machine
 * unless the reviewer exports it (D-21).
 */
export interface ReviewerBrain {
  /**
   * What was read, as content: one entry for each accepted line.
   */
  accepted: AcceptedLine[]
  /**
   * Accepted hunks that have no lines.
   */
  acceptedHunks: AcceptedHunk[]
  /**
   * The map the reviewer last had open.
   */
  map?: SeenMap | null
  reviewer: string
  subject: BrainSubject
  [k: string]: unknown
}
/**
 * The map revision a reviewer last had open, and when.
 */
export interface SeenMap {
  revision: MapRevision
  seenAt: string
}
/**
 * Why a request failed.
 */
export interface RpcError {
  code: number
  data?: unknown
  message: string
}
/**
 * A JSON-RPC request.
 */
export interface RpcRequest {
  id: RpcId
  /**
   * Always `2.0`.
   */
  jsonrpc: string
  method: string
  params?: unknown
}
/**
 * A JSON-RPC response: exactly one of `result` and `error` is present.
 */
export interface RpcResponse {
  error?: RpcError | null
  id: RpcId
  /**
   * Always `2.0`.
   */
  jsonrpc: string
  result?: unknown
}
/**
 * The snippets of the map RW shows for a subject, in map order.
 */
export interface Snippets {
  snippets: ListedSnippet[]
  subject: Subject
}
/**
 * Params of `snippets.list`: a subject, and perhaps one node of its map.
 */
export interface SnippetsParams {
  /**
   * As in [`SubjectParams`].
   */
  base?: string | null
  /**
   * The `id` of a node. Only its snippets and those of the nodes under it
   * are listed. When absent, the whole map's.
   */
  node?: string | null
  /**
   * As in [`SubjectParams`].
   */
  spec?: SubjectSpec | null
}
/**
 * A subject with its full diff: what `rw diff --json` prints and `subject.hunks` returns.
 */
export interface SubjectDiff {
  /**
   * The changed files, ordered by path.
   */
  files: FileDiff[]
  hunkFormat: HunkFormat
  subject: Subject
}
/**
 * A subject with its hunks listed without their lines: what `rw hunks --json` prints.
 */
export interface SubjectHunks {
  hunkFormat: HunkFormat
  /**
   * Every hunk of the subject, ordered by file path and then by position.
   */
  hunks: HunkSummary[]
  subject: Subject
}
/**
 * Params of `subject.resolve` and `subject.hunks`.
 *
 * A key this does not name is an error. Ignoring one would turn a misspelt
 * `spec` into a request for the subject `rw serve` was started with, and the
 * caller would be shown the wrong diff without knowing.
 */
export interface SubjectParams {
  /**
   * A branch or revision to compare against instead of the default branch.
   * The base is the merge base with it.
   */
  base?: string | null
  /**
   * The subject to look up. When absent, the subject `rw serve` was started with.
   */
  spec?: SubjectSpec | null
}
/**
 * `rw/test`, version 1: a test that bears on the chapter. Its source is the
 * snippet's anchors. Until RW runs tests (M5) it says only that the test
 * exists, never that it passes.
 */
export interface TestData {
  /**
   * The command that runs it, as text. RW does not run it.
   */
  command?: string | null
  /**
   * The test's name, as its runner knows it.
   */
  name: string
}
