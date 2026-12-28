import type { CSSProperties } from 'react'
import site from 'virtual:site'
import { PATHS } from '../../content/map.ts'

export const { version, benchmark, groups, functions: functionCount } = site
// the list, not /latest: that one leaves out previews
export const RELEASE = 'https://github.com/brilyyy/sea-modloader/releases'
export const ISSUES = 'https://github.com/brilyyy/sea-modloader/issues'
/** Where the site is served; link previews need whole addresses. */
export const SITE = 'https://sea-modloader.vercel.app'
export const trimSlash = (path: string) => path.replace(/(?<=.)\/+$/, '')
export const isPage = (path: string) => ['/', ...PATHS, '/benchmark', '/changelog'].includes(trimSlash(path))
export const isDoc = (path: string) => PATHS.includes(path)

export const pages = groups.flatMap((g, group) => g.pages.map((p) => ({ ...p, group })))
export const pageAt = (path: string) => pages.find((p) => p.path === path)
/** 0 at the surface, 1 on the floor. */
export const depth = (group: number) => group / (groups.length - 1)
export const depthOf = (path: string) => (path === '/benchmark' ? 0.5 : depth(pageAt(path)?.group ?? 0))
export const at = (d: number) => ({ '--d': d }) as CSSProperties
