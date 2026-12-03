// Generates src/protocol/generated.ts from the JSON Schema that crates/rw-protocol exports (D-08).
// Run through `mise run gen`, which first rewrites the schema from the Rust types.
import { readFile, writeFile } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import { compile } from 'json-schema-to-typescript'

const schemaPath = fileURLToPath(
  new URL('../../crates/rw-protocol/schema/rw-protocol.schema.json', import.meta.url),
)
const outPath = fileURLToPath(new URL('../src/protocol/generated.ts', import.meta.url))

// The generator targets JSON Schema draft-07, and the schema is draft 2020-12.
// Two differences matter here, and both are bridged before generating:
//  - tuples are `prefixItems` in 2020-12 and an `items` array in draft-07;
//  - a `$ref` with a sibling `description` is legal in 2020-12, but the
//    generator reads it as a new type and emits duplicates such as `Fallback1`.
function toDraft07(node) {
  if (Array.isArray(node)) return node.map(toDraft07)
  if (node === null || typeof node !== 'object') return node
  if (typeof node.$ref === 'string') return { $ref: node.$ref }
  const out = {}
  for (const [key, value] of Object.entries(node)) {
    out[key === 'prefixItems' ? 'items' : key] = toDraft07(value)
  }
  return out
}

const schema = toDraft07(JSON.parse(await readFile(schemaPath, 'utf8')))
// Only the definitions matter; without a title the root type is an empty interface.
delete schema.title
delete schema.description

const banner = `// Generated from crates/rw-protocol by \`mise run gen\`. Do not edit.
// The Rust types are the source of truth (D-08); change them and regenerate.`

let output = await compile(schema, 'RwProtocolSchema', {
  bannerComment: banner,
  additionalProperties: false,
  unreachableDefinitions: true,
  style: { semi: false, singleQuote: true, printWidth: 100 },
})

// Drop the generator's note about where each definition was referenced from.
output = output.replace(
  /^ \*\s*\n \* This interface was referenced by `RwProtocolSchema`'s JSON-Schema\n \* via the `definition` "[^"]+"\.\n/gm,
  '',
)
output = output.replace(
  /^\/\*\*\n \* This interface was referenced by `RwProtocolSchema`'s JSON-Schema\n \* via the `definition` "[^"]+"\.\n \*\/\n/gm,
  '',
)

await writeFile(outPath, output)
console.log(`wrote ${outPath}`)
