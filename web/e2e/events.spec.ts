// Server events in a real browser, from the real `rw`: the open page follows
// what is done elsewhere, such as by an agent or a person in a terminal
// (Specifications → Local protocol).
//
// Nothing here reloads the page. Each change is made with the `rw` command,
// in another process, and the page must come to show it on its own.
import { join } from 'node:path'
import { type Page, expect, test } from '@playwright/test'
import { REPO, buildConformance, review, rw, watch } from './harness.ts'

const SUBJECT = 'spec-base..spec-head'
const FULL = join(REPO, 'spec/conformance/maps/full.json')
const pageHeading = (page: Page) => page.locator('#map-page-heading')

/** What the server has said on the page's socket, oldest first. */
function eventsHeard(page: Page): { frames: string[]; sockets: string[] } {
  const heard = { frames: [] as string[], sockets: [] as string[] }
  page.on('websocket', (socket) => {
    heard.sockets.push(socket.url())
    socket.on('framereceived', (frame) => heard.frames.push(String(frame.payload)))
  })
  return heard
}

const event = (method: string) => JSON.stringify({ jsonrpc: '2.0', method })

test('the open page follows what rw does in a terminal', async ({ page }) => {
  const built = await buildConformance()
  const serving = await review(built.directory, [SUBJECT])
  const log = watch(page)
  const heard = eventsHeard(page)
  try {
    await page.goto(serving.link)
    // Nobody has mapped the change, so it opens as files.
    const note = page.getByRole('note')
    await expect(note).toContainText('Nobody has written a map of this change yet')
    // The page opened its socket to the server it came from, and the browser let it.
    await expect.poll(() => heard.sockets).toEqual([`${serving.origin.replace(/^http/, 'ws')}/events`])
    // Once the page has asked again after the socket opened, the server is listening for changes.
    await expect.poll(() => log.requests.filter((url) => url.endsWith('/rpc')).length).toBeGreaterThanOrEqual(4)
    expect(heard.frames).toEqual([])

    // An agent stores a map. The reader is left where they are, and offered it.
    await rw(built.directory, ['map', 'draft', SUBJECT, '--from', FULL])
    await expect.poll(() => heard.frames).toEqual([event('map.updated')])
    await expect(note).toContainText('A map of this change has been written since this page opened.')
    await expect(note).not.toContainText('Nobody has written a map')
    await page.getByRole('button', { name: 'Show the map' }).click()
    await expect(pageHeading(page)).toHaveText('Retry failed fetches')
    const progress = page.getByText(/^Accepted at source:/)
    await expect(progress).toContainText('Accepted at source: 0 of ')

    // Lines are accepted in a terminal.
    const status = JSON.parse(
      await rw(built.directory, ['brain', 'accept', SUBJECT, '--chapter', 'retry', '--json']),
    ) as { accepted: number; total: number }
    expect(status.accepted).toBeGreaterThan(0)
    await expect(progress).toHaveText(`Accepted at source: ${status.accepted} of ${status.total}`)
    expect(heard.frames).toEqual([event('map.updated'), event('brain.updated')])

    // A comment is written in a terminal, about the chapter the page is showing.
    await page.getByRole('navigation', { name: 'Map outline' }).getByRole('button', { name: /^1 / }).click()
    await expect(pageHeading(page)).toContainText('1 ')
    await rw(built.directory, ['comments', 'add', SUBJECT, '--chapter', 'retry', '--body', 'Why three tries?'])
    await expect(page.getByText('Why three tries?')).toBeVisible()
    expect(heard.frames).toEqual([event('map.updated'), event('brain.updated'), event('comments.updated')])

    // And taken back in a terminal.
    await rw(built.directory, ['brain', 'forget', SUBJECT, '--all'])
    await expect(progress).toHaveText(`Accepted at source: 0 of ${status.total}`)

    // The browser's own policy let all of this through, with nothing on the console.
    expect(log.problems, 'no errors on the console').toEqual([])

    // The server goes away. The page says it no longer follows, and keeps what it had.
    serving.stop()
    await expect(page.getByText(/^Not connected to rw\./)).toBeVisible()
    await expect(page.getByText('Why three tries?')).toBeVisible()
  } finally {
    serving.stop()
    await built.remove()
  }
})

test('two pages follow each other', async ({ page, context }) => {
  const built = await buildConformance()
  await rw(built.directory, ['map', 'draft', SUBJECT, '--from', FULL])
  const serving = await review(built.directory, [SUBJECT])
  try {
    await page.goto(serving.link)
    // A second tab of the same browser has the same session.
    const other = await context.newPage()
    await other.goto(`${serving.origin}/#/node/retry-call/source`)
    await expect(pageHeading(other)).toHaveText('Source of 1.1 The call site')
    const progress = (of: Page) => of.getByText(/^Accepted at source:/)
    await expect(progress(page)).toContainText('Accepted at source: 0 of ')

    // What is accepted in one shows in the other. The key does nothing until
    // the page knows what is accepted, so wait for it to say.
    const hunks = other.getByRole('list', { name: 'Accept hunks of src/fetch.txt' })
    await expect(hunks.getByRole('listitem')).toContainText('not accepted')
    await other.keyboard.press('a')
    await expect(progress(other)).not.toContainText('Accepted at source: 0 of ')
    const shown = await progress(other).textContent()
    await expect(progress(page)).toHaveText(shown!)
  } finally {
    serving.stop()
    await built.remove()
  }
})
