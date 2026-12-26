// A request for a file sinks through rewrite rules, mounts, replace_cpk folders and the game's CPK.
import { plate, drawBall, INK, ease } from './engrave.js'
export const LAYERS = ['rule', 'mount', 'replace_cpk'], MODS = ['my-mod', 'balls']
const PATH = 'Asset/model/ball/ball.ftex', TOP = 48, ROW = 52, NONE = 0, FILE = 1, EMPTY = 2, CHECK = 2
const TARGET = [(m) => `sea/mods/${m}/content/ball.ftex`, (m) => `sea/mods/${m}/content/set/${PATH}`, (m) => `sea/mods/${m}/replace_cpk/${PATH}`]
const start = {
  one: { cells: [[NONE, NONE, FILE], [NONE, NONE, NONE]], order: [0, 1] },
  two: { cells: [[NONE, NONE, FILE], [NONE, NONE, FILE]], order: [0, 1] },
  empty: { cells: [[EMPTY, NONE, FILE], [NONE, NONE, NONE]], order: [0, 1] },
  new: { cells: [[NONE, NONE, NONE], [NONE, NONE, NONE]], order: [0, 1], disk: false, wait: 0, asked: true },
}
const fresh = (tab) => ({ tab, ...structuredClone(start[tab]), sink: 1, clock: 0 })

/** Layer first, then the order of the mods: the rule every tab shows. Returns { layer, mod } or null for the game's own file. */
export function winner({ cells, order, tab }) {
  for (let layer = 0; layer < 3; layer++) for (const mod of tab === 'two' ? order : [0]) if (cells[mod][layer] === FILE) return { layer, mod }
  return null
}
const skipped = (s) => s.cells[0].slice(0, winner(s)?.layer ?? 3).includes(EMPTY)

