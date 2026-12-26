// What the start page takes from the repository: the start state of the demos (so that the page is complete HTML), and its code blocks.
import demos from '../src/demos/all.js'
import type { Demo, DemoData } from '../src/demos/types.ts'
import type { Benchmark } from './benchmark.ts'
import { codeBlock } from './markdown.ts'

// what a user says to their own coding agent; AGENTS.md is the guide in the sea folder
export const PROMPT = 'Read sea/AGENTS.md. Make a mod that shows the score, and give team 101 snow at its home matches.'

// lib.rs of "Write one" in docs/PLUGINS.md, shortened to one event. The test compares it with the document.
export const PLUGIN = `#![forbid(unsafe_code)]

use sea_sdk::{Event, Host, Plugin, export_plugin};

struct Snow;

impl Plugin for Snow {
    fn event(&mut self, host: &Host, event: Event<'_>) {
        if let Event::Key("F6") = event {
            host.log("pressed");
        }
    }
}

export_plugin!(|host: &Host| {
    // \`None\` refuses to load.
    host.bind("F6", true).ok()?;
    Some(Snow)
});`

/** What the page needs of a demo before its code is loaded: the words of its first state. */
function dataOf(d: Demo, tab?: string): DemoData {
  const { id, title, text, link, tabs, stop, stretch, size, height, beside } = d
  const s = d.initial()
  return { id, title, text, link, stop, stretch, size, height, beside, tabs: tab ? tabs.filter(([t]) => t === tab) : tabs, view: d.view(tab && s.tab !== tab ? d.act(s, 'tab', tab) : s) }
}

/** A demo inside a document: one tab. The picture that stands in without JavaScript shows the first tab only. */
export function demoData(benchmark: Benchmark, id: string, tab: string): DemoData {
  const d = (demos(benchmark) as unknown as Demo[]).find((x) => x.id === id)
  if (!d || !d.tabs.some(([t]) => t === tab)) throw new Error(`map.ts: there is no demo "${id}" with a tab "${tab}"`)
  return { ...dataOf(d, tab), still: d.initial().tab === tab }
}

/** The six tasks of the docs home, each with the demo that shows it and what is clicked in it first. */
const TASKS: { name: string; to: string; code: string; says: string; demo: [string, string]; steps?: [string, string?][] }[] = [
  { name: 'Make a mod with an agent', to: '/docs/agent', code: 'Read sea/AGENTS.md. Make a mod that', says: 'Your agent writes the files and reads sea.log. You look at the game and say if it works.', demo: ['agent', 'loop'], steps: [['save'], ['save']] },
  { name: 'Replace a file', to: '/docs/scripting/replacing-a-file', code: 'sea/mods/my-mod/replace_cpk/', says: 'Put your file under the same path. The game loads yours, and its CPK stays as it is.', demo: ['files', 'one'], steps: [['cell', '0.1']] },
  { name: 'React to a goal', to: '/docs/scripting/score-and-clock', code: 'ctx.on("score", fn)', says: 'Sea calls your script when a goal goes in.', demo: ['events', 'score'], steps: [['goal', 'home']] },
  { name: 'Change a match', to: '/docs/scripting/game-rules', code: 'ctx.game.rule({ home = 101 }, { weather = "snow" })', says: 'Name the match and what should be different. It counts from Kick Off.', demo: ['rules', 'rules'] },
  { name: 'Write a plugin', to: '/docs/plugins', code: 'mods = ["native:snow"]', says: 'A Rust DLL can do what scripts cannot. It has full access to your computer.', demo: ['plugins', 'intro'] },
  { name: "Something doesn't work", to: '/docs/trouble', code: 'sea/sea.log', says: 'Sea writes down why it stopped a script. Look there first.', demo: ['limits', 'callback'], steps: [['run']] },
]

export const homeContent = (benchmark: Benchmark) => ({ prompt: PROMPT, tasks: TASKS.map((t) => ({ ...t, demo: demoData(benchmark, ...t.demo) })) })

export function landingContent(read: (file: string) => string, benchmark: Benchmark) {
  const block = (file: string, lang: string) => {
    const code = read(file).match(new RegExp('^```' + lang + '\\n([\\s\\S]*?)^```', 'm'))?.[1]
    if (!code) throw new Error(`${file}: no ${lang} block`)
    return code.trimEnd()
  }
  const manifest = block('docs/PLUGINS.md', 'toml')
  const lib = manifest.indexOf('[lib]')
  if (lib < 0 || !manifest.includes('sea-sdk = ')) throw new Error('docs/PLUGINS.md: the Cargo.toml of "Write one" has changed')

  const data = (demos(benchmark) as unknown as Demo[]).map((d) => dataOf(d))
  return {
    demos: data,
    prompt: codeBlock(PROMPT, 'text', 'Prompt'),
    luau: codeBlock(block('docs/SCRIPTING.md', 'luau'), 'luau', 'sea/mods/example/main.luau'),
    rust: codeBlock(PLUGIN, 'rust', 'src/lib.rs'),
    cargo: codeBlock(manifest.slice(lib), 'toml', 'Cargo.toml'),
  }
}
