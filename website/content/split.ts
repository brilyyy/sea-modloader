// Cuts the repository's documents into the pages of map.ts, sends old #anchors on, and collects the functions of `ctx`.
import { existsSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { marked, type Tokens } from 'marked'
import { renderMarkdown } from './markdown.ts'
import { plainMarkdown } from './plain.ts'
import { DOES, GROUPS, LIMITS, OLD, REPLACED, type Page } from './map.ts'

/** `within`: the index of the heading above a small one; the contents list shows it only while you read there. */
export type Heading = { id: string; level: 2 | 3; html: string; within?: number }
export type Fn = { key: string; signatures: string[]; does: string; since?: string; limits: string[]; plugin: string[]; path: string; id: string; group: number }
export type Built = Page & { group: number; html: string; headings: Heading[]; markdown: string; entries: Fn[] }

const plain = (html: string) => html.replace(/<[^>]+>/g, '').replace(/&quot;/g, '"').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&#39;/g, "'").replace(/&amp;/g, '&').replace(/\s+/g, ' ').trim()
/** The headings of a page, and a form for what comes back on many pages: `####` groups, limits, known gaps. */
function levels(html: string, single: boolean) {
  let inside = !single // below a ### (or a ## of a longer page) a #### is one level deeper
  return html
    .replace(/<h([1-4]) (id="[^"]*"[^>]*>.*?)<\/h\1>/g, (_, n, rest) => {
      if (n === '4') return `<h${inside ? 3 : 2} class="minor" ${rest}</h${inside ? 3 : 2}>`
      inside = true
      return `<h${single ? n - 1 : n} ${rest}</h${single ? n - 1 : n}>`
    })
    .replace(/<div class="table-box"(?=[^>]*>\s*<table>\s*<thead>\s*<tr>\s*<th[^>]*>Limit<)/g, '<div class="table-box limits"')
    .replace(/<h[23] class="minor" id="known-gaps[\s\S]*?(?=<h[1-4] |$)/g, (part) => `<section class="gaps">${part}</section>`)
}
const first = (text: string) => text[0]!.toUpperCase() + text.slice(1)

/** Markdown cut before each h2, but not inside a code block. */
function cut(source: string) {
  const parts = ['']
  let fence = false
  for (const line of source.split('\n')) {
    if (line.startsWith('```')) fence = !fence
    if (!fence && line.startsWith('## ')) parts.push('')
    parts[parts.length - 1] += `${line}\n`
  }
  return parts
}

export function loadDocs(repo: string) {
  const read = (file: string) => readFileSync(path.join(repo, file), 'utf8')
  const pages = GROUPS.flatMap((g, group) => g.pages.map((page) => ({ ...page, group })))
  const files = [...new Set([...pages.flatMap((p) => p.parts), ...Object.keys(REPLACED)].map((part) => part.split('#')[0]!))]

  // links come out as "doc:file#hash" first: where that is, is known when everything has been cut
  const resolver = (from: string) => (href: string) => {
    if (/^[a-z]+:/i.test(href)) return href
    const [target = '', hash = ''] = href.split('#')
    const file = target ? path.posix.normalize(path.posix.join(path.posix.dirname(from), target)) : from
    if (file === 'BENCHMARK.md') return '/benchmark'
    if (file === 'CHANGELOG.md') return '/changelog'
    if (files.includes(file)) return `doc:${file}#${hash}`
    if (existsSync(path.join(repo, file))) return null
    throw new Error(`${from}: the link "${href}" leads nowhere`)
  }

  const parts = new Map<string, { html: string; title: string; markdown: string }>()
  const whole = new Map<string, string[]>()
  for (const file of files) {
    const source = read(file)
    const title = file === 'README.md' ? 'Sea' : undefined
    const html = renderMarkdown(source, resolver(file), title).html.split(/(?=<h2 id=)/)
    const markdown = cut(source)
    if (html.length !== markdown.length) throw new Error(`${file}: cannot match its Markdown with its HTML`)
    whole.set(file, html.map((h, i) => {
      const [, id = '', heading = ''] = h.match(/^<h[12] id="([^"]*)"[^>]*>(.*?)<\/h[12]>/) ?? []
      const key = `${file}#${i ? id : ''}`
      parts.set(key, { html: h, title: heading, markdown: markdown[i]!.replace(/^(\s*<[\s\S]*?\n\n)+/, '') })
      return key
    }))
  }

  // every part of a cut document is used once
  const used = new Map<string, string>(Object.entries(REPLACED))
  for (const page of pages) {
    for (const part of page.parts.flatMap((x) => (x.includes('#') ? [x] : whole.get(x)!))) {
      if (!parts.has(part)) throw new Error(`map.ts: there is no "${part}"`)
      if (used.has(part)) throw new Error(`map.ts: "${part}" is on two pages`)
      used.set(part, page.path)
    }
  }
  for (const part of parts.keys()) if (!used.has(part)) throw new Error(`map.ts: "${part}" is on no page`)

  // heading -> page
  const places = new Map<string, string>(), titles = new Set<string>()
  for (const [part, { html }] of parts) for (const [, level, id] of html.matchAll(/<h([1-4]) id="([^"]*)"/g)) {
    const target = `${part.split('#')[0]}#${id}`
    places.set(target, used.get(part)!)
    if (level === '1') titles.add(target)
  }
  const home = (file: string) => used.get(`${file}#`) ?? pages.find((p) => p.parts.some((x) => x.startsWith(file)))!.path
  const address = (target: string, from: string) => {
    const [file = '', hash = ''] = target.split('#')
    const to = hash ? places.get(target) : home(file)
    if (!to) throw new Error(`no heading "#${hash}" in ${file}`)
    // a part that is a page of its own is its top
    const own = pages.find((p) => p.path === to)?.parts
    const top = !hash || titles.has(target) || target in REPLACED || to in { '/docs': 1, '/docs/functions': 1 } || (own?.length === 1 && own[0] === target)
    return top ? to : to === from ? `#${hash}` : `${to}#${hash}`
  }

  const built: Built[] = pages.map((page) => {
    const keys = page.parts.flatMap((x) => (x.includes('#') ? [x] : whole.get(x)!))
    const single = page.parts.length === 1 && page.parts[0]!.includes('#')
    let html = keys.map((k) => parts.get(k)!.html).join('')
    const own = parts.get(keys[0]!)!
    const title = page.title ?? plain(own.title)
    if (single) html = html.replace(/^<h2[^>]*>.*?<\/h2>\n?/, '')
    else html = html.replace(/^<h1[^>]*>.*?<\/h1>\n?/, '')
    html = html.replace(/href="doc:([^"]*)"/g, (_, target) => `href="${address(target, page.path)}"`)
    html = levels(html, single)
    const headings: Heading[] = [...html.matchAll(/<h([23]) (?:class="minor" )?id="([^"]*)"[^>]*>(.*?)<\/h\1>/g)].map((m) => ({ level: Number(m[1]) as 2 | 3, id: m[2]!, html: m[3]!.replace(/<\/?a\b[^>]*>/g, '') }))
    if (single || !headings.length) { // the example and the details of a short section are places to jump to
      const lead = `${html}<h2 id`.indexOf('<h2 id'), code = html.indexOf('<figure class="code">')
      // the list or table after the example; when there is none, the one before it
      const found = [html.slice(Math.max(0, code), lead).search(/<ul>|<div class="table-box"/) + Math.max(0, code), html.slice(0, lead).search(/<ul>|<div class="table-box"/)]
      const list = html.includes('class="minor"') ? -1 : found.find((n) => n >= 0 && /^<(ul|div)/.test(html.slice(n))) ?? -1
      const extra = [{ at: code, id: 'example', html: 'Example' }, { at: list, id: 'details', html: 'Details' }].filter((x) => x.at >= 0 && x.at < lead).sort((a, b) => a.at - b.at)
      for (const x of [...extra].reverse()) html = `${html.slice(0, x.at)}<span id="${x.id}" tabindex="-1"></span>${html.slice(x.at)}`
      headings.unshift(...extra.map(({ id, html }) => ({ level: 2 as const, id, html })))
    }
    headings.forEach((h, i) => { if (h.level === 3 && html.includes(`<h3 class="minor" id="${h.id}"`)) h.within = headings.findLastIndex((x, n) => n < i && x.level === 2) })
    // the same links as on the page, for the Markdown that is copied and served
    const markdown = keys.map((k) => {
      const file = k.split('#')[0]!
      return plainMarkdown(parts.get(k)!.markdown, (href) => {
        const to = resolver(file)(href)
        return to?.startsWith('doc:') ? address(to.slice(4), '') : to
      })
    }).join('\n').trim()
    return { ...page, title, html, headings, markdown, entries: [] }
  })

  // the functions: the table "At a glance", and every heading that is a call
  const table = marked.lexer(parts.get('docs/SCRIPTING.md#at-a-glance')!.markdown).find((t): t is Tokens.Table => t.type === 'table')!
  const services = marked.lexer(parts.get('docs/PLUGINS.md#services')!.markdown).find((t): t is Tokens.Table => t.type === 'table')!
  const codes = (text: string) => [...text.matchAll(/`([^`]+)`/g)].map((m) => m[1]!)
  const keyOf = (signature: string) => (signature.startsWith('ctx.on(') ? `ctx.on("${signature.match(/"([^"]+)"/)![1]}")` : signature.replace(/\(.*/, ''))
  const fns: Fn[] = []
  const add = (signatures: string[], does: string, target: string) => {
    const key = keyOf(signatures[0]!)
    const own = built.flatMap((p) => p.headings.map((h) => ({ p, h }))).find(({ h }) => plain(h.html).startsWith(key + (key.startsWith('ctx.on') ? '' : '(')))
    const page = own?.p ?? built.find((p) => p.path === address(target, '').split('#')[0])!
    const text = own ? page.html.slice(page.html.indexOf(`id="${own.h.id}"`)).split(own.h.level === 2 ? /<h2 id=/ : /<h[23] id=/)[0]! : page.html
    const blocks = text.split(/(?<=<\/(?:p|li|h2)>)/).map(plain)
    const about = own ? blocks[1]! : blocks.find((b) => b.startsWith(key)) ?? blocks[0]!
    // a function that has only a bullet: what follows belongs to it, up to the next function
    const from = blocks.indexOf(about), until = blocks.findIndex((b, i) => i > from && b.startsWith('ctx.'))
    const said = own || !from ? about : blocks.slice(from, until < 0 ? undefined : until).join(' ')
    // "Needs Sea 1.2.3." or, in the first sentence, "(needs Sea 1.2.3)"; further down it is only about a part
    const since = (said.match(/Needs Sea ([\d.]+\d)/) ?? [about, own ? '' : blocks[0]!].map((b) => b.split(/(?<=\.) /)[0]!.match(/\(needs Sea ([\d.]+\d)\)/)).find(Boolean))?.[1]
    const words = plain(text.replace(/<[^>]+>/g, ' ')).split(/[^\d,.]+/).map((w) => w.replace(/[.,]+$/, ''))
    const limits = Object.entries(LIMITS).filter(([k]) => k === key || signatures.some((x) => keyOf(x) === k) || key.startsWith(`${k}.`)).flatMap(([, v]) => v)
    for (const limit of limits) for (const [n] of limit.matchAll(/\d[\d,.]*/g)) if (!words.includes(n)) throw new Error(`map.ts: "${limit}": the text about ${key} has no ${n}`)
    const plugin = services.rows.flatMap(([host, as]) => {
      const names = codes(as!.text).filter((c) => c.startsWith('ctx.')), hosts = codes(host!.text)
      if (!/^\[?`ctx\./.test(as!.text)) return []
      return names.flatMap((n, i) => (signatures.some((x) => x.replace(/\(.*/, '') === n || x.startsWith(`${n}.`)) && !key.startsWith('ctx.on("m') && !key.startsWith('ctx.on("s') && !key.startsWith('ctx.on("f') ? (names.length === hosts.length ? [hosts[i]!] : hosts) : []))
    })
    fns.push({ key, signatures, does: first(DOES[key] || does || about.split(/(?<=\.) /)[0]!), since, limits: limits.map(first), plugin, path: page.path, id: own?.h.id ?? '', group: page.group })
  }
  for (const [call, does] of table.rows) {
    const signatures = codes(call!.text), links = [...does!.text.matchAll(/\[([^\]]+)\]\(#([^)]+)\)/g)]
    const says = does!.text.replace(/\[([^\]]+)\]\([^)]+\)/g, '$1').replace(/`/g, '')
    // a row with two calls and two links is two functions
    const rows = links.length > 1 ? signatures.map((x, i) => [[x], `${links[i]![1]} on the screen`, links[i]![2]] as const)
      : /^ctx\.(emit|expose|read)/.test(signatures[0]!) ? signatures.map((x) => [[x], says, links[0]![2]] as const)
      : [[signatures, says, links[0]?.[2] ?? 'how-scripts-run'] as const]
    for (const [sig, text, hash] of rows) add([...sig], text, `docs/SCRIPTING.md#${hash}`)
  }
  for (const page of built) for (const h of page.headings) {
    const name = plain(h.html)
    if (/^ctx\.[\w.]+\(/.test(name) && !fns.some((x) => x.path === page.path && x.id === h.id)) add([name], '', '')
  }
  const order = (x: Fn) => pages.findIndex((p) => p.path === x.path)
  fns.sort((a, b) => order(a) - order(b))
  for (const page of built) page.entries = fns.filter((x) => x.path === page.path)

  const moved: Record<string, string> = {}
  for (const [target] of places) {
    const [file = '', hash = ''] = target.split('#')
    if (!OLD[file]) continue
    const to = address(target, '')
    if (to !== `${OLD[file]}#${hash}`) moved[`${OLD[file]}#${hash}`] = to
  }
  const groups = GROUPS.map((g) => ({ name: g.name, pages: g.pages.map((p) => p.path) }))
  // /docs/scripting and /docs/plugins were whole documents; their .md stays that
  const whole_ = (file: string) => plainMarkdown(read(file), (href) => {
    const to = resolver(file)(href)
    return to?.startsWith('doc:') ? address(to.slice(4), '') : to
  })
  const documents = { '/docs/scripting': whole_('docs/SCRIPTING.md'), '/docs/plugins': whole_('docs/PLUGINS.md') }
  return { groups, pages: built, fns, moved, documents, files: files.map((x) => path.join(repo, x)) }
}
