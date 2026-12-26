// The versions of CHANGELOG.md. Its newest version has to be the one in Cargo.toml.
import { renderMarkdown, type ResolveLink } from './markdown.ts'

export type Release = { version: string; date: string; html: string }

export function parseChangelog(source: string, version: string, resolve: ResolveLink): Release[] {
  const releases = source.split(/^## /m).slice(1).map((part) => {
    const [, number, date, text] = part.match(/^(\d+\.\d+\.\d+) \((\d{4}-\d\d-\d\d)\)\n([\s\S]+)$/) ?? []
    if (!number || !date) throw new Error(`CHANGELOG.md: cannot read "## ${part.split('\n')[0]}"`)
    // "New" and "Fixed" come back in each version, so they are no anchors
    return { version: number, date, html: renderMarkdown(text!, resolve).html.replace(/<h3 id="[^"]*" tabindex="-1">/g, '<h3>') }
  })
  if (releases[0]?.version !== version) throw new Error(`CHANGELOG.md: the newest version is ${releases[0]?.version}, but Cargo.toml has ${version}`)
  return releases
}
