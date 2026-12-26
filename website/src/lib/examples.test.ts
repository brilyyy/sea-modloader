import assert from 'node:assert/strict'
import { test } from 'node:test'
import { places } from './examples.ts'
const code = 'ctx.on("match_info", function(m)\n  if m.home == 101 then ctx.rewrite("a", b) end\nend) -- m.home_kit'
test('whole words only', () => assert.deepEqual(places(code, 'm.home').map(([a, b]) => code.slice(a, b)), ['m.home']))
test('a call by its name', () => assert.equal(places(code, 'ctx.rewrite(path, "x")').length, 1))
test('dull and missing names', () => { assert.equal(places(code, 'nil').length, 0); assert.equal(places(code, 'm.away').length, 0) })