export default {
  id: 'files', height: TOP + 4 * ROW, title: 'Swap a game file', stretch: 150, size: 22, stop: 'Files',
  text: "Put a file in your mod's folder under the path the game uses, and the game loads <b>yours</b>. The original CPK stays untouched.",
  link: ['Replacing a file', '/docs/scripting/replacing-a-file'],
  tabs: [['one', 'One mod'], ['two', 'Two mods'], ['empty', 'Empty file'], ['new', 'New file']],
  initial: () => fresh('one'),
  act(s, act, arg) {
    if (act === 'tab') return fresh(arg)
    if (act === 'swap') return { ...s, order: [...s.order].reverse(), sink: 0 }
    if (act === 'ask') return { ...s, sink: 0, asked: true }
    if (act === 'disk') return { ...s, disk: !s.disk, wait: CHECK - (s.clock % CHECK), asked: false }
    if (act === 'cell') { const [mod, layer] = arg.split('.').map(Number), cells = structuredClone(s.cells); cells[mod][layer] = (cells[mod][layer] + 1) % (s.tab === 'empty' ? 3 : 2); return { ...s, cells, sink: 0 } }
    return s
  },
  tick(s, dt) {
    const n = { ...s, clock: s.clock + dt, sink: Math.min(1, s.sink + dt / 0.9) }
    if (s.wait > 0) { n.wait = Math.max(0, s.wait - dt); if (!n.wait) { n.cells = structuredClone(s.cells); n.cells[0][2] = s.disk ? FILE : NONE } }
    return n
  },
  view(s) {
    const win = winner(s), mods = s.tab === 'two' ? s.order : [0], marks = [], y = (i) => TOP + i * ROW
    marks.push({ x: 0, y: 6, text: `The game asks for <code>${PATH}</code>`, wide: true })
    const NAME = ['Rewrite rules', 'Mounted folders', '<code>replace_cpk</code> folders', "The game's CPK"], WORD = ['no file', 'file', 'empty file']
    for (let i = 0; i < 4; i++) marks.push({ x: 0, y: y(i) + 2, h: 44, w: 32, text: NAME[i], kind: 'name', dim: win ? i > win.layer : false })
    const known = !s.wait, shown = s.asked !== false
    for (let i = 0; i < 3; i++) for (const [k, mod] of mods.entries()) {
      const v = s.tab === 'new' && i === 2 ? (s.disk ? FILE : NONE) : s.cells[mod][i], on = shown && win?.layer === i && win.mod === mod
      const where = `${MODS[mod]}, ${['rewrite rule', 'mounted folder', 'replace_cpk folder'][i]}`
      if (s.tab === 'new') { if (i === 2) marks.push({ x: 34, y: y(i) + 2, w: 40, h: 44, act: 'disk', text: s.disk ? 'Delete the file' : 'Add the file', on }); else marks.push({ x: 34, y: y(i) + 2, w: 40, h: 44, kind: 'fixed', text: 'no file' }) }
      else marks.push({ x: 34 + k * 21, y: y(i) + 2, w: mods.length === 2 ? 19 : 40, h: 44, act: 'cell', arg: `${mod}.${i}`, text: mods.length === 2 ? `<small>${MODS[mod]}</small>${WORD[v]}` : WORD[v], on, off: v === NONE, label: `${where}: ${WORD[v]}` })
    }
    marks.push({ x: 34, y: y(3) + 2, w: 40, h: 44, text: 'always there', kind: 'fixed', on: shown && !win })
    const result = s.tab === 'new' && !shown
      ? (known ? `Sea has seen the change. It counts <b>the next time the game asks</b>.` : 'Changed on the disk. Sea checks its folders about every two seconds.')
      : win ? `The game loads <code>${TARGET[win.layer](MODS[win.mod])}</code>` : `The game loads its own file, ${s.tab === 'new' ? 'because the folder has none' : 'because no mod has one'}.`
    const more = s.tab === 'empty' && skipped(s) && shown ? '. The empty file above cannot be used, so Sea went on to the next one.' : ''
    // short lines: the whole rule is visible on a phone. A rule that is off is commented out, line by line.
    const line = (i, ...text) => `‹cell:0.${i}|${(s.cells[0][i] ? text : text.map((t) => `-- ${t}`)).join('\n    ')}›${s.cells[0][i] === EMPTY ? '\n    -- the file is empty' : ''}`
    const toml = { file: 'sea/sea.toml', lang: 'toml', code: `[sea]\nmods = [${s.tab === 'two' ? `‹swap|${s.order.map((m) => `"${MODS[m]}"`).join(', ')}›` : '"my-mod"'}]` }
    const script = { file: 'sea/mods/my-mod/main.luau', lang: 'luau', code: `return {\n  init = function(ctx)\n    local ball =\n      "${PATH}"\n    ${line(0, 'ctx.rewrite(ball,', '  "content/ball.ftex")')}\n    ${line(1, 'ctx.mount(', '  "content/set", true)')}\n  end,\n}` }
    return {
      hint: { one: 'Click a layer to add or remove its file.', two: 'Swap the order, or give one mod a rule.', empty: 'Click a layer to try a file, an empty file or none.', new: s.disk ? 'Delete the file, wait a moment, then ask again.' : 'Add the file, wait a moment, then ask again.' }[s.tab],
      buttons: s.tab === 'new' ? [{ act: 'ask', text: 'Ask again', main: true }] : s.tab === 'two' ? [{ act: 'swap', text: 'Swap the mods' }] : [],
      marks, result: result + more,
      note: s.tab === 'two' ? 'Rules beat folders, whatever the order of the mods.' : '',
      code: s.tab === 'two' ? [toml] : s.tab === 'new' ? [{ file: 'sea/mods/my-mod', lang: 'text', code: `replace_cpk/\n    Asset/model/ball/\n        ${s.disk ? '‹disk|ball.ftex›' : '‹disk|›'}` }] : [script],
    }
  },
  inks: () => [INK.foam, INK.teal, INK.buoy],
  paint(g, s, t, w) {
    const left = w * 0.77, win = winner(s), goal = win ? win.layer : 3
    // a shaft of water, denser with every layer
    for (let i = 0; i < 4; i++) {
      const y = TOP + i * ROW, a = [0.34, 0.5, 0.68, 0.9][i]
      const grad = g.createLinearGradient(left, 0, w, 0); grad.addColorStop(0, plate(1, a)); grad.addColorStop(1, plate(1, a * 0.75))
      g.fillStyle = grad; g.fillRect(left, y, w - left, ROW - 4)
    }
    g.fillStyle = plate(0, 0.9); g.beginPath(); g.moveTo(left, TOP) // the surface
    for (let x = left; x <= w; x += 6) g.lineTo(x, TOP - 6 + 3 * Math.sin(x * 0.06 + t * 1.6)); g.lineTo(w, TOP + 2); g.lineTo(left, TOP + 2); g.fill()
    if (s.sink >= 1 && s.asked !== false) { const y = TOP + goal * ROW + ROW / 2; g.fillStyle = plate(2, 1); g.fillRect(w * 0.745, y - 5, w * 0.12, 6) } // the way from the file to the request
  },
  over(ctx, s, t, w) {
    const win = winner(s), goal = win ? win.layer : 3, from = TOP - 16, to = TOP + goal * ROW + ROW / 2 - 2, k = ease(s.sink), y = s.asked === false ? from + 2 * Math.sin(t * 1.6) : from + (to - from) * k, x = w * 0.885
    ctx.fillStyle = INK.foam; ctx.fillRect(x - 1, 0, 2, Math.max(0, y - 13)); drawBall(ctx, x, y, 14, k * goal * 1.4)
    if (s.tab === 'new' && s.wait > 0) { ctx.strokeStyle = INK.buoy; ctx.lineWidth = 3; ctx.beginPath(); ctx.arc(w * 0.97 - 8, TOP + 2 * ROW + ROW / 2 - 2, 9, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * (1 - s.wait / CHECK)); ctx.stroke() }
  },
}
