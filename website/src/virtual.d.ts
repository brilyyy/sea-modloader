declare module 'virtual:site' {
  import type { loadContent } from '@content/load.ts'
  const site: ReturnType<typeof loadContent>['site']
  export default site
}
declare module 'virtual:landing' {
  import type { landingContent } from '@content/landing.ts'
  const landing: ReturnType<typeof landingContent>
  export default landing
}
declare module 'virtual:home' {
  import type { homeContent } from '@content/landing.ts'
  const home: ReturnType<typeof homeContent>
  export default home
}
declare module 'virtual:functions' {
  import type { Fn } from '@content/split.ts'
  const functions: Fn[]
  export default functions
}
declare module 'virtual:moved' {
  const moved: Record<string, string>
  export default moved
}
declare module 'virtual:pages' {
  const pages: Record<string, () => Promise<{ default: import('@/lib/pages').Page }>>
  export default pages
}
