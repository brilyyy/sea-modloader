// A script that never ends is stopped at its limit. All scripts share one thread, so the others wait until then; the game does not,
// except for its files during init.
import { plate, drawBall, INK, mix } from './engrave.js'
const KIND = { callback: { limit: 50, slow: 25, span: 80 }, init: { limit: 5000, slow: 0.7, span: 8000 } } // milliseconds; slow: how much slower the drawing runs
const fresh = (tab) => ({ tab, loop: true, state: 'idle', ms: 0, clock: 0 })
const LANE = 66, TOP = 34

// Memory: each script has its own tank, drawn to scale up to its limit. What the game loads for a replaced file is in no tank.
export const LIMIT = 32 // MiB, as in docs/SCRIPTING.md
const STEP = 4, ROOM = LIMIT - 1 // the script's own objects take part of the last MiB, so 31 files of 1 MiB fit and the next read fails
const FULL = 24, FLOOR = 174, TANK = [0, 0.22, 0.44], WIDE = 0.19, OUT = 0.69 // y of the 32 MiB line and of the bottom; x as parts of the width
const level = (mib) => FLOOR - (FLOOR - FULL) * mib / LIMIT
const empty = () => ({ tab: 'memory', others: [6, 11], used: 0, shown: 0, failed: false, pack: false, grown: 0, clock: 0 })
const EXPLAIN = {
  callback: ['When you press a key or a goal goes in, Sea calls your script. Each call gets 50 ms.', 'Sea ends a call that takes longer and logs an error. The next call runs as usual.'],
  init: ['<code>init</code> is the first thing a script runs, and it gets 5 seconds.', "The game's files wait for <code>init</code>, so keep it short. Sea turns off a script that takes longer."],
  memory: ["Each mod's script can use up to 32 MiB of RAM. Mods don't share it, and a small script uses far less.", "Everything the script holds counts, including files it reads. A file it swaps doesn't, because the game loads that one."],
}
const MEMORY_CODE = `return {
  init = function(ctx)
    local kept = {}
    ctx.key("F6", function()
      for _ = 1, 4 do
        local n = #kept + 1
        local file = \`data/{n}.bin\`
        kept[n] = ctx.read(file)
      end
    end)
    ctx.key("F7", function()
      ctx.mount(
        "content/stadiums", true)
    end)
  end,
}`
const memory = {
  act(s, act) {
    if (act === 'again') return empty()
    if (act === 'pack') return { ...s, pack: true }
    if (act === 'read') return { ...s, used: Math.min(ROOM, s.used + STEP), failed: s.used + STEP > ROOM }
    return s
  },
  tick: (s, dt) => { const k = 1 - Math.exp(-dt * 6), to = (v, goal) => (Math.abs(goal - v) < 0.01 ? goal : mix(v, goal, k)); return { ...s, clock: s.clock + dt, shown: to(s.shown, s.used), grown: to(s.grown, +s.pack) } },
  view(s) {
    const tank = (i, name, mib) => [{ x: TANK[i] * 100, y: 0, w: WIDE * 100, h: 20, kind: 'under', text: `${LIMIT} MiB` }, { x: TANK[i] * 100 - 1.5, y: FLOOR + 8, w: WIDE * 100 + 3, h: 44, kind: 'under', text: `${name}<br>${mib} MiB` }]
    return {
      hint: 'Keep reading files until the script is full.',
      buttons: [{ act: 'read', text: 'Read 4 files of 1 MiB', main: true }, { act: 'pack', text: 'Replace a 2 GB stadium pack', pressed: s.pack }, { act: 'again', text: 'Start again' }],
      marks: [...tank(0, 'Script A', s.others[0]), ...tank(1, 'Script B', s.others[1]), ...tank(2, 'This script', s.used), { x: OUT * 100, y: FLOOR + 8, w: 31, h: 44, kind: 'under', text: s.pack ? 'Files the game loads: 2 GB' : 'Files the game loads' }],
      result: (s.failed ? 'The last read failed: <b>not enough memory</b>. The script keeps what it had, and nothing else notices.' : s.used ? `This script holds ${s.used} of ${LIMIT} MiB.` : 'This script holds no files yet.')
        + (s.pack ? ' The game loads the 2 GB pack itself, so no tank rises.' : ''),
      code: [{ file: 'sea/mods/my-mod/main.luau', lang: 'luau', code: MEMORY_CODE }],
      log: s.failed ? 'key: memory error: not enough memory' : '',
      note: 'The 2 GB block is not to scale.',
      explain: EXPLAIN.memory,
    }
  },
  paint(g, s, t, w) {
    const used = [...s.others, s.shown]
    TANK.forEach((at, i) => {
      const x = w * at, W = w * WIDE
      g.fillStyle = plate(1, 0.12); g.fillRect(x, FULL, W, FLOOR - FULL)
      g.fillStyle = plate(i === 2 ? 2 : 1, i === 2 ? 1 : 0.85); g.fillRect(x, level(used[i]), W, FLOOR - level(used[i]))
      g.fillStyle = plate(0, 0.9); g.fillRect(x, FULL - 10, 4, FLOOR - FULL + 14); g.fillRect(x + W - 4, FULL - 10, 4, FLOOR - FULL + 14); g.fillRect(x, FLOOR, W, 4)
      for (let a = x + 6; a < x + W - 8; a += 14) g.fillRect(a, FULL - 3, 8, 4) // the line at 32 MiB
    })
    const top = mix(96, FULL - 10, s.grown)
    g.fillStyle = plate(0, 0.55); g.fillRect(w * OUT, top, w * (1 - OUT), FLOOR + 4 - top)
  },
  over(ctx, s, t, w) {
    const x = w * (TANK[2] + WIDE / 2)
    if (!s.failed) return drawBall(ctx, x, level(s.shown) - 8 + 2 * Math.sin(t * 1.6), 9, t * 0.5)
    const y = FULL + 16
    ctx.fillStyle = INK.buoy; ctx.fillRect(x - 11, y - 11, 22, 22); ctx.strokeStyle = INK.night; ctx.lineWidth = 3; ctx.beginPath(); ctx.moveTo(x - 5, y - 5); ctx.lineTo(x + 5, y + 5); ctx.moveTo(x + 5, y - 5); ctx.lineTo(x - 5, y + 5); ctx.stroke()
  },
}
export default {
  id: 'limits', beside: true, title: "One bad script won't stop the match", stretch: 94, size: 27, stop: 'Limits', height: TOP + 3 * LANE,
  text: 'Sea runs scripts next to the game and cuts off the ones that hang or take too much memory.',
  link: ['How scripts run', '/docs/scripting#how-scripts-run'],
  tabs: [['callback', 'Callback: 50 ms'], ['init', 'Start: 5 seconds'], ['memory', 'Memory: 32 MiB']],
  initial: () => ({ ...fresh('callback'), state: 'stopped', ms: 50 }),
  act(s, act, arg) {
    if (act === 'tab') return arg === 'memory' ? empty() : { ...fresh(arg), state: 'stopped', ms: KIND[arg].limit }
    if (s.tab === 'memory') return memory.act(s, act)
    if (act === 'run') return { ...s, state: 'running', ms: 0 }
    if (act === 'loop') return { ...fresh(s.tab), loop: !s.loop }
    return s
  },
  tick(s, dt) {
    if (s.tab === 'memory') return memory.tick(s, dt)
    const n = { ...s, clock: s.clock + dt }, k = KIND[s.tab]
    if (s.state === 'running') { const end = s.loop ? k.limit : k.limit * 0.06; n.ms = Math.min(end, s.ms + dt * 1000 / k.slow); if (n.ms >= end) n.state = s.loop ? 'stopped' : 'done' }
    return n
  },
  view(s) {
    if (s.tab === 'memory') return memory.view(s)
    const k = KIND[s.tab], init = s.tab === 'init', x = 26 + 74 * k.limit / k.span, name = (i, text) => ({ x: 0, y: TOP + i * LANE + 14, w: 24, h: 44, kind: 'name', text })
    const body = s.loop ? 'while true do end' : 'ctx.log("ready")'
    return {
      hint: 'Run the script, then change its line and run it again.',
      buttons: [{ act: 'run', text: s.state === 'running' ? 'Running' : 'Run it', main: true }],
      marks: [name(0, init ? 'Game files' : 'The game'), name(1, 'Other scripts'), name(2, 'This script'), { x, y: 4, kind: 'limit', text: init ? '5 seconds' : '50 ms' }],
      result: s.state === 'running' ? 'Running.' : s.state === 'idle' ? 'Not started.' : s.state === 'done' ? 'Done long before the limit.'
        : init ? 'Stopped. Sea turns the script off.' : 'Stopped. The next call runs as usual.',
      code: [{ file: 'sea/mods/my-mod/main.luau', lang: 'luau', code: init ? `return {\n    init = function(ctx)\n        ‹loop|${body}›\n    end,\n}` : `return {\n    init = function(ctx)\n        ctx.on("score", function(s)\n            ‹loop|${body}›\n        end)\n    end,\n}` }],
      log: s.state === 'stopped' ? (init ? '[my-mod] script disabled: … script execution budget exceeded' : 'score: … script execution budget exceeded') : s.state === 'done' && !init ? '[my-mod] ready' : s.state === 'done' ? '[my-mod] ready' : '',
      note: init ? '' : 'Slowed down 25 times.',
      explain: EXPLAIN[s.tab],
    }
  },
  inks: (s) => [INK.foam, INK.teal, s.state === 'stopped' ? INK.coral : INK.buoy],
  paint(g, s, t, w) {
    if (s.tab === 'memory') return memory.paint(g, s, t, w)
    const k = KIND[s.tab], x0 = w * 0.26, W = w - x0, x = (ms) => x0 + W * ms / k.span, init = s.tab === 'init'
    const lane = (i, until, v, p = 1) => { const y = TOP + i * LANE + LANE / 2 - 3; for (let f = 0; f < 24; f++) { const a = x0 + W * f / 24; if (a >= until) break; g.fillStyle = plate(p, v * (0.5 + 0.5 * Math.abs(Math.sin((f + (init ? 0 : t * 1.2)) * 0.55)))); const hgt = 13 + 8 * Math.sin((f - t * 2.4) * 0.55); g.fillRect(a, y - hgt, W / 24 - 3, hgt * 2) } }
    const waits = (i) => { const at = s.state === 'idle' ? 0 : s.ms, y = TOP + i * LANE + 16; g.fillStyle = plate(1, 0.13); g.fillRect(x0, y, w - x0, LANE - 38); if (s.state !== 'running') { g.save(); g.beginPath(); g.rect(x(at), 0, w, 999); g.clip(); lane(i, w, 0.8); g.restore() } }
    if (init) waits(0); else lane(0, w, 0.95)
    waits(1)
    if (s.state !== 'idle') { const y = TOP + 2 * LANE + LANE / 2 - 3, a = x(s.ms); g.fillStyle = plate(2, 1); g.fillRect(x0, y - 18, Math.max(3, a - x0), 36) }
    g.fillStyle = plate(0, 0.9); for (let y = TOP - 6; y < TOP + 3 * LANE; y += 14) g.fillRect(x(k.limit) - 1.5, y, 3, 9)
  },
  over(ctx, s, t, w) {
    if (s.tab === 'memory') return memory.over(ctx, s, t, w)
    const k = KIND[s.tab], x0 = w * 0.26, W = w - x0, stuck = s.tab === 'init', go = stuck ? (s.state === 'running' ? 0 : s.state === 'idle' ? 0 : (s.ms / k.span) + 0.1) : 0, u = stuck ? go : (t * 0.08) % 1, f = u * 24, y = TOP + LANE / 2 - 3 - (13 + 8 * Math.sin((f - t * 2.4) * 0.55)) - 10
    drawBall(ctx, x0 + 12 + (W - 24) * u, y, 11, t * 1.5)
    if (s.state === 'stopped') { const x = x0 + W * k.limit / k.span, yy = TOP + 2.5 * LANE - 3; ctx.fillStyle = INK.buoy; ctx.fillRect(x - 11, yy - 11, 22, 22); ctx.strokeStyle = INK.night; ctx.lineWidth = 3; ctx.beginPath(); ctx.moveTo(x - 5, yy - 5); ctx.lineTo(x + 5, yy + 5); ctx.moveTo(x + 5, yy - 5); ctx.lineTo(x - 5, yy + 5); ctx.stroke() }
  },
}
