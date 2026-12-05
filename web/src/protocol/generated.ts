// Generated from crates/rw-protocol by `mise run gen`. Do not edit.
// The Rust types are the source of truth (D-08); change them and regenerate.

/**
 * Which revision of a subject.
 */
export type Side = 'base' | 'head'
/**
 * One item in a node's body: an object with exactly one of these keys.
 *
 * Draft: the Bible names `Prose` and `Diagram` without defining them, so these
 * shapes are placeholders for M1 to settle.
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
    }
  | {
      /**
       * An index into the map's `claims`.
       */
      claim: number
    }
  | {
      /**
       * Always `true`.
       */
      subject: true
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
 * The result of one test run.
 */
export type Outcome = 'pass' | 'fail' | 'error' | 'skipped'
/**
 * A content hash that names a hunk: `h1_` followed by 32 lowercase hex digits. The same change gives the same ID on any machine.
 */
export type HunkId = string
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
 * Whether a line is unchanged, removed or added.
 */
export type LineKind = 'context' | 'removed' | 'added'
/**
 * How a file changed between base and head.
 */
export type FileStatus = ('added' | 'deleted') | 'modified' | 'renamed' | 'copied'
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
 * What a revision's ID names.
 */
export type RevisionKind = 'commit' | 'tree'
/**
 * A request ID, echoed in the response.
 */
export type RpcId = number | string | null
/**
 * Which form of subject this is.
 */
export type SubjectKind = 'worktree' | 'branch' | 'range' | 'pr'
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

export interface RwProtocolSchema {
  [k: string]: unknown
}
/**
 * A link to lines of code. It resolves when the blob exists on its side, the
 * range lies inside the file, and the quote equals those lines.
 */
export interface Anchor {
  blobSha: string
  file: string
  quote: string
  /**
   * The first and last line, 1-based and inclusive.
   *
   * @minItems 2
   * @maxItems 2
   */
  range: [number, number]
  side: Side
}
/**
 * A diagram, as source text in a named format.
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
   * The hunks this node accounts for. Leaves only.
   */
  covers: HunkId[]
  /**
   * Stable across revisions and refreshes where possible.
   */
  id: string
  kind: NodeKind
  /**
   * The level of detail: 0 overview, 1 chapters, 2 sketches. Level 3 is the
   * source itself and is never authored.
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
   * same head, or the map of an earlier head. Absent for a first map.
   *
   * Draft: a revision's ID is a hash of the map's canonical JSON (RFC 8785),
   * and M1 pins its exact encoding.
   */
  replaces?: string | null
  rwVersion: string
  [k: string]: unknown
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
