// Accessibility, checked by axe in a real browser (Testing RW itself → Layers:
// "Web UI"; D-28 asks for WCAG 2.2 AA).
//
// These walk through every kind of page the app draws. Each is scanned as it
// stands, in the light scheme and again in the dark one, and no scan may find
// a violation. axe reads the renderer's shadow roots too, so a drawn diff is
// held to the same rules as the page around it.
//
// What is left out is listed in LEFT_OUT, each with its reason, and nowhere else.
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { AxeBuilder } from '@axe-core/playwright'
import { type Page, expect, test } from '@playwright/test'
import { REPO, build, buildConformance, drawnFilesWhenComplete, overviewAlone, review, rw, rwDiffJson, serve } from './harness.ts'

const SUBJECT = 'spec-base..spec-head'
const FULL = join(REPO, 'spec/conformance/maps/full.json')
/** A map that holds each of RW's snippet kinds, one RW has no view for, a diagram and a claim. */
const SNIPPETS = join(REPO, 'spec/conformance/maps/snippets.json')
/** The same change mapped a level deeper: a chapter at level 2 holds two at level 3 (D-19). */
const DEEP = join(REPO, 'spec/conformance/maps/deep.json')

/** WCAG 2.2 at level AA is these sets of axe's rules together. */
const WCAG_22_AA = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa']

const pageHeading = (page: Page) => page.locator('#map-page-heading')

/**
 * What axe reports that these tests let pass: one rule on one kind of
 * element each, never a rule everywhere or an element for every rule.
 */
const LEFT_OUT: { rule: string; element: RegExp; why: string }[] = [
  {
    rule: 'scrollable-region-focusable',
    // The element that holds a diff's lines, inside the renderer's shadow root.
    element: /^section.* > diffs-container >> code\[data-code=""\]\S*$/,
    why:
      'A file with a line over 5,000 characters is not wrapped, and scrolls sideways inside the renderer, in an ' +
      'element RW cannot reach to give a tabindex: the renderer offers no option for it. axe asks for the ' +
      'tabindex because Safari needs one. Firefox and Chrome put a scrolling region with nothing to focus inside ' +
      'it in the tab order themselves, and the arrow keys then scroll it. The fact line of such a file says to ' +
      'scroll right. Every other file wraps its long lines and has no such region.',
  },
]

/** Scans the page as it stands, in the light scheme and then the dark one. Adds what axe finds to `found`. */
async function scan(page: Page, name: string, found: string[]): Promise<void> {
  for (const scheme of ['light', 'dark'] as const) {
    // No motion, so that no colour is read halfway through a change of scheme.
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' })
    const results = await new AxeBuilder({ page }).withTags(WCAG_22_AA).analyze()
    for (const violation of results.violations) {
      // An element inside a shadow root is named by the way to it, through each root.
      const located = violation.nodes.map((node) => ({
        where: node.target.map((part) => (Array.isArray(part) ? part.join(' >> ') : part)).join(' '),
        summary: (node.failureSummary ?? violation.help).replace(/\s+/g, ' '),
      }))
      const counted = located.filter(
        (node) => !LEFT_OUT.some((left) => left.rule === violation.id && left.element.test(node.where)),
      )
      if (counted.length === 0) continue
      // One line for each rule broken, with the first elements that break it.
      const examples = counted.slice(0, 3).map((node) => `\n    ${node.where}: ${node.summary}`)
      found.push(`${name}, ${scheme}: ${violation.id}, ${counted.length} times.${examples.join('')}`)
    }
  }
}

/** The window a reviewer has, not the suite's tall one, so that what sticks and scrolls on the page does. */
const WINDOW = { width: 1400, height: 900 }

