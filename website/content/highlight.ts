// Code colours from @tanstack/highlight: a token class per span, `h-keyword` and so on; the colours are in styles.css.
// The languages are chosen by the caller, so that the browser only gets the two its demos show.
import { createHighlighter, defineLanguage, type LanguageDefinition } from '@tanstack/highlight/core'
import { lua } from '@tanstack/highlight/languages/lua'

export const escapeHtml = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')

/** Luau for our purposes: Lua, which already knows backtick strings, and `continue`. */
export const luau = defineLanguage({
  name: 'luau',
  tokenize: (code, context) => [...lua.tokenize(code, context), ...[...code.matchAll(/^\s*(continue)\b/gm)].map((m) => ({ start: m.index + m[0].length - 8, end: m.index + m[0].length, className: 'keyword' as const }))],
})

export function highlighter(languages: LanguageDefinition[]) {
  const tokens = createHighlighter({ languages })
  return (code: string, lang: string) => tokens.tokenize(code, { lang }).tokens.map((t) => (t.className ? `<span class="h-${t.className}">${escapeHtml(t.value)}</span>` : escapeHtml(t.value))).join('')
}
