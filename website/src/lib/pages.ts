import pages from 'virtual:pages'
import type { Release } from '../../content/changelog.ts'
import type { Heading, Fn } from '../../content/split.ts'

export type Page = {
  path: string; title: string; about: string; group: number; html: string; headings: Heading[]; entries: Fn[]; markdown: string
  demo?: import('@/demos/types.ts').DemoData; after?: string; releases?: Release[]
}
const cache = new Map<string, Promise<Page>>()

/** One page. It stays out of the loader data, so it is not written into the document twice. */
export function loadPage(path: string): Promise<Page> {
  let page = cache.get(path)
  if (!page) {
    page = pages[path]!().then((m) => m.default)
    cache.set(path, page)
    // tells React's use() that there is nothing to wait for any more
    const known = page
    known.then((value) => Object.assign(known, { status: 'fulfilled', value }), () => cache.delete(path))
  }
  return page
}
