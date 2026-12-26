// Turns one Markdown document into the HTML of its page, the list of its headings and the text for search.
import { Marked, type Token, type Tokens } from 'marked'
import { lua } from '@tanstack/highlight/languages/lua'
import { rust } from '@tanstack/highlight/languages/rust'
import { shell } from '@tanstack/highlight/languages/shell'
import { toml } from '@tanstack/highlight/languages/toml'
import { escapeHtml, highlighter, luau } from './highlight.ts'

const highlight = highlighter([luau, lua, toml, shell, rust])

/** Inline code: byte patterns, addresses, paths and calls get colour where it helps to read them. */
export function inlineCode(text: string): string {
  if (/^(?:[0-9a-f]{2}|\?\?)(?: +(?:[0-9a-f]{2}|\?\?))+$/i.test(text)) { // every other pair is dimmed, to count them
    const pairs = text.split(/ +/).map((p, i) => (p === '??' ? '<span class="h-wild">??</span>' : i % 2 ? `<span class="h-dim">${p}</span>` : p))
    return `<code class="bytes">${pairs.join(' ')}</code>`
  }
  const kind = /^(?:0x[0-9a-f_]+|[0-9a-f]{8}|M?\+[0-9a-f]+h?)$/i.test(text) ? 'h-number' : /^\S*[/\\]\S*$|^[\w.<>*-]+\.(?:luau|lua|toml|dll|exe|log|cpk|png|wav|mp3|rs|md)$/i.test(text) ? 'h-string' : ''
  if (kind) return `<code><span class="${kind}">${escapeHtml(text)}</span></code>`
  return `<code>${/^(?:ctx\.|\{|[\w.]+\()|^\w+ = /.test(text) ? highlight(text, 'luau') : escapeHtml(text)}</code>`
}

export type Heading = { id: string; level: number; text: string; html: string }
export type Section = { id: string; heading: string; text: string }
export type Rendered = { html: string; headings: Heading[]; sections: Section[] }
/** Returns the address for a link, or null when the link should stay plain text. Throws on a dead link. */
export type ResolveLink = (href: string) => string | null

/** Heading ids the way GitHub makes them. */
export function createSlugger() {
  const seen = new Map<string, number>()
  return (text: string) => {
    const base = text.toLowerCase().replace(/[^\p{L}\p{M}\p{N}\p{Pc} -]/gu, '').replace(/ /g, '-')
    let id = base
    while (seen.has(id)) {
      const n = seen.get(base)! + 1
      seen.set(base, n)
      id = `${base}-${n}`
    }
    seen.set(id, 0)
    return id
  }
}

/** What a reader sees of a token, without markup. */
export function plainText(token: Token): string {
  const t = token as Tokens.Generic
  if (t.type === 'table') return [...t.header, ...t.rows.flat()].map((c: Tokens.TableCell) => c.tokens.map(plainText).join('')).join(' ')
  if (t.type === 'list') return t.items.map(plainText).join(' ')
  if (t.type === 'space') return ' '
  if (t.tokens) return t.tokens.map(plainText).join('')
  return t.text ?? ''
}

const LANGUAGES: Record<string, { label: string; extension: string }> = {
  luau: { label: 'Luau', extension: 'luau' }, lua: { label: 'Lua', extension: 'lua' }, toml: { label: 'TOML', extension: 'toml' },
  rust: { label: 'Rust', extension: 'rs' }, sh: { label: 'Shell', extension: 'sh' },
}

export function codeBlock(source: string, info: string, file?: string): string {
  const [lang = '', flag] = info.split(',')
  const code = flag === 'no_run' && lang === 'rust' ? source.split('\n').filter((l) => !l.startsWith('# ')).join('\n') : source
  const label = file ?? LANGUAGES[lang]?.label ?? 'Text'
  return `<figure class="code"><figcaption><span>${escapeHtml(label)}</span><button type="button" class="copy js-only" data-copy aria-live="polite">Copy</button></figcaption>`
    + `<pre tabindex="0"><code>${highlight(code, lang)}</code></pre></figure>\n`
}

/** The file a block belongs to, if the sentence before it ("…in `sea/sea.toml`:") names one. */
function namedFile(before: Token | undefined, lang: string): string | undefined {
  if (before?.type !== 'paragraph' || !before.raw.trimEnd().endsWith(':')) return
  const extension = LANGUAGES[lang]?.extension
  const spans = (before as Tokens.Paragraph).tokens.filter((t) => t.type === 'codespan').map((t) => (t as Tokens.Codespan).text)
  return extension ? spans.reverse().find((s) => s.endsWith(`.${extension}`)) : undefined
}

