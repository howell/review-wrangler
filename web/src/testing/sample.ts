// A small change and a map of it, for tests: two chapters, the first holding
// two chapters of its own, and one hunk that no chapter covers. Then the same
// change mapped a level deeper, and as the overview alone (D-19).
import type { FileDiff, Hunk, MapNode, MapView, RwMap, SubjectDiff } from '../protocol/generated.ts'

const id = (n: number) => `h1_${n.toString(16).padStart(32, '0')}`

function hunk(n: number, text: string): Hunk {
  return {
    id: id(n),
    oldStart: n * 10,
    oldLines: 1,
    newStart: n * 10,
    newLines: 2,
    removed: 1,
    added: 2,
    lines: [
      { kind: 'removed', oldLine: n * 10, text: `old ${text}\n` },
      { kind: 'added', newLine: n * 10, text: `new ${text}\n` },
      { kind: 'added', newLine: n * 10 + 1, text: `newer ${text}\n` },
    ],
  }
}

function file(path: string, hunks: Hunk[]): FileDiff {
  return {
    status: 'modified',
    oldPath: path,
    newPath: path,
    oldMode: '100644',
    newMode: '100644',
    oldBlob: `old blob of ${path}`,
    newBlob: `new blob of ${path}`,
    binary: false,
    hunks,
  }
}

export const HUNKS = { fetchCall: id(1), fetchLimit: id(2), retry: id(3), notes: id(4), stray: id(5) }

export const diff: SubjectDiff = {
  hunkFormat: 'h1',
  subject: {
    kind: 'branch',
    base: { id: '3bea1cb0000', kind: 'commit', tree: 'base-tree' },
    head: { id: '7e0a93f0000', kind: 'commit', tree: 'head-tree', name: 'feature' },
  },
  files: [
    file('docs/notes.md', [hunk(4, 'notes')]),
    file('src/fetch.rs', [hunk(1, 'call'), hunk(2, 'limit')]),
    file('src/retry.rs', [hunk(3, 'retry')]),
    file('stray.txt', [hunk(5, 'stray')]),
  ],
}

function node(overrides: Partial<MapNode> & Pick<MapNode, 'id' | 'level' | 'title'>): MapNode {
  return { kind: 'chapter', body: [], cites: [], covers: [], children: [], ...overrides }
}

const cite = (path: string, line: number, quote: string) => ({
  file: path,
  side: 'head' as const,
  blobSha: 'blob',
  range: [line, line] as [number, number],
  quote,
})

export const map: RwMap = {
  format: 'rw-map/0',
  hunkFormat: 'h1',
  subject: { baseTree: 'base-tree', headTree: 'head-tree', base: '3bea1cb0000', head: '7e0a93f0000' },
  provenance: {
    authors: [
      { kind: 'agent', model: 'example-model', name: 'example-agent' },
      { kind: 'person', name: 'Ada' },
    ],
    rwVersion: '0.1.0',
    createdAt: '2026-12-05T00:00:00Z',
  },
  root: node({
    id: 'root',
    level: 0,
    kind: 'summary',
    title: 'Retry failed fetches',
    body: [{ prose: 'A fetch is tried three times [[c1]].\n\nThe rest is `housekeeping`.' }],
    cites: [cite('src/fetch.rs', 10, 'new call')],
    children: [
      node({
        id: 'retry',
        level: 1,
        title: 'Retry logic',
        risk: 'high',
        body: [{ prose: 'Fetching goes through `retry` [[c1]].' }],
        cites: [cite('src/retry.rs', 30, 'new retry')],
        children: [
          node({
            id: 'retry-call',
            level: 2,
            title: 'The call site',
            body: [
              { prose: 'The request is wrapped [[c1]].' },
              {
                snippet: {
                  id: 'example',
                  kind: 'rw/example',
                  kindVersion: 1,
                  provider: 'rw',
                  anchors: [{ node: 'retry-call' }],
                  fallback: { text: 'fetch(url) now asks up to three times.' },
                  trust: 'illustrative',
                  visibility: 'shareable',
                },
              },
            ],
            cites: [cite('src/fetch.rs', 10, 'new call')],
            covers: [HUNKS.fetchCall, HUNKS.retry],
          }),
          node({
            id: 'retry-limit',
            level: 2,
            title: 'The limit',
            body: [{ prose: 'One becomes three [[c1]].' }],
            cites: [cite('src/fetch.rs', 20, 'new limit')],
            covers: [HUNKS.fetchLimit],
          }),
        ],
      }),
      node({
        id: 'docs',
        level: 1,
        kind: 'pattern',
        title: 'Notes',
        risk: 'low',
        body: [{ prose: 'The notes say so [[c1]].' }, { diagram: { format: 'mermaid', source: 'flowchart LR\n  a --> b' } }],
        cites: [cite('docs/notes.md', 40, 'new notes')],
        covers: [HUNKS.notes],
      }),
    ],
  }),
  unmapped: [HUNKS.stray],
  claims: [{ text: 'A fetch is tried three times', source: 'map', evidence: [], status: 'untested' }],
}

/**
 * The same change mapped a level deeper: "The call site" is divided into two
 * chapters at level 3, one for each of its hunks.
 */
export const deepMap: RwMap = (() => {
  const deep = structuredClone(map)
  const call = deep.root.children[0]!.children[0]!
  call.covers = []
  call.children = [
    node({
      id: 'call-request',
      level: 3,
      title: 'The request',
      body: [{ prose: 'It is made through `retry` [[c1]].' }],
      cites: [cite('src/fetch.rs', 10, 'new call')],
      covers: [HUNKS.fetchCall],
    }),
    node({
      id: 'call-helper',
      level: 3,
      title: 'The helper',
      body: [{ prose: '`retry` is new [[c1]].' }],
      cites: [cite('src/retry.rs', 30, 'new retry')],
      covers: [HUNKS.retry],
    }),
  ]
  return deep
})()

/** The same change as the overview alone: the root covers every hunk but the stray one, and holds no chapter. */
export const aloneMap: RwMap = {
  ...map,
  root: { ...map.root, children: [], covers: [HUNKS.notes, HUNKS.fetchCall, HUNKS.fetchLimit, HUNKS.retry] },
}

/** What `map.get` answers for a map somebody wrote. */
export const written: MapView = {
  subject: diff.subject,
  source: 'written',
  map,
  revision: 'm1_000102030405060708090a0b0c0d0e0f',
  report: { valid: true, subject: diff.subject, problems: [], warnings: [] },
}
