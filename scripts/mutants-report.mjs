// Prints the mutation report as markdown, from what cargo-mutants left in
// mutants.out/ (docs/bible.md, "Testing RW itself" → Mutation testing).
//
// Usage: node scripts/mutants-report.mjs <mutants.out> [--no-rust] [--stopped]
//
// --no-rust: the change touched no Rust code, and nothing was run.
// --stopped: the run was stopped at its time limit.
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

const [out, ...flags] = process.argv.slice(2)
if (!out) {
  console.error('usage: node scripts/mutants-report.mjs <mutants.out> [--no-rust] [--stopped]')
  process.exit(1)
}

const say = (lines) => console.log(lines.join('\n'))
const closing = [
  'This report is not a check, and never blocks a merge. An alteration that no test noticed marks a place where a bug of that shape would get through. Either add the case that notices it, or decide that it does not matter.',
]

if (flags.includes('--no-rust')) {
  say(['## Mutation report', '', 'This change touches no Rust code, so there was nothing to alter.'])
  process.exit(0)
}

/** The lines of one of cargo-mutants' lists, or none when it wrote no such file. */
const list = (name) => {
  const path = join(out, name)
  if (!existsSync(path)) return []
  return readFileSync(path, 'utf8')
    .split('\n')
    .filter((line) => line.trim() !== '')
}
const caught = list('caught.txt')
const missed = list('missed.txt')
const timedOut = list('timeout.txt')
const unviable = list('unviable.txt')
const planned = existsSync(join(out, 'mutants.json'))
  ? JSON.parse(readFileSync(join(out, 'mutants.json'), 'utf8')).length
  : 0
const reached = caught.length + missed.length + timedOut.length + unviable.length
const notReached = Math.max(0, planned - reached)

if (planned === 0) {
  say(['## Mutation report', '', 'cargo-mutants found nothing to alter in the Rust code this change touches.'])
  process.exit(0)
}
// A later cargo-mutants may name its lists otherwise. Saying "none missed"
// because the list was not found would be the worst thing this could say.
if (!existsSync(join(out, 'missed.txt')) || !existsSync(join(out, 'caught.txt'))) {
  console.error(`cargo-mutants left no caught.txt or missed.txt in ${out}, so there is nothing to report from.`)
  process.exit(1)
}

const code = (line) => `- \`${line.replaceAll('`', "'")}\``
const stopped = notReached > 0 || flags.includes('--stopped')
const lines = [
  '## Mutation report',
  '',
  `cargo-mutants found ${planned} ${planned === 1 ? 'way' : 'ways'} to alter the Rust code this change touches, and ran the tests against ${stopped ? 'as many as its time allowed' : 'each in turn'}.`,
  '',
  '| What happened | Alterations |',
  '| --- | ---: |',
  `| A test failed, so the alteration was noticed | ${caught.length} |`,
  `| **Every test passed, so nothing noticed it** | **${missed.length}** |`,
  `| The tests ran out of time | ${timedOut.length} |`,
  `| The altered code did not build | ${unviable.length} |`,
]
if (stopped) {
  lines.push(`| Not reached before the time limit | ${notReached} |`)
}
if (missed.length > 0) {
  lines.push('', '### No test noticed', '', ...missed.map(code))
}
if (timedOut.length > 0) {
  lines.push('', '### The tests ran out of time', '', ...timedOut.map(code))
}
lines.push('', ...closing)
say(lines)
