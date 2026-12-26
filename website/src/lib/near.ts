import { pages } from './site'

/** Pages whose address shares the most words with the one asked for. */
export function near(path: string) {
  const words = path.toLowerCase().split(/[^a-z0-9]+/).filter((w) => w.length > 2 && w !== 'docs').map((w) => w.replace(/s$/, ''))
  return pages.map((p) => ({ p, n: words.filter((w) => `${p.path} ${p.name}`.toLowerCase().includes(w)).length })).filter((x) => x.n).sort((a, b) => b.n - a.n).slice(0, 3).map((x) => x.p)
}
