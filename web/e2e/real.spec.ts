// Real pull requests, drawn: the page must show exactly the hunks RW computed
// for pull requests pinned from other projects (fixtures/real/; Testing RW
// itself → Harnesses → "Real pull requests").
//
// These run over the quick subset, the cases marked "smoke". The corpus is
// downloaded by `mise run corpus:fetch`; without it these tests are skipped,
// unless RW_CORPUS_REQUIRED is set, as it is in CI.
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { REPO, drawnFilesWhenComplete, expectedRows, rwDiffJson, serve, shownOnPage, watch } from './harness.ts'

interface RealCase {
  project: string
  pr: number
  base: string
  head: string
  tier: string
}

const manifest = JSON.parse(readFileSync(join(REPO, 'fixtures/real/manifest.json'), 'utf8')) as { cases: RealCase[] }
const mirror = process.env.RW_CORPUS_DIR ?? join(REPO, 'target/corpus/mirror.git')
// A bare repository has its HEAD at the top. A directory without one is not
// the corpus, and `rw` pointed at it would use the repository around it.
const present = existsSync(join(mirror, 'HEAD'))

test('the corpus of real pull requests is here when it is required', () => {
  test.skip(!process.env.RW_CORPUS_REQUIRED, 'only required in CI')
  expect(present, `no corpus at ${mirror}; run \`mise run corpus:fetch\``).toBe(true)
})

for (const real of manifest.cases.filter((entry) => entry.tier === 'smoke')) {
  test(`the page draws RW's hunks: ${real.project} #${real.pr}`, async ({ page }) => {
    test.skip(!present, 'the corpus is not downloaded; run `mise run corpus:fetch`')
    const subject = [`${real.base}..${real.head}`]
    const expected = await rwDiffJson(mirror, subject)
    const serving = await serve(mirror, subject)
    const log = watch(page)
    try {
      await page.goto(serving.link)
      await expect(page.getByRole('heading', { name: 'Review Wrangler' })).toBeVisible()
      const drawn = await drawnFilesWhenComplete(page, expected)

      expect(drawn.length, 'one section per file').toBe(expected.files.length)
      for (const [index, file] of expected.files.entries()) {
        const section = drawn[index]!
        const name = shownOnPage(file.newPath ?? file.oldPath ?? '')
        expect(section.path, `file ${index} is ${name}`).toContain(name)
        const rows = expectedRows(file)
        if (rows.length > 0) expect(section.rows, `rows of ${name}`).toEqual(rows)
        else expect(section.rows, `${name} has no lines, so no rows`).toBeNull()
        for (const hunk of file.hunks) {
          expect(section.text, `${name} shows hunk ${hunk.id}`).toContain(hunk.id)
        }
      }
      expect(log.problems, 'no errors on the console').toEqual([])
    } finally {
      serving.stop()
    }
  })
}
