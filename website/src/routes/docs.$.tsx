import { createFileRoute, useRouter, useRouterState } from '@tanstack/react-router'
import { use, useEffect } from 'react'
import moved from 'virtual:moved'
import { DocPage } from '@/components/docs/doc-page'
import { Functions } from '@/components/docs/functions'
import { Home } from '@/components/docs/home'
import { leave } from '@/lib/motion'
import { loadPage } from '@/lib/pages'
import { isDoc, pageAt, trimSlash } from '@/lib/site'
import { markdownPath } from '../../content/plain.ts'

const address = (splat = '') => trimSlash(`/docs/${splat}`)
const read = (path: string) => (pageAt(path) ? loadPage(path) : undefined)

export const Route = createFileRoute('/docs/$')({
  // an unknown page is not this route, so it gets the 404 route like any other unknown address
  params: { parse: (params) => (isDoc(address(params._splat)) ? params : (false as never)) },
  validateSearch: (search): { q?: string } => (typeof search.q === 'string' ? { q: search.q } : {}),
  // the new text is there before the old one fades
  beforeLoad: async ({ params, preload }) => {
    await read(address(params._splat))
    if (!preload) await leave(address(params._splat))
  },
  loader: async ({ params }) => {
    const path = address(params._splat)
    await read(path)
    return { path, title: pageAt(path)?.name ?? (path === '/docs' ? 'Docs' : 'All functions') }
  },
  head: ({ loaderData }) => ({
    meta: loaderData ? [{ title: `${loaderData.title} | Sea` }] : [],
    // the same page as Markdown, for programs
    links: loaderData ? [{ rel: 'alternate', type: 'text/markdown', href: markdownPath(loaderData.path) }] : [],
  }),
  component: Docs,
})

function Docs() {
  const { path } = Route.useLoaderData()
  const { q } = Route.useSearch()
  const router = useRouter()
  // an address from when a document was one page: on to where that part is now
  const hash = useRouterState({ select: (s) => s.location.hash })
  useEffect(() => {
    const [to, at] = (moved[`${path}#${hash}`] ?? '').split('#')
    if (to) void router.navigate({ to, hash: at, replace: true })
  }, [path, hash, router])
  if (path === '/docs') return <Home />
  if (path === '/docs/functions') return <Functions q={q} />
  return <Text path={path} />
}

const Text = ({ path }: { path: string }) => <DocPage page={use(loadPage(path))} />
