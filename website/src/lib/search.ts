import type { Fn } from '../../content/split.ts'

export type Section = { path: string; page: string; group: number; id: string; heading: string; above: string; text: string }
export type Hit = { key: string; path: string; id: string; title: string; before: string; match: string; after: string }

/** Everything that holds every word of the query: the functions first, then the pages group by group, from the surface down. */
export function search(sections: Section[], functions: Fn[], query: string) {
  const words = query.toLowerCase().split(/\s+/)
  const has = (text: string) => words.every((w) => text.toLowerCase().includes(w))
  const calls: Hit[] = functions.filter((f) => has(`${f.signatures.join(' ')} ${f.does}`)).slice(0, 6)
    .map((f) => ({ key: f.key, path: f.path, id: f.id, title: f.signatures.join(', '), before: f.does, match: '', after: '' }))
  const found = sections
    .filter((s) => has(`${s.heading} ${s.text}`))
    .sort((a, b) => Number(b.heading.toLowerCase().includes(words[0]!)) - Number(a.heading.toLowerCase().includes(words[0]!)))
    .slice(0, 30)
  const groups = [...new Set(found.map((s) => s.group))].sort((a, b) => a - b).map((group) => ({
    group,
    hits: found.filter((s) => s.group === group).map((s): Hit => ({
      key: `${s.path}#${s.id}`, path: s.path, id: s.id, title: [s.page, s.above, s.heading].filter(Boolean).join(' › '), ...snippet(s.text, words[0]!),
    })),
  }))
  return { calls, groups }
}

function snippet(text: string, word: string) {
  const at = text.toLowerCase().indexOf(word)
  if (at < 0) return { before: text.slice(0, 90), match: '', after: '' }
  const from = Math.max(0, at - 30)
  return { before: (from ? '…' : '') + text.slice(from, at), match: text.slice(at, at + word.length), after: text.slice(at + word.length, at + 90) }
}
