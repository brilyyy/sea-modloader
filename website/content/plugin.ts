// Vite plugin: the content of load.ts as modules. Each page is its own chunk.
//   virtual:site         version, benchmark numbers, menu
//   virtual:functions    the functions of `ctx`
//   virtual:moved        old #anchors and where they are now
//   virtual:landing      the start state of the demos and the code of the start page
//   virtual:pages        path -> () => one page
//   /docs/*.md, /llms.txt  the documents as Markdown, see plain.ts
//   /search.json         headings and text, fetched when the search dialog opens (a fetch can be tried again, an import cannot)
import type { Plugin } from 'vite'
import { loadContent } from './load.ts'

export function content(repo: string): Plugin {
  let loaded: ReturnType<typeof loadContent> | undefined
  const get = () => (loaded ??= loadContent(repo))
  return {
    name: 'sea-content',
    buildStart() {
      loaded = undefined
      for (const file of get().files) this.addWatchFile(file)
    },
    resolveId: (id) => (id.startsWith('virtual:') && /^virtual:(site|landing|home|functions|moved|pages|page\/.*)$/.test(id) ? `\0${id}` : undefined),
    load(id) {
      if (!id.startsWith('\0virtual:')) return
      const name = id.slice('\0virtual:'.length)
      const json = (value: unknown) => `export default ${JSON.stringify(value)}`
      if (name === 'site') return json(get().site)
      if (name === 'landing') return json(get().landing)
      if (name === 'home') return json(get().home)
      if (name === 'functions') return json(get().functions)
      if (name === 'moved') return json(get().moved)
      if (name === 'pages') return `export default {${Object.keys(get().pages).map((to) => `${JSON.stringify(to)}: () => import(${JSON.stringify(`virtual:page${to}`)})`).join(',')}}`
      return json(get().pages[name.slice('page'.length)])
    },
    generateBundle() {
      if (this.environment.name === 'client') this.emitFile({ type: 'asset', fileName: 'search.json', source: JSON.stringify(get().search) })
      if (this.environment.name === 'client') for (const [file, source] of Object.entries(get().texts)) this.emitFile({ type: 'asset', fileName: file.slice(1), source })
    },
    configureServer(server) {
      server.middlewares.use('/search.json', (_request, response) => {
        response.setHeader('content-type', 'application/json')
        response.end(JSON.stringify(get().search))
      })
      server.middlewares.use((request, response, next) => {
        const text = get().texts[request.url?.split('?')[0] ?? '']
        if (text === undefined) return next()
        response.setHeader('content-type', 'text/plain; charset=utf-8')
        response.end(text)
      })
      server.watcher.on('change', (file) => {
        if (!get().files.includes(file)) return
        loaded = undefined
        server.moduleGraph.invalidateAll()
        server.ws.send({ type: 'full-reload' })
      })
    },
  }
}
