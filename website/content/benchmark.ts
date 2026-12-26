// The numbers of the charts, read from the Results table of BENCHMARK.md.
import { marked, type Tokens } from 'marked'
/** The columns of the Results table in BENCHMARK.md, which are the rows of each chart. */
const COLUMNS = ['No loader', 'sider, files', 'Sea, files', 'sider, modules', 'Sea, modules'] as const

const ROWS = {
  load: 'Kick Off to the pitch, s',
  start: 'Start to the ENTER screen, s',
  fps: 'Frame rate in open play',
  cpu: 'CPU in play, % of one core',
}
export type Run = { median: number; low: number; high: number }
export type Benchmark = { sea: string; sider: string } & Record<keyof typeof ROWS, Run[]>

/** "**22.7** (22.7–23.4)" -> median 22.7, runs from 22.7 to 23.4 */
export function parseRun(cell: string): Run {
  const m = cell.replace(/\*/g, '').trim().match(/^([\d.]+)(?:\s*\(([\d.]+)[–-]([\d.]+)\))?$/)
  if (!m) throw new Error(`BENCHMARK.md: cannot read the value "${cell}"`)
  const median = Number(m[1])
  return { median, low: Number(m[2] ?? median), high: Number(m[3] ?? median) }
}

export function parseBenchmark(source: string): Benchmark {
  const table = marked.lexer(source).find((t): t is Tokens.Table => t.type === 'table' && t.header.length === COLUMNS.length + 1)
  if (!table || COLUMNS.some((name, i) => table.header[i + 1]!.text !== name)) throw new Error('BENCHMARK.md: the Results table has changed')
  const versions = source.match(/^Sea ([\d.]+) and the official \[sider ([\d.]+)\]/m)
  if (!versions) throw new Error('BENCHMARK.md: the first sentence no longer names both versions')
  const row = (label: string) => {
    const found = table.rows.find((r) => r[0]!.text === label)
    if (!found) throw new Error(`BENCHMARK.md: no row "${label}"`)
    return found.slice(1).map((c) => parseRun(c.text))
  }
  return { sea: versions[1]!, sider: versions[2]!, load: row(ROWS.load), start: row(ROWS.start), fps: row(ROWS.fps), cpu: row(ROWS.cpu) }
}