export function renderMarkdown(source: string, resolve: ResolveLink, title?: string): Rendered {
  const slug = createSlugger()
  const headings: Heading[] = []
  const sections: Section[] = []
  const marked = new Marked()
  const tables = new Map<string, number>()

  marked.use({
    renderer: {
      codespan: ({ text }) => inlineCode(text),
      heading({ tokens, depth }) {
        const text = tokens.map(plainText).join('')
        const id = slug(text)
        const html = this.parser.parseInline(tokens.map((t) => (t.type === 'link' ? { type: 'text', raw: t.raw, text: (t as Tokens.Link).text } : t)))
        headings.push({ id, level: depth, text, html })
        return `<h${depth} id="${id}" tabindex="-1">${this.parser.parseInline(tokens)}</h${depth}>\n`
      },
      link({ href, tokens }) {
        const inner = this.parser.parseInline(tokens)
        const to = resolve(href)
        return to === null ? inner : `<a href="${escapeHtml(to)}">${inner}</a>`
      },
      blockquote({ tokens }) {
        let title = 'Note'
        const [first, ...rest] = tokens as Tokens.Paragraph[]
        let body: Token[] = tokens
        if (first?.tokens?.[0]?.type === 'strong') {
          title = plainText(first.tokens[0]).replace(/\.$/, '')
          body = [{ ...first, tokens: first.tokens.slice(1) }, ...rest]
        }
        const kind = /preview/.test(title) ? 'warning' : 'note'
        return `<div class="callout ${kind}" role="note"><span class="mark" aria-hidden="true"></span><div><p class="title">${escapeHtml(title)}</p>${this.parser.parse(body)}</div></div>\n`
      },
      table(table) {
        const cell = (c: Tokens.TableCell, wanted: 'th' | 'td') => {
          const tag = c.text ? wanted : 'td' // an empty heading cell is not a heading
          const inner = this.parser.parseInline(c.tokens)
          return `<${tag}${c.align ? ` class="${c.align}"` : ''}>${/^[0-9a-f]{8}$/i.test(c.text) ? `<span class="h-number">${inner}</span>` : inner}</${tag}>`
        }
        // two tables under one heading still need two names
        const under = headings.at(-1)?.text ?? title ?? 'Table'
        const count = (tables.get(under) ?? 0) + 1
        tables.set(under, count)
        const label = count > 1 ? `${under}, table ${count}` : under
        const head = table.header.some((c) => c.text) ? `<thead><tr>${table.header.map((c) => cell(c, 'th')).join('')}</tr></thead>` : ''
        const rows = table.rows.map((r) => `<tr>${r.map((c) => cell(c, 'td')).join('')}</tr>`).join('')
        return `<div class="table-box" tabindex="0" role="region" aria-label="${escapeHtml(label)}"><table>${head}<tbody>${rows}</tbody></table></div>\n`
      },
    },
  })

  const tokens = marked.lexer(source)
  // README.md starts with a centred HTML header; the page has its own title instead
  while (tokens[0] && (tokens[0].type === 'html' || tokens[0].type === 'space')) tokens.shift()
  if (title) tokens.unshift(...marked.lexer(`# ${title}\n\n`))

  let html = ''
  let before: Token | undefined
  const unnamed = createSlugger()
  for (const token of tokens) {
    if (token.type === 'space') continue
    if (token.type === 'html') throw new Error(`HTML in Markdown is not supported: ${token.raw.slice(0, 60)}`)
    if (token.type === 'code') {
      const { text, lang = '' } = token as Tokens.Code
      html += codeBlock(text, lang, namedFile(before, lang.split(',')[0]!))
    } else {
      html += marked.parser([token])
    }
    if (token.type === 'heading' && token.depth < 5) {
      const h = headings.at(-1)!
      sections.push({ id: h.level === 1 ? '' : h.id, heading: h.text, text: '' })
    } else {
      if (!sections.length) sections.push({ id: '', heading: title ?? unnamed('top'), text: '' })
      const section = sections.at(-1)!
      const words = token.type === 'code' ? (token as Tokens.Code).text : plainText(token)
      section.text = `${section.text} ${words}`.replace(/\s+/g, ' ').trim()
    }
    before = token
  }
  return { html, headings, sections }
}
