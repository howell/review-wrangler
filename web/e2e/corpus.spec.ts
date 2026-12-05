// One corpus, every surface: the page must draw exactly the hunks RW computed.
//
// For each case in fixtures/corpus.json this builds the scenario repository,
// asks `rw diff --json` for the subject's hunks, opens the page `rw serve`
// serves, and compares the two row by row.
import { expect, test } from '@playwright/test'
import {
  build,
  corpus,
  drawnFilesWhenComplete,
  expectedRows,
  rwDiffJson,
  serve,
  shownOnPage,
  watch,
} from './harness.ts'

for (const testCase of await corpus()) {
  test(`the page draws RW's hunks: ${testCase.name}`, async ({ page }) => {
    const built = await build(testCase)
    const expected = await rwDiffJson(built.directory, testCase.subject)
    const serving = await serve(built.directory, testCase.subject)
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
        if (file.status === 'renamed' || file.status === 'copied') {
          expect(section.path, `${name} names where it came from`).toContain(shownOnPage(file.oldPath ?? ''))
        }

        const rows = expectedRows(file)
        if (rows.length === 0) {
          expect(section.rows, `${name} has no lines, so no rows`).toBeNull()
          expect(section.noLines, `${name} says why it has no lines`).not.toBeNull()
        } else {
          expect(section.rows, `rows of ${name}`).toEqual(rows)
        }

        // Whatever the JSON states about the file, the page states too.
        for (const hunk of file.hunks) {
          expect(section.text, `${name} shows hunk ${hunk.id}`).toContain(hunk.id)
          if (hunk.modeChange) {
            const { old, new: now } = hunk.modeChange
            expect(section.text, `${name} says its mode changed`).toContain(`Mode changed from ${old} to ${now}`)
          }
        }
        const { oldMode, newMode } = file
        if (oldMode && newMode && oldMode !== newMode) {
          expect(section.text, `${name} shows its old mode`).toContain(oldMode)
          expect(section.text, `${name} shows its new mode`).toContain(newMode)
        }
        for (const mode of [oldMode, newMode]) {
          if (mode === '100755') expect(section.text, `${name} is marked executable`).toContain('executable')
          if (mode === '120000') expect(section.text, `${name} is marked as a link`).toContain('symbolic link')
          if (mode === '160000') expect(section.text.toLowerCase(), `${name} is marked as a submodule`).toContain('submodule')
        }
        if (oldMode === '160000' || newMode === '160000') {
          for (const commit of [oldMode === '160000' ? file.oldBlob : undefined, newMode === '160000' ? file.newBlob : undefined]) {
            if (commit) expect(section.text, `${name} shows the submodule's commit`).toContain(commit.slice(0, 7))
          }
        }
        if (file.tooLarge) {
          expect(section.text, `${name} says it is too large to diff`).toContain('Too large to diff line by line')
        }
        if (file.pathLossy) {
          expect(section.text, `${name} says its name is not exact`).toContain('not valid UTF-8')
        }
        if (file.hunks.some((hunk) => hunk.lines.some((line) => line.lossy))) {
          expect(section.text, `${name} says some lines are not exact`).toContain('not valid UTF-8')
        }
      }

      expect(log.problems, 'no errors on the console').toEqual([])
      const elsewhere = log.requests.filter((url) => !url.startsWith(serving.origin))
      expect(elsewhere, 'no request leaves the local server').toEqual([])
    } finally {
      serving.stop()
      await built.remove()
    }
  })
}
