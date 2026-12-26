import { useRouter } from '@tanstack/react-router'
import { Command } from 'cmdk'
import { useEffect, useState } from 'react'
import functions from 'virtual:functions'
import home from 'virtual:home'
import { at, depth, groups as docGroups } from '@/lib/site'
import { search, type Hit, type Section } from '@/lib/search'
import { Icon } from './icon'
import { Dialog, DialogClose, DialogContent } from './ui/dialog'

let index: Section[] | undefined

export default function SearchDialog({ open, close, restoreFocus }: { open: boolean; close: () => void; restoreFocus: (e: Event) => void }) {
  const router = useRouter()
  const [query, setQuery] = useState('')
  const [state, setState] = useState<'loading' | 'ready' | 'failed'>(index ? 'ready' : 'loading')
  const load = () => {
    setState('loading')
    fetch('/search.json')
      .then((r) => (r.ok ? (r.json() as Promise<Section[]>) : Promise.reject(r.status)))
      .then((sections) => { index = sections; setState('ready') })
      .catch(() => setState('failed'))
  }
  useEffect(() => { if (open && !index) load() }, [open])

  const go = (to: string, hash?: string) => {
    close()
    void router.navigate({ to, hash })
  }
  const asked = query.trim()
  const found = asked && index ? search(index, functions, asked) : undefined

  return (
    <Dialog open={open} onOpenChange={(o) => !o && close()}>
      <DialogContent open={open} enter={{ y: -8 }} title="Search the docs" className="search-dialog" onCloseAutoFocus={restoreFocus}>
        <Command shouldFilter={false} loop label="Search the docs" className="flex min-h-0 flex-1 flex-col">
          <div className="search-input">
            <Icon name="search" />
            <Command.Input value={query} onValueChange={setQuery} placeholder="Search the docs" />
            <DialogClose className="icon-button" aria-label="Close"><Icon name="close" /></DialogClose>
          </div>
          {asked && state === 'loading' && <Message title="Loading the search index" text="This happens once per visit." />}
          {asked && state === 'failed' && (
            <Message title="The search index did not load" text="Check your connection. The menu of the docs still works.">
              <button type="button" className="cursor-pointer font-bold underline" onClick={load}>Try again</button>
            </Message>
          )}
          {asked && state === 'ready' && found!.calls.length + found!.groups.length === 0 && <Message title={`Nothing found for “${asked}”`} text="Check the spelling, or search for one word of it." />}
          <Command.List className="search-list" label="Results">
            {!asked && home.tasks.map((t) => (
              <Command.Item key={t.to} value={t.to} onSelect={() => go(t.to)} className="result">
                <b>{t.name}</b>
                <code className="truncate text-muted-foreground">{t.code}</code>
              </Command.Item>
            ))}
            {found && found.calls.length > 0 && (
              <Command.Group heading={<span className="group-name">Functions</span>}>{found.calls.map((r) => <Row key={r.key} hit={r} go={go} code />)}</Command.Group>
            )}
            {found?.groups.map((g) => (
              <Command.Group key={g.group} heading={<span className="group-name" style={at(depth(g.group))}><span className="square" />{docGroups[g.group]!.name}</span>}>
                {g.hits.map((r) => <Row key={r.key} hit={r} go={go} />)}
              </Command.Group>
            ))}
          </Command.List>
          <p className="search-keys"><span>Up and Down to choose</span><span>Enter to open</span><span>Escape to close</span></p>
        </Command>
      </DialogContent>
    </Dialog>
  )
}

function Row({ hit, go, code }: { hit: Hit; go: (to: string, hash?: string) => void; code?: boolean }) {
  return (
    <Command.Item value={code ? `fn ${hit.key}` : hit.key} onSelect={() => go(hit.path, hit.id || undefined)} className="result">
      {code ? <code>{hit.title}</code> : <b>{hit.title}</b>}
      <span className="truncate text-muted-foreground">{hit.before}<strong className="text-foreground">{hit.match}</strong>{hit.after}</span>
    </Command.Item>
  )
}

function Message({ title, text, children }: { title: string; text: string; children?: React.ReactNode }) {
  return (
    <div role="status" className="p-6">
      <p className="font-bold">{title}</p>
      <p className="text-muted-foreground">{text}</p>
      {children}
    </div>
  )
}
