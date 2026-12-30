// Which part of which document stands on which page. The text itself stays in the repository's Markdown.
// A part is `file#heading` (an h2), `file#` (what stands before the first h2) or `file` (the whole document).
export type Page = { path: string; name: string; parts: string[]; about: string; title?: string; demo?: [id: string, tab: string] }
export type Group = { name: string; pages: Page[] }

const S = 'docs/SCRIPTING.md', P = 'docs/PLUGINS.md', G = 'docs/GUIDE.md', C = 'CONTRIBUTING.md'
const s = '/docs/scripting', p = '/docs/plugins'

/** Where a document was one page before; its #anchors are sent on from there. */
export const OLD: Record<string, string> = { [G]: '/docs', [S]: s, [P]: p, [C]: '/docs/contributing' }

/** Groups lie deeper the later they come: the first at the surface, the last on the floor. */
export const GROUPS: Group[] = [
  { name: 'Start', pages: [
    { path: '/docs/install', name: 'Install', title: 'Install Sea', parts: [`${G}#`, `${G}#install`, `${G}#what-it-does`, `${G}#build`], about: 'What you need, what goes where, and how to remove it.' },
    { path: '/docs/first-mod', name: 'Your first mod', parts: [`${G}#your-first-mod`], about: 'A folder, one line in sea.toml, and a script that shows the score.' },
    { path: '/docs/agent', name: 'With an agent', title: 'Make a mod with an agent', parts: ['starter/sea/AGENTS.md'], about: 'The guide your coding agent reads: what to write, how to check it, and what it must leave to you.', demo: ['agent', 'loop'] },
    { path: '/docs/sea-toml', name: 'sea.toml', parts: [`${G}#seatoml`, `${G}#game-settings`], about: 'Which mods are on, and every other setting of Sea.' },
    { path: '/docs/trouble', name: "Something doesn't work", title: "Something doesn't work", parts: [`${G}#if-something-goes-wrong`, `${C}#reporting-a-crash`], about: 'Where to look, and how to play without mods.' },
  ] },
  { name: 'Scripts', pages: [
    { path: s, name: 'How scripts run', title: 'Luau scripting', parts: [`${S}#`, `${S}#how-scripts-run`], about: 'Where a script lives, what it may do, and when Sea stops it.', demo: ['limits', 'callback'] },
    { path: `${s}/reloading`, name: 'Reloading', parts: [`${S}#reloading`], about: 'Save the file and the running game takes the new version.', demo: ['rules', 'mistake'] },
    { path: `${s}/settings-and-files`, name: 'Files and settings', parts: [`${S}#files-and-settings`], about: "Read the mod's own files and its config.toml." },
    { path: `${s}/modules`, name: 'Modules and editor', title: 'Modules and editor support', parts: [`${S}#modules`, `${S}#editor-support`], about: 'Split a script over several files, and let your editor check it.' },
    { path: `${s}/timers`, name: 'Timers', parts: [`${S}#timers`], about: 'Call a function again and again, and stop it.' },
    { path: `${s}/log`, name: 'Log and loaded files', parts: [`${S}#log-and-loaded-files`], about: 'Write to sea.log, and see every file the game loads.' },
  ] },
  { name: 'Game files', pages: [
    { path: `${s}/replacing-a-file`, name: 'Replacing a file', parts: [`${S}#replacing-a-file`], about: 'Give the game your file for one of its paths.', demo: ['files', 'one'] },
    { path: `${s}/changing-a-menu-layout`, name: 'Changing a menu layout', parts: [`${S}#changing-a-menu-layout`], about: 'Find a menu object and move or scale it when the game starts.' },
    { path: `${s}/replacing-a-shader`, name: 'Replacing a shader', parts: [`${S}#replacing-a-shader`], about: 'Find a shader by name and replace it when the game starts.' },
    { path: `${s}/mounting-a-folder`, name: 'Mounting a folder', parts: [`${S}#mounting-a-folder`], about: 'Give the game a whole folder, for example one for each team.', demo: ['files', 'two'] },
    { path: `${s}/made-files`, name: 'Files made by the script', parts: [`${S}#files-made-by-the-script`], about: 'Build a file in the script, or change one that another mod brings.' },
  ] },
  { name: 'The match', pages: [
    { path: `${s}/match-information`, name: 'Match information', parts: [`${S}#match-information`], about: 'Who plays, where, in which tournament and in which kits.' },
    { path: `${s}/score-and-clock`, name: 'Score and clock', parts: [`${S}#score-and-clock`], about: 'Your script hears about each goal and each minute.', demo: ['events', 'score'] },
  ] },
  { name: 'Screen and input', pages: [
    { path: `${s}/overlay`, name: 'Overlay and keys', title: 'Overlay, keys and saved values', parts: [`${S}#overlay-keys-and-saved-values`], about: 'Show text, listen to keys and pads, and keep a value for the next session.', demo: ['events', 'key'] },
    { path: `${s}/settings-page`, name: 'Settings page', parts: [`${S}#settings-page`], about: 'Sliders, toggles and choices that players change in the game.' },
    { path: `${s}/images-and-sound`, name: 'Images and sound', parts: [`${S}#images-and-sound`], about: 'Put a PNG on the screen and play a WAV or MP3.' },
  ] },
  { name: 'Match settings', pages: [
    { path: `${s}/game-rules`, name: 'Game rules', parts: [`${S}#game-rules`], about: 'Stadium, weather, match length, kits and more, decided at Kick Off.', demo: ['rules', 'rules'] },
    { path: `${s}/camera`, name: 'Camera', parts: [`${S}#camera`], about: 'Distance, height and field of view in play.', demo: ['rules', 'camera'] },
    { path: `${s}/badges`, name: 'Badges and armband', parts: [`${S}#sleeve-badges-and-the-armband`], about: 'The sleeve badges of both teams and the UEFA armband.' },
    { path: `${s}/videos`, name: 'Competition videos', parts: [`${S}#competition-videos`], about: 'Your own video before a match of a league or cup.' },
  ] },
  { name: 'Between mods', pages: [
    { path: `${s}/messages`, name: 'Messages and calls', parts: [`${S}#messages-and-calls`], about: 'Mods and plugins tell each other things and ask each other for answers.' },
  ] },
  { name: 'Native plugins', pages: [
    { path: p, name: 'Write a plugin', title: 'Write a plugin', parts: [`${P}#`, `${P}#write-one`, `${P}#build-and-enable`, `${P}#what-a-plugin-can-break`], about: 'A DLL in Rust, for what a script cannot reach.' },
    { path: `${p}/events`, name: 'Events', parts: [`${P}#events`], about: 'What Sea tells a plugin, one event at a time.' },
    { path: `${p}/services`, name: 'Services', parts: [`${P}#services`, `${P}#shared-values`], about: 'What a plugin can ask Sea to do. The names beside them are the script calls.' },
    { path: `${p}/memory`, name: 'Memory services and ABI', title: 'Memory services and ABI', parts: [`${P}#memory-services-unsafe`, `${P}#a-page-of-settings`, `${P}#abi`], about: 'Read, write and hook the game itself.' },
  ] },
  { name: 'Ecosystem', pages: [
    { path: '/docs/ecosystem', name: 'Mod ecosystem', parts: ['docs/ECOSYSTEM.md'], about: 'Plugins and mods made for Sea, and how to add yours.' },
    { path: `${p}/skip-intro`, name: 'skip-intro', parts: ['plugins/skip-intro/README.md'], about: 'Goes straight past logos, opening movie and title screen. The plugin that comes with Sea.', demo: ['plugins', 'intro'] },
    { path: `${p}/weather-engine`, name: 'weather-engine', parts: ['plugins/weather-engine/README.md'], about: 'Chooses the weather of every match, lets it change during play, and publishes wind, temperature, rain and more for other mods.' },
    { path: `${p}/organic-aero`, name: 'organic-aero', parts: ['plugins/organic-aero/README.md'], about: 'Kicks, flight and bounce more like a real ball, also in rain and snow. A port of the mods by bobbitozx.' },
    { path: `${p}/loose-ball`, name: 'loose-ball', parts: ['plugins/loose-ball/README.md'], about: 'Players fight for a loose ball. A port of the mod by bobbitozx.' },
    { path: `${p}/sdk-changelog`, name: 'SDK changelog', parts: ['crates/sea-sdk/CHANGELOG.md'], about: 'What changed in each version of sea-sdk.' },
  ] },
  { name: 'Inside Sea', pages: [
    { path: '/docs/design', name: 'Design', parts: ['docs/DESIGN.md'], about: 'Why Sea is as it is.' },
    { path: '/docs/contributing', name: 'Contributing', parts: [`${C}#`, `${C}#rules`, `${C}#license-of-what-you-send`, `${C}#layout`, `${C}#checks`, `${C}#release-files`], title: 'Contributing', about: 'Rules, layout and checks for work on Sea itself.' },
    { path: '/docs/credits', name: 'Credits and license', parts: [`${G}#credits-and-license`], about: 'Whose ideas and libraries Sea builds on.' },
  ] },
]

