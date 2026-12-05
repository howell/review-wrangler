// A second implementation of RW's hunk-ID encoding, written from
// docs/bible.md (Specifications → Hunk identity → Encoding) and sharing no
// code with RW. The tests hand it every hunk RW computes and compare IDs
// (Testing RW itself → Harnesses → "Second opinions").
//
// Reads JSON on standard input: a list of file changes, each
//   { oldPath, newPath, oldBlob, newBlob, hunks: [{ removed: [...], added: [...] }] }
// where paths and lines are hex-encoded bytes and blob IDs are plain text.
// The hunk that records a change of file mode is { oldMode, newMode }, each
// six octal digits, and has no lines.
// Prints a list with, for each file change, the list of its hunks' IDs.
//
// The occurrence index is worked out here too: the number of earlier hunks in
// the same file change that remove and add exactly the same lines. The hunk
// for a change of mode is not one of them.
import { createHash } from 'node:crypto'

/** An unsigned 64-bit big-endian integer. */
function u64(value) {
  const bytes = Buffer.alloc(8)
  bytes.writeBigUInt64BE(BigInt(value))
  return bytes
}

/** str(b) = u64(length of b in bytes) b */
function str(bytes) {
  return Buffer.concat([u64(bytes.length), bytes])
}

/** list(xs) = u64(number of items) str(x) for each x */
function list(items) {
  return Buffer.concat([u64(items.length), ...items.map(str)])
}

function digestToId(preimage) {
  const digest = createHash('sha256').update(preimage).digest()
  return `h1_${digest.subarray(0, 16).toString('hex')}`
}

/** What every preimage starts with: the format, the two paths, the two blob IDs. */
function fileFields(file) {
  return [
    str(Buffer.from('h1', 'ascii')),
    str(Buffer.from(file.oldPath, 'hex')),
    str(Buffer.from(file.newPath, 'hex')),
    str(Buffer.from(file.oldBlob, 'ascii')),
    str(Buffer.from(file.newBlob, 'ascii')),
  ]
}

function hunkId(file, hunk, occurrence) {
  return digestToId(
    Buffer.concat([
      ...fileFields(file),
      list(hunk.removed.map((line) => Buffer.from(line, 'hex'))),
      list(hunk.added.map((line) => Buffer.from(line, 'hex'))),
      u64(occurrence),
    ]),
  )
}

/**
 * A change of mode: the preimage of a hunk with no lines and occurrence 0,
 * followed by str(old_mode) str(new_mode).
 */
function modeHunkId(file, hunk) {
  return digestToId(
    Buffer.concat([
      ...fileFields(file),
      list([]),
      list([]),
      u64(0),
      str(Buffer.from(hunk.oldMode, 'ascii')),
      str(Buffer.from(hunk.newMode, 'ascii')),
    ]),
  )
}

let input = ''
process.stdin.setEncoding('utf8')
for await (const chunk of process.stdin) input += chunk

const answer = JSON.parse(input).map((file) => {
  const seen = new Map()
  return file.hunks.map((hunk) => {
    if (hunk.oldMode !== undefined) return modeHunkId(file, hunk)
    // Lines are hex, so this key cannot confuse two different hunks.
    const key = `${hunk.removed.join(',')}|${hunk.added.join(',')}`
    const occurrence = seen.get(key) ?? 0
    seen.set(key, occurrence + 1)
    return hunkId(file, hunk, occurrence)
  })
})
process.stdout.write(JSON.stringify(answer))
