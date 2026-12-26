// Serves the built site the way a plain static host does: files, folder index pages, 404.html.
import { readFile, stat } from 'node:fs/promises'
import { createServer } from 'node:http'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { gzipSync } from 'node:zlib'

const root = fileURLToPath(new URL('dist/client', import.meta.url))
const port = Number(process.env.PORT ?? 4173)
const types: Record<string, string> = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.webp': 'image/webp', '.png': 'image/png', '.woff2': 'font/woff2', '.json': 'application/json', '.txt': 'text/plain; charset=utf-8', '.md': 'text/markdown; charset=utf-8' }

createServer(async (request, response) => {
  let status = 200
  let file = path.join(root, path.normalize(decodeURIComponent(new URL(request.url!, 'http://x').pathname)))
  try {
    if ((await stat(file)).isDirectory()) file = path.join(file, 'index.html')
    await stat(file)
  } catch {
    status = 404
    file = path.join(root, '404.html')
  }
  const type = types[path.extname(file)] ?? 'text/plain; charset=utf-8'
  const body = await readFile(file)
  const zip = /text|javascript|json|svg/.test(type) && request.headers['accept-encoding']?.includes('gzip')
  response.writeHead(status, { 'content-type': type, ...(zip && { 'content-encoding': 'gzip' }) })
  response.end(zip ? gzipSync(body) : body)
}).listen(port, () => console.log(`http://localhost:${port}`))
