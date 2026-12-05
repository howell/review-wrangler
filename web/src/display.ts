// How the page shows characters it must not draw as themselves.
//
// A browser draws a carriage return as a line break, drops a NUL, and obeys a
// right-to-left override, so a line holding one would not read as its bytes
// do. RW's promise is that the page shows the change, so each such character
// is replaced by a visible form (Specifications → Showing unusual characters).
// The CLI shows the same characters the same way (crates/rw-cli/src/render.rs).

/** A line as the page draws it, and how many of its characters were replaced. */
export interface Shown {
  text: string
  hidden: number
}

/** The visible form of a character, or undefined for one drawn as it is. */
function visibleForm(code: number): string | undefined {
  if (code === 0x09) return undefined
  // Control pictures: U+2400 is the picture of U+0000, and so on.
  if (code <= 0x1f) return String.fromCodePoint(0x2400 + code)
  if (code === 0x7f) return '␡'
  const named = `<U+${code.toString(16).toUpperCase().padStart(4, '0')}>`
  // The second set of control characters.
  if (code >= 0x80 && code <= 0x9f) return named
  // Characters that reorder the text around them.
  if (code === 0x061c || code === 0x200e || code === 0x200f) return named
  if ((code >= 0x202a && code <= 0x202e) || (code >= 0x2066 && code <= 0x2069)) return named
  // Characters with no width, and separators a browser breaks a line at.
  if (code === 0x200b || code === 0x2060 || code === 0xfeff || code === 0x2028 || code === 0x2029) return named
  return undefined
}

/** Replaces each character the page must not draw as itself with its visible form. */
export function showHidden(text: string): Shown {
  let out = ''
  let hidden = 0
  for (const character of text) {
    const visible = visibleForm(character.codePointAt(0) ?? 0)
    if (visible === undefined) {
      out += character
    } else {
      out += visible
      hidden += 1
    }
  }
  return { text: out, hidden }
}

/** A line's text without its terminator, and the terminator: "\n", "\r\n" or none. */
export function splitTerminator(text: string): { body: string; terminator: '' | '\n' | '\r\n' } {
  if (text.endsWith('\r\n')) return { body: text.slice(0, -2), terminator: '\r\n' }
  if (text.endsWith('\n')) return { body: text.slice(0, -1), terminator: '\n' }
  return { body: text, terminator: '' }
}
