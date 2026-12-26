import { createFileRoute } from '@tanstack/react-router'
import { use } from 'react'
import { Benchmark } from '@/components/docs/benchmark'
import { leave } from '@/lib/motion'
import { loadPage } from '@/lib/pages'
import { benchmark } from '@/lib/site'

export const Route = createFileRoute('/benchmark')({
  beforeLoad: async ({ preload }) => {
    await loadPage('/benchmark')
    if (!preload) await leave('/benchmark')
  },
  head: () => ({ meta: [{ title: `Sea and sider ${benchmark.sider} in the same match | Sea` }], links: [{ rel: 'alternate', type: 'text/markdown', href: '/benchmark.md' }] }),
  component: () => <Benchmark page={use(loadPage('/benchmark'))} />,
})