/** Parts that became something else than a page of text. */
export const REPLACED: Record<string, string> = { [`${G}#ready-to-use`]: `${p}/skip-intro`, [`${S}#at-a-glance`]: '/docs/functions' }

/** What a function does, where the table "At a glance" says it for several at once. */
export const DOES: Record<string, string> = {
  'ctx.read': 'Reads a file of the mod as text',
  'ctx.toml': 'Reads a TOML file of the mod as a table',
  'ctx.config': "The mod's config.toml as a table",
  'ctx.every': 'Calls a function again and again',
  'ctx.emit': 'Sends a message to mods and plugins',
  'ctx.on("mod:name")': 'Hears the messages of a mod',
  'ctx.overlay.is_open': 'Says if the overlay shows the page of this mod',
  'ctx.expose': 'Offers a function to other mods',
  'ctx.call': 'Calls a function of another mod',
}

/** The limits of a function in a few words. The build stops when one of their numbers is no longer in the text about it. */
export const LIMITS: Record<string, string[]> = {
  'ctx.rewrite': ['10,000 rules per mod'],
  'ctx.provide': ['16 MiB per file, 64 MiB and 1,000 files per mod'],
  'ctx.served': ['16 MiB per file'],
  require: ['1 MiB per file'],
  'ctx.on("file_loaded")': ['Can be lost when many files load at once'],
  'ctx.on("score")': ['Checked every 500 ms'],
  'ctx.game.rule': ['1,000 rules per mod'],
  'ctx.game.camera': ['Factors from 0.5 to 2.0'],
  'ctx.game.uniform': ['Badge ids from 0 to 100'],
  'ctx.game.video': ['1,000 rules per mod'],
  'ctx.overlay.text': ['4,096 bytes and 40 lines'],
  'ctx.overlay.image': ['8 per mod, 2048 x 2048 pixels, 8 MiB per file'],
  'ctx.sound': ['8 sounds at once over all mods, 10 MiB per file'],
  'ctx.key': ['One function per key and mod'],
  'ctx.every': ['32 timers per mod, 0.1 to 86,400 seconds'],
  'ctx.emit': ['64 KiB per value'],
  'ctx.call': ['64 KiB per value, 10 seconds for an answer'],
  'ctx.store': ['64 KiB per mod'],
  'ctx.settings': ['32 settings per mod'],
  'ctx.read': ['1 MiB per file'],
  'ctx.config': ['1 MiB'],
  'ctx.log': ['100 messages per start of the game'],
}

export const PATHS = ['/docs', '/docs/functions', ...GROUPS.flatMap((g) => g.pages.map((x) => x.path))]
