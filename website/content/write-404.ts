// Static hosts serve 404.html for unknown addresses. It is the router's own "not found" answer, not a page of
// its own: only then does it hydrate under whatever address the reader typed.
import { writeFile } from 'node:fs/promises'

const server = await import(new URL('../dist/server/server.js', import.meta.url).href)
const response: Response = await server.default.fetch(new Request('http://localhost/no-such-page', { headers: { accept: 'text/html' } }))
if (response.status !== 404) throw new Error(`404.html: expected status 404, got ${response.status}`)
await writeFile(new URL('../dist/client/404.html', import.meta.url), await response.text())
