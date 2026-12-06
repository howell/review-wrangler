// Counts dogfood gate D1 from RW's local log (docs/bible.md: M1 exit, and
// Dogfooding → Measuring it).
//
//   node scripts/gate-d1.mjs [log file]
//
// Without an argument it reads .git/rw/log.jsonl of the repository it is run
// in. It prints one line for each change that had a draft map handed to
// `rw map draft`, oldest first, and then the two counts the gate asks for:
//
//   - how many of the last ten changes were reviewed in RW, and
//   - for how many of them the draft passed after no more than two retries,
//     with no hand edits.
//
// A change is one pair of base and head trees. "Reviewed in RW" means that
// `rw review` was opened on it and every changed line was accepted. The log
// is opt-in: nothing is counted that was done while it was off.
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

/** The gate's numbers, from the Bible. They are starting values. */
const CHANGES = 10
const MUST_PASS = 8
const RETRIES_ALLOWED = 2

function logPath() {
  if (process.argv[2]) return process.argv[2]
  const common = execFileSync('git', ['rev-parse', '--path-format=absolute', '--git-common-dir'], { encoding: 'utf8' }).trim()
  return join(common, 'rw', 'log.jsonl')
}

const path = logPath()
if (!existsSync(path)) {
  console.error(`No log at ${path}. RW keeps one only when it is turned on: set \`log = true\` in your own config file, or RW_LOG=1.`)
  process.exit(1)
}

const entries = readFileSync(path, 'utf8')
  .split('\n')
  .filter((line) => line.trim() !== '')
  .map((line) => JSON.parse(line))

/** A change, by its two trees. */
const key = (subject) => `${subject.base.tree}-${subject.head.tree}`

/** Each change that had a draft, in the order of its first draft. */
const changes = new Map()
for (const entry of entries) {
  if (!entry.subject?.base || !entry.subject?.head) continue
  const id = key(entry.subject)
  if (entry.event === 'map.draft' && !changes.has(id)) {
    changes.set(id, {
      name: entry.subject.head.name ?? entry.subject.head.id.slice(0, 7),
      head: entry.subject.head.id.slice(0, 7),
      firstDraft: entry.at,
      triesBeforeStored: 0,
      stored: false,
      handEdited: false,
      opened: false,
      accepted: 0,
      total: undefined,
    })
  }
  const change = changes.get(id)
  if (!change) continue
  if (entry.event === 'map.draft') {
    // A draft a person had a hand in is a hand edit, whether or not it passed.
    if ((entry.authors ?? []).some((author) => author?.kind === 'person')) change.handEdited = true
    if (entry.stored && !entry.alreadyHeld) change.stored = true
    else if (!change.stored && !entry.stored) change.triesBeforeStored += 1
  } else if (entry.event === 'review.opened') {
    change.opened = true
  } else if (entry.event === 'brain.accept' || entry.event === 'brain.forget') {
    change.accepted = entry.accepted
    change.total = entry.total
  }
}

const reviewed = (change) => change.opened && change.total !== undefined && change.accepted === change.total
const passed = (change) => change.stored && change.triesBeforeStored <= RETRIES_ALLOWED && !change.handEdited

const all = [...changes.values()]
if (all.length === 0) {
  console.log('No draft has been handed to `rw map draft` while the log was on.')
  process.exit(0)
}
for (const change of all) {
  const draft = !change.stored
    ? `no draft stored after ${change.triesBeforeStored} tries`
    : change.triesBeforeStored === 0
      ? 'draft passed first time'
      : `draft passed after ${change.triesBeforeStored} ${change.triesBeforeStored === 1 ? 'retry' : 'retries'}`
  const review = !change.opened
    ? 'not opened in rw review'
    : change.total === undefined
      ? 'opened, nothing accepted'
      : `accepted ${change.accepted} of ${change.total}`
  console.log(
    `${change.firstDraft}  ${change.name} (${change.head})  ${draft}${change.handEdited ? ', edited by hand' : ''}  ${review}`,
  )
}

const last = all.slice(-CHANGES)
console.log('')
console.log(`Of the last ${last.length} ${last.length === 1 ? 'change' : 'changes'} with a draft map:`)
console.log(`  reviewed in RW, every line accepted: ${last.filter(reviewed).length}`)
console.log(`  draft passed within ${RETRIES_ALLOWED} retries, no hand edits: ${last.filter(passed).length}`)
const met = last.length >= CHANGES && last.every(reviewed) && last.filter(passed).length >= MUST_PASS
console.log(
  met
    ? `Gate D1 is met: ${CHANGES} changes in a row reviewed in RW, and at least ${MUST_PASS} drafts passed.`
    : `Gate D1 asks for ${CHANGES} changes in a row reviewed in RW, with at least ${MUST_PASS} drafts passing. It is not met yet.`,
)
