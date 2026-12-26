// The documents as Markdown for readers that are programs: one .md per page with links that work, and /llms.txt that lists them.

export const markdownPath = (page: string) => (page === '/docs' ? '/docs/index.md' : `${page}.md`)

/** `resolve` is the one the HTML pages use: a site address, or null for a link that stays plain text. */
export function plainMarkdown(source: string, resolve: (href: string) => string | null): string {
  const link = (whole: string, text: string, href: string) => {
    const to = resolve(href)
    if (to === null) return text
    if (to.startsWith('#') || /^[a-z]+:/i.test(to)) return whole.replace(href, to)
    const [page = '', hash] = to.split('#')
    return `[${text}](${markdownPath(page)}${hash ? `#${hash}` : ''})`
  }
  return source
    .replace(/^(\s*<[\s\S]*?\n\n)+/, '') // the centred HTML header of README.md
    .split(/(^```[\s\S]*?^```)/m) // code stays as it is
    .map((part, i) => (i % 2 ? part : part.replace(/\[((?:[^[\]]|\[[^\]]*\])*)\]\(([^)\s]+)\)/g, link)))
    .join('')
}
