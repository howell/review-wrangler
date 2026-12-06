// A second implementation of RW's map revision IDs, written from
// docs/bible.md (Specifications → Map format v0 → Revision IDs) and sharing
// no code with RW. The tests hand it maps and other JSON values and compare
// what it computes (Testing RW itself → Harnesses → "Second opinions").
//
// Reads JSON on standard input: a list of JSON values.
// Prints a list with, for each value, { canonical, revision }: the value as
// canonical JSON (RFC 8785), and the ID it would have as a map.
import { createHash } from 'node:crypto'

/**
 * RFC 8785: members sorted by name as UTF-16 code units, no spacing, strings
 * and numbers as ECMAScript's JSON.stringify writes them. JavaScript compares
 * strings by UTF-16 code units, so the default sort is the one required.
 */
function canonical(value) {
  if (value === null || typeof value !== 'object') return JSON.stringify(value)
  if (Array.isArray(value)) return `[${value.map(canonical).join(',')}]`
  const names = Object.keys(value).sort()
  return `{${names.map((name) => `${JSON.stringify(name)}:${canonical(value[name])}`).join(',')}}`
}

/** Removes `data` from every snippet marked private, in a node and below it. */
function withoutPrivateData(node) {
  if (node === null || typeof node !== 'object' || Array.isArray(node)) return node
  const copy = { ...node }
  if (Array.isArray(copy.body)) {
    copy.body = copy.body.map((item) => {
      const snippet = item?.snippet
      if (snippet === null || typeof snippet !== 'object' || Array.isArray(snippet)) return item
      if (snippet.visibility !== 'private') return item
      const { data: _, ...rest } = snippet
      return { ...item, snippet: rest }
    })
  }
  if (Array.isArray(copy.children)) copy.children = copy.children.map(withoutPrivateData)
  return copy
}

function revision(document) {
  const shared =
    document !== null && typeof document === 'object' && !Array.isArray(document) && 'root' in document
      ? { ...document, root: withoutPrivateData(document.root) }
      : document
  const digest = createHash('sha256').update(canonical(shared), 'utf8').digest()
  return `m1_${digest.subarray(0, 16).toString('hex')}`
}

let input = ''
process.stdin.setEncoding('utf8')
for await (const chunk of process.stdin) input += chunk

const answer = JSON.parse(input).map((value) => ({ canonical: canonical(value), revision: revision(value) }))
process.stdout.write(JSON.stringify(answer))
