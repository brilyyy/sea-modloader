import { fileURLToPath } from 'node:url'
import tailwindcss from '@tailwindcss/vite'
import { tanstackStart } from '@tanstack/react-start/plugin/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'
import { PATHS } from './content/map.ts'
import { content } from './content/plugin.ts'

const at = (p: string) => fileURLToPath(new URL(p, import.meta.url))

export default defineConfig({
  resolve: { alias: { '@': at('./src') } },
  plugins: [
    content(at('..')),
    tanstackStart({
      // every page becomes a file; content/write-404.ts adds 404.html
      pages: ['/', ...PATHS, '/benchmark', '/changelog'].map((path) => ({ path })),
      prerender: { enabled: true, autoStaticPathsDiscovery: false, crawlLinks: false, failOnError: true },
    }),
    react(),
    tailwindcss(),
  ],
})
