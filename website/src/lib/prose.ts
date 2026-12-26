import { useRouter } from '@tanstack/react-router'
import type { MouseEvent, SyntheticEvent } from 'react'
import { loadPage } from './pages'
import { isPage, pageAt } from './site'

/** Clicks inside rendered Markdown: the copy buttons, and links that stay on the site. Pointing at a link loads its page. */
export function useProse() {
  const router = useRouter()
  const address = (event: SyntheticEvent) => {
    const href = (event.target as HTMLElement).closest('a')?.getAttribute('href')
    return href?.startsWith('/') && isPage(href.split('#')[0]!) ? href : undefined
  }
  const early = (event: SyntheticEvent) => {
    const to = address(event)?.split('#')[0]
    if (to && pageAt(to)) void loadPage(to)
  }
  const onClick = (event: MouseEvent) => {
    const copy = (event.target as HTMLElement).closest<HTMLButtonElement>('button[data-copy]')
    if (copy && !copy.closest('.demo')) {
      void navigator.clipboard.writeText(copy.closest('figure')!.querySelector('pre')!.textContent ?? '').then(() => {
        copy.textContent = 'Copied'
        setTimeout(() => (copy.textContent = 'Copy'), 2000)
      })
      return
    }
    const href = address(event)
    if (!href || event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return
    event.preventDefault()
    const [to, hash] = href.split('#')
    void router.navigate({ to, hash })
  }
  return { onClick, onPointerOver: early, onFocus: early }
}
