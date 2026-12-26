// Reads the repository and builds every page's content. A link or anchor that leads nowhere fails the build.
import { readFileSync } from 'node:fs'
import path from 'node:path'
import { existsSync } from 'node:fs'
import { parseBenchmark } from './benchmark.ts'
import { parseChangelog } from './changelog.ts'
import { demoData, homeContent, landingContent } from './landing.ts'
import { renderMarkdown } from './markdown.ts'
import { OLD } from './map.ts'
import { markdownPath, plainMarkdown } from './plain.ts'
import { loadDocs } from './split.ts'

export function loadContent(repo: string) {
  const read = (file: string) => readFileSync(path.join(repo, file), 'utf8')
  const docs = loadDocs(repo)
  const version = read('Cargo.toml').match(/\[workspace\.package\][^[]*?\nversion = "([^"]+)"/)?.[1]
  if (!version) throw new Error('Cargo.toml: no workspace version')

  const benchmark = parseBenchmark(read('BENCHMARK.md'))
  const [, siderFiles, seaFiles, siderModules, seaModules] = benchmark.load
  if (seaFiles!.median >= siderFiles!.median || seaModules!.median >= siderModules!.median) {
    throw new Error('BENCHMARK.md: Sea no longer loads faster, so the text on the start page is wrong')
  }

  // links of the benchmark report go to the pages, or stay text
  const resolve = (href: string) => {
    if (/^[a-z]+:/i.test(href)) return href
    const [target = '', hash] = href.split('#')
    if (!target) return `#${hash}`
    const file = path.posix.normalize(target)
    const page = docs.pages.find((p) => p.parts.some((x) => x.split('#')[0] === file))
    if (page) return page.path
    if (existsSync(path.join(repo, file)) && !hash) return null
    throw new Error(`BENCHMARK.md: the link "${href}" leads nowhere`)
  }
  // the chart block goes after the paragraph that says where it was measured
  const report = renderMarkdown(read('BENCHMARK.md'), resolve).html.replace(/^<h1[\s\S]*?<\/h1>\n?/, '')
  const cut = report.indexOf('</p>', report.indexOf('<p>Everything here')) + 4
  if (!report.includes('<p>Everything here')) throw new Error('BENCHMARK.md: the paragraph "Everything here…" is gone')

  const groups = docs.groups.map((g) => ({ name: g.name, pages: g.pages.map((to) => { const p = docs.pages.find((x) => x.path === to)!; return { path: to, name: p.name, title: p.title!, about: p.about } }) }))
  const site = { version, benchmark, groups, functions: docs.fns.length }

  const pages: Record<string, object> = {}
  for (const p of docs.pages) {
    pages[p.path] = {
      path: p.path, title: p.title, about: p.about, group: p.group, html: p.html, headings: p.headings, entries: p.entries, markdown: p.markdown,
      demo: p.demo && demoData(benchmark, ...p.demo),
    }
  }
  pages['/benchmark'] = { html: report.slice(0, cut), after: report.slice(cut) }

  // a link of the changelog goes to the part itself
  const part = (href: string) => {
    const [file = '', hash] = href.split('#')
    const old = `${OLD[file]}#${hash}`, to = docs.moved[old] ?? (hash ? old : resolve(href))
    const [path, id] = to?.split('#') ?? []
    if (id && !docs.pages.find((p) => p.path === path)?.html.includes(`id="${id}"`) && !docs.moved[old]) throw new Error(`CHANGELOG.md: the link "${href}" leads nowhere`)
    return to
  }
  pages['/changelog'] = { releases: parseChangelog(read('CHANGELOG.md'), version, part) }

  const strip = (html: string) => html.replace(/<figure class="code"><figcaption>.*?<\/figcaption>/gs, ' ').replace(/<[^>]+>/g, ' ').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, '&').replace(/\s+/g, ' ').trim()
  const search = docs.pages.flatMap((p) => {
    let above = ''
    return p.html.split(/(?=<h[23] (?:class="minor" )?id=")/).map((part) => {
      const [whole = '', level, minor, id = '', heading = ''] = part.match(/^<h([23]) (class="minor" )?id="([^"]*)"[^>]*>(.*?)<\/h\1>/s) ?? []
      const entry = { path: p.path, page: p.title!, group: p.group, id, heading: strip(heading), above: minor || level === '3' ? above : '', text: strip(part.slice(whole.length)) }
      if (level === '2' && !minor) above = entry.heading
      return entry
    })
  })
  const functions = docs.fns.map((f) => ({ ...f, key: f.key }))

  // the links of the demos are checked like the links of the documents
  const landing = landingContent(read, benchmark)
  for (const { link: [, href] } of landing.demos) {
    const [to, hash] = href.split('#')
    const page = docs.pages.find((p) => p.path === to)
    if (to !== '/benchmark' && (!page || (hash && !page.html.includes(`id="${hash}"`)))) throw new Error(`src/demos: the link "${href}" leads nowhere`)
  }

  const home = homeContent(benchmark)
  for (const t of home.tasks) if (!docs.pages.some((p) => p.path === t.to)) throw new Error(`the docs home: "${t.to}" leads nowhere`)

  // the Markdown of every page, and the list of them
  const texts: Record<string, string> = {}
  for (const p of docs.pages) texts[markdownPath(p.path)] = `# ${p.title}\n\n${p.markdown.replace(/^##? .*\n+/, '')}\n`
  for (const [to, text] of Object.entries(docs.documents)) texts[markdownPath(to)] = text
  const line = (to: string, name: string, about: string) => `- [${name}](${markdownPath(to)}): ${about}`
  texts['/docs/index.md'] = ['# What do you want to do?', '', ...groups.flatMap((g) => [`## ${g.name}`, '', ...g.pages.map((p) => line(p.path, p.title, p.about)), '']), line('/docs/functions', 'All functions', 'Everything a script can do with `ctx`.'), ''].join('\n')
  texts['/docs/functions.md'] = ['# All functions', '', ...docs.fns.map((f) => `- ${f.signatures.map((s) => `\`${s}\``).join(', ')}: ${f.does} ([page](${markdownPath(f.path)}))`), ''].join('\n')
  const bench = plainMarkdown(read('BENCHMARK.md'), resolve)
  texts['/benchmark.md'] = bench
  texts['/changelog.md'] = plainMarkdown(read('CHANGELOG.md'), part)
  texts['/llms.txt'] = [
    '# Sea', '', '> A mod loader and mod engine for FL_2027. Mods are folders of plain files, Luau scripts and native plugins.', '',
    ...groups.flatMap((g) => [`## ${g.name}`, '', ...g.pages.map((p) => line(p.path, p.title, p.about)), '']),
    '## More', '', line('/docs/functions', 'All functions', 'Everything a script can do.'), line('/benchmark', 'Benchmark', 'Sea and sider in the same match.'), line('/changelog', 'Changelog', 'What changed in each version.'), '',
  ].join('\n')

  return { site, landing, home, pages, functions, moved: docs.moved, search, texts, files: [path.join(repo, 'Cargo.toml'), path.join(repo, 'BENCHMARK.md'), path.join(repo, 'CHANGELOG.md'), ...docs.files] }
}
