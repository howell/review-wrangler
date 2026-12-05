import { expect, test } from 'vitest'
import { showHidden, splitTerminator } from './display.ts'

test('ordinary text is drawn as it is', () => {
  for (const text of ['let x = 1;', '\tindented', 'héllo 😀', 'zero-width joiner in 👨‍👩‍👧', '']) {
    expect(showHidden(text)).toEqual({ text, hidden: 0 })
  }
})

test('control characters are drawn as their pictures', () => {
  expect(showHidden('a\rb')).toEqual({ text: 'a␍b', hidden: 1 })
  expect(showHidden('nul\0 esc\x1b[2K bell\x07 del\x7f')).toEqual({ text: 'nul␀ esc␛[2K bell␇ del␡', hidden: 4 })
  expect(showHidden('csi\u009b31m')).toEqual({ text: 'csi<U+009B>31m', hidden: 1 })
})

test('characters that reorder or hide text are named', () => {
  expect(showHidden('user‮ ⁦// admin⁩')).toEqual({
    text: 'user<U+202E> <U+2066>// admin<U+2069>',
    hidden: 3,
  })
  expect(showHidden('zero​width, word⁠joiner, bom﻿, sep ')).toEqual({
    text: 'zero<U+200B>width, word<U+2060>joiner, bom<U+FEFF>, sep<U+2028>',
    hidden: 4,
  })
})

test('a line is split from its terminator', () => {
  expect(splitTerminator('unix\n')).toEqual({ body: 'unix', terminator: '\n' })
  expect(splitTerminator('windows\r\n')).toEqual({ body: 'windows', terminator: '\r\n' })
  expect(splitTerminator('last line')).toEqual({ body: 'last line', terminator: '' })
  // A carriage return that is not part of the terminator stays in the line.
  expect(splitTerminator('a\rb\n')).toEqual({ body: 'a\rb', terminator: '\n' })
  expect(splitTerminator('old mac\r')).toEqual({ body: 'old mac\r', terminator: '' })
})