test('axe finds nothing wrong with a change nobody has mapped: its files, its starting map, a map arriving', async ({ page }) => {
  await page.setViewportSize(WINDOW)
  const built = await buildConformance()
  const diff = await rwDiffJson(built.directory, [SUBJECT])
  const serving = await review(built.directory, [SUBJECT])
  const found: string[] = []
  try {
    await page.goto(serving.link)
    await expect(page.getByRole('note')).toContainText('Nobody has written a map of this change yet')
    expect((await drawnFilesWhenComplete(page, diff)).length).toBe(diff.files.length)
    await scan(page, 'the files of a change with no map', found)

    await page.getByRole('button', { name: 'Map', exact: true }).click()
    await expect(page.locator('.map-byline')).toContainText('RW computed this one from the diff')
    await scan(page, 'the overview of the starting map', found)
    await page.keyboard.press('d')
    await expect(pageHeading(page)).toHaveText('Unmapped')
    await scan(page, 'Unmapped, in the starting map', found)

    // Back where the page opened. A map is stored meanwhile, and the page offers it.
    await page.goBack()
    await page.goBack()
    await expect(page.getByRole('note')).toContainText('Nobody has written a map of this change yet')
    await rw(built.directory, ['map', 'draft', SUBJECT, '--from', FULL])
    await expect(page.getByRole('note')).toContainText('A map of this change has been written since this page opened.')
    await scan(page, 'the files, with a map offered', found)

    expect(found, 'what axe found').toEqual([])
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('axe finds nothing wrong with a map at the overview, a chapter and a sketch, with every kind of snippet', async ({ page }) => {
  await page.setViewportSize(WINDOW)
  const built = await buildConformance()
  // A comment on a chapter, then a map that no longer has that chapter: the
  // overview lists the comment as written about an earlier revision.
  const first = JSON.parse(await rw(built.directory, ['map', 'draft', SUBJECT, '--from', FULL, '--json'])) as { revision: string }
  await rw(built.directory, ['comments', 'add', SUBJECT, '--chapter', 'housekeeping', '--body', 'Is this needed?'])
  const map = JSON.parse(await readFile(SNIPPETS, 'utf8'))
  map.provenance.replaces = first.revision
  map.root.children[2].id = 'tidying'
  const file = join(built.directory, '..', 'next.json')
  await writeFile(file, JSON.stringify(map))
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', file])
  const serving = await review(built.directory, [SUBJECT])
  const found: string[] = []
  try {
    await page.goto(serving.link)
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')
    await expect(page.getByRole('region', { name: 'Chapters' }).getByRole('listitem')).toHaveCount(4)
    await expect(page.getByRole('list', { name: 'Comments about an earlier revision' })).toContainText('Is this needed?')
    await scan(page, 'the overview', found)

    // A chapter with sketches: a citation open, and a comment being written.
    await page.keyboard.press('d')
    await expect(pageHeading(page)).toHaveText('1 Retry logic')
    await page.getByRole('button', { name: /^Citation 1:/ }).click()
    await expect(page.locator('.quote').first()).toBeVisible()
    const chapter = page.getByRole('region', { name: 'Comments on this chapter' })
    await chapter.getByRole('button', { name: 'Comment on this chapter' }).click()
    await chapter.getByRole('textbox').fill('Say what happens when every try fails.')
    await scan(page, 'a chapter, with a comment being written', found)

    // The comment saved, answered and resolved.
    await chapter.getByRole('button', { name: 'Save' }).click()
    await expect(chapter.locator('.comment-body').first()).toHaveText('Say what happens when every try fails.')
    await chapter.getByRole('button', { name: 'Reply' }).click()
    await chapter.getByRole('textbox', { name: 'Reply' }).fill('Nothing yet.')
    await chapter.getByRole('button', { name: 'Save' }).click()
    await expect(chapter.locator('.comment-reply')).toContainText('Nothing yet.')
    await chapter.getByRole('button', { name: 'Resolve' }).click()
    await expect(chapter.getByRole('button', { name: 'Reopen' })).toBeVisible()
    await scan(page, 'a chapter, with a thread that is resolved', found)

    // A sketch: its hunks listed, and rw/example, rw/diff and rw/context.
    await page.keyboard.press('d')
    await expect(pageHeading(page)).toHaveText('1.1 The call site')
    await expect(page.getByRole('complementary', { name: 'Snippet: rw/diff' }).locator('[data-line]').first()).toBeVisible()
    await scan(page, 'a sketch, with an example, a hunk and context', found)

    // rw/test and rw/finding.
    await page.keyboard.press('n')
    await expect(pageHeading(page)).toHaveText('1.2 The limit')
    await expect(page.getByRole('complementary', { name: 'Snippet: rw/finding' })).toBeVisible()
    await scan(page, 'a sketch, with a test and a finding', found)

    // A chapter with no sketches, and a snippet of a kind RW has no view for.
    await page.goto(`${serving.origin}/#/node/files`)
    await expect(page.getByRole('complementary', { name: 'Snippet: linear/issue' })).toBeVisible()
    await scan(page, 'a chapter with no sketches, and a snippet shown as text', found)

    // A diagram, shown as its source.
    await page.goto(`${serving.origin}/#/node/tidying`)
    await expect(pageHeading(page)).toHaveText('3 Housekeeping')
    await expect(page.locator('.diagram pre')).toBeVisible()
    await scan(page, 'a chapter with a diagram', found)

    await page.goto(`${serving.origin}/#/unmapped`)
    await expect(pageHeading(page)).toHaveText('Unmapped')
    await scan(page, 'Unmapped', found)

    expect(found, 'what axe found').toEqual([])
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('axe finds nothing wrong with a map three levels deep, or with one that is the overview alone', async ({ page }) => {
  await page.setViewportSize(WINDOW)
  const found: string[] = []

  const deep = await buildConformance()
  await rw(deep.directory, ['map', 'draft', SUBJECT, '--from', DEEP])
  const serving = await review(deep.directory, [SUBJECT])
  try {
    await page.goto(serving.link)
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')
    await expect(page.getByRole('navigation', { name: 'Zoom level' }).getByRole('button')).toHaveCount(5)
    await scan(page, 'the overview of a map three levels deep', found)
    // A chapter at level 2 that holds chapters, with a level this place has nothing at.
    await page.goto(`${serving.origin}/#/node/retry-call`)
    await expect(pageHeading(page)).toHaveText('1.1 The call site')
    await scan(page, 'a chapter at level 2 that holds chapters', found)
    await page.keyboard.press('d')
    await expect(pageHeading(page)).toHaveText('1.1.1 The request')
    await scan(page, 'a chapter at level 3', found)
    await page.goto(`${serving.origin}/#/node/retry-call/source`)
    await expect(pageHeading(page)).toHaveText('Source of 1.1 The call site')
    await expect(page.locator('section.file [data-line]').first()).toBeVisible()
    await scan(page, 'the source of a chapter that holds chapters', found)
  } finally {
    serving.stop()
    await deep.remove()
  }

  const alone = await buildConformance()
  await rw(alone.directory, ['map', 'draft', SUBJECT, '--from', await overviewAlone(alone.directory, SUBJECT)])
  const servingAlone = await review(alone.directory, [SUBJECT])
  try {
    await page.goto(servingAlone.link)
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')
    await expect(page.getByRole('list', { name: 'Hunks' }).getByRole('listitem')).toHaveCount(11)
    await scan(page, 'an overview that covers the hunks itself', found)
    await page.keyboard.press('s')
    await expect(pageHeading(page)).toHaveText('Source of Retry failed fetches')
    await expect(page.locator('section.file [data-line]').first()).toBeVisible()
    await scan(page, 'the source of an overview that covers the hunks itself', found)
  } finally {
    servingAlone.stop()
    await alone.remove()
  }

  expect(found, 'what axe found').toEqual([])
})

test('axe finds nothing wrong with source, accepting and comments, the files, and a lost connection', async ({ page }) => {
  await page.setViewportSize(WINDOW)
  const built = await buildConformance()
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', FULL])
  const diff = await rwDiffJson(built.directory, [SUBJECT])
  const serving = await review(built.directory, [SUBJECT])
  const found: string[] = []
  try {
    await page.goto(serving.link)
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')

    // The source of a sketch: one hunk accepted, a comment on its lines, and another being written.
    await page.goto(`${serving.origin}/#/node/retry-call/source`)
    await expect(pageHeading(page)).toHaveText('Source of 1.1 The call site')
    const fetch = page.getByRole('group', { name: /^Hunk of src\/fetch\.txt, / })
    await fetch.getByRole('button', { name: 'Accept' }).click()
    await expect(fetch).toContainText('accepted, read with care')
    await fetch.getByRole('button', { name: 'Comment' }).click()
    await fetch.getByRole('textbox', { name: 'Comment' }).fill('Why three?')
    await fetch.getByRole('button', { name: 'Save' }).click()
    await expect(page.getByRole('list', { name: 'Comments on src/fetch.txt' }).locator('.comment-body')).toHaveText('Why three?')
    await fetch.getByRole('button', { name: 'Comment' }).click()
    await expect(page.locator('section.file [data-line]').first()).toBeVisible()
    await scan(page, 'the source of a sketch, part accepted, with comments', found)

    // The source of a whole chapter: each sketch under its heading. One sketch
    // is accepted with a skim, which is less than its chapter calls for.
    await page.goto(`${serving.origin}/#/node/retry/source`)
    await expect(pageHeading(page)).toHaveText('Source of 1 Retry logic')
    await page.getByRole('region', { name: '1.2 The limit' }).getByRole('button', { name: 'Skim' }).click()
    await expect(page.getByRole('region', { name: '1.2 The limit' })).toContainText('this chapter calls for more')
    await scan(page, 'the source of a chapter, part skimmed', found)

    // Everything on the page accepted.
    await page.keyboard.press('a')
    await expect(page.getByRole('navigation', { name: 'Map outline' })).toContainText('9 of 9 accepted')
    await scan(page, 'the source of a chapter, all accepted', found)

    // The files in their own order, with one file's list of hunks open.
    await page.keyboard.press('f')
    expect((await drawnFilesWhenComplete(page, diff)).length).toBe(diff.files.length)
    await page.locator('section.file', { hasText: 'src/fetch.txt' }).locator('summary').click()
    await expect(page.locator('section.file', { hasText: 'src/fetch.txt' })).toContainText('in 1.1 The call site')
    await scan(page, 'the files of a mapped change', found)

    // The server goes away: the page says so, and keeps what it had.
    serving.stop()
    await expect(page.getByText(/^Not connected to rw\./)).toBeVisible()
    await scan(page, 'the files, not connected', found)

    expect(found, 'what axe found').toEqual([])
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('axe finds nothing wrong with files that need facts stated, no changes, and a browser that is not signed in', async ({ page }) => {
  await page.setViewportSize(WINDOW)
  const found: string[] = []
  const subject = ['fixture-base..fixture-head']

  // Files whose last line gains or loses its newline: the renderer says so on a removed and on an added line.
  const endings = await build({ fixture: 'crlf', repository: '' })
  const diffOfEndings = await rwDiffJson(endings.directory, subject)
  const servingEndings = await serve(endings.directory, subject)
  try {
    await page.goto(servingEndings.link)
    expect((await drawnFilesWhenComplete(page, diffOfEndings)).length).toBe(diffOfEndings.files.length)
    await expect(page.locator('section.file [data-no-newline]').first()).toBeVisible()
    await scan(page, 'the crlf fixture as files', found)
  } finally {
    servingEndings.stop()
    await endings.remove()
  }

  // The hostile fixture: names and lines with control characters, a long line, modes, links, code in several languages.
  const hostile = await build({ fixture: 'hostile', repository: '' })
  const diff = await rwDiffJson(hostile.directory, subject)
  const serving = await serve(hostile.directory, subject)
  try {
    await page.goto(serving.link)
    expect((await drawnFilesWhenComplete(page, diff)).length).toBe(diff.files.length)
    await scan(page, 'the hostile fixture as files', found)

    // The session is gone, as after the server was started again: the page says how to sign in.
    await page.context().clearCookies()
    await page.getByRole('button', { name: 'Reload' }).click()
    await expect(page.getByRole('alert')).toContainText('This browser is not signed in')
    await scan(page, 'not signed in', found)
  } finally {
    serving.stop()
    await hostile.remove()
  }

  const same = await buildConformance()
  const nothing = await serve(same.directory, ['spec-head..spec-head'])
  try {
    await page.goto(nothing.link)
    await expect(page.getByText('No changes.')).toBeVisible()
    await scan(page, 'a subject with no changes', found)
  } finally {
    nothing.stop()
    await same.remove()
  }

  expect(found, 'what axe found').toEqual([])
})
