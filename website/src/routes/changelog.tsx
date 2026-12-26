import { createFileRoute } from '@tanstack/react-router'
import { use } from 'react'
import { Changelog } from '@/components/docs/changelog'
import { leave } from '@/lib/motion'
import { loadPage } from '@/lib/pages'

export const Route = createFileRoute('/changelog')({
  beforeLoad: async ({ preload }) => {
    await loadPage('/changelog')
    if (!preload) await leave('/changelog')
  },
  head: () => ({ meta: [{ title: 'Changelog | Sea' }], links: [{ rel: 'alternate', type: 'text/markdown', href: '/changelog.md' }] }),
  component: () => <Changelog page={use(loadPage('/changelog'))} />,
})
