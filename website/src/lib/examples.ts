// A name in the text that also stands in the example above it shows its place there: on hover, focus or tap.
// Nothing is written into the documents for this. Where the Highlight API is missing the text stays as it is.
const DULL = new Set(['nil', 'true', 'false', 'init', 'local', 'end', 'ctx'])

/** Where `name` stands in `code`, as whole words. A call is also found by its name alone. */
export function places(code: string, name: string): [number, number][] {
  const found = (text: string): [number, number][] => {
    const escaped = text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
    return [...code.matchAll(new RegExp(`${/^\w/.test(text) ? '(?<![\\w.])' : ''}${escaped}${/\w$/.test(text) ? '(?!\\w)' : ''}`, 'g'))].map((m) => [m.index, m.index + m[0].length])
  }
  if (name.length < 3 || DULL.has(name)) return []
  const exact = found(name)
  return exact.length || !/^[\w.]+\(/.test(name) ? exact : found(name.replace(/\(.*/s, ''))
}

export function linkExamples(article: HTMLElement) {
  if (!('highlights' in CSS)) return
  type Link = { pre: HTMLElement; at: [number, number][] }
  const blocks: { pre: HTMLElement; text: string }[] = [], seen = new Set<string>(), links = new Map<HTMLElement, Link>()
  for (const el of article.querySelectorAll<HTMLElement>('h2:not(.minor), .code pre, :is(p, li, td) code')) {
    if (el.closest('.demo, a')) continue
    if (el.tagName === 'H2') { blocks.length = 0; seen.clear() } // an example belongs to its section
    else if (el.tagName === 'PRE') blocks.unshift({ pre: el, text: el.textContent! })
    else {
      const name = el.textContent!, link = blocks.map((b) => ({ pre: b.pre, at: places(b.text, name) })).find((b) => b.at.length)
      if (!link) continue
      links.set(el, link)
      el.classList.add('in-example')
      if (!seen.has(name)) el.tabIndex = 0 // the first of its kind is enough for the keyboard
      seen.add(name)
    }
  }
  const peek = document.createElement('div')
  peek.className = 'peek'
  peek.setAttribute('role', 'status')
  let shown: HTMLElement | undefined
  const hide = () => {
    CSS.highlights.delete('example')
    peek.remove()
    if (shown) links.get(shown)!.pre.closest('figure')!.classList.remove('asked')
    shown = undefined
  }
  const show = (el: HTMLElement) => {
    if (el === shown) return
    hide()
    const { pre, at } = links.get(el)!, text = pre.textContent!
    shown = el
    const ranges = at.map(([from, to]) => {
      const range = new Range(), walk = document.createTreeWalker(pre, NodeFilter.SHOW_TEXT)
      let pos = 0
      for (let node = walk.nextNode(); node; node = walk.nextNode()) {
        const end = pos + node.textContent!.length
        if (from >= pos && from < end) range.setStart(node, from - pos)
        if (to > pos && to <= end) { range.setEnd(node, to - pos); break }
        pos = end
      }
      return range
    })
    CSS.highlights.set('example', new Highlight(...ranges))
    pre.closest('figure')!.classList.add('asked')
    if (ranges.some((r) => { const box = r.getBoundingClientRect(); return box.top > 130 && box.bottom < innerHeight })) return
    // the example has scrolled away: bring its lines here
    const lines = [...new Set(at.map(([from]) => text.slice(0, from).split('\n').length))]
    peek.innerHTML = '<p></p><code></code>'
    peek.firstElementChild!.textContent = `${lines.length > 1 ? 'Lines' : 'Line'} ${lines.join(', ')} of the example`
    peek.lastElementChild!.textContent = lines.map((n) => text.split('\n')[n - 1]!.trim()).join('\n')
    document.body.append(peek)
    const word = el.getBoundingClientRect()
    peek.style.left = `${Math.max(12, Math.min(word.left, innerWidth - peek.offsetWidth - 12)) + scrollX}px`
    peek.style.top = `${word.bottom + scrollY + 8}px`
  }
  const abort = new AbortController(), on = (type: string, fn: (e: Event) => void) => document.addEventListener(type, fn, { signal: abort.signal })
  for (const type of ['pointerover', 'focusin', 'click']) on(type, (e) => {
    const el = (e.target as Element).closest?.<HTMLElement>('.in-example')
    if (el && links.has(el)) show(el)
    else if (shown && !peek.contains(e.target as Node)) hide()
  })
  on('keydown', (e) => (e as KeyboardEvent).key === 'Escape' && hide())
  return () => { hide(); abort.abort() }
}
