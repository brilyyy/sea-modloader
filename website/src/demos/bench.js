// The four questions of BENCHMARK.md.
import { plate, INK, mix, ease } from './engrave.js'
const ROW = 46, ROWS = ['No loader', 'sider, files', 'Sea, files', 'sider, modules', 'Sea, modules']
const X = 24, W = 53 // percent of the width: where the bars start, how long the longest can be
/** `benchmark` is what content/benchmark.ts reads from BENCHMARK.md: every number here comes from it. */
export default function bench(benchmark) {
  // rows: no loader; sider, files; Sea, files; sider, modules; Sea, modules
  const NUMBERS = Object.fromEntries(['load', 'fps', 'cpu', 'start'].map((k) => [k, benchmark[k].map((r) => [r.median, r.low, r.high])]))
  const gap = (k, a, b) => (NUMBERS[k][a][0] - NUMBERS[k][b][0]).toFixed(1)
  const more = (a, b) => Math.round((NUMBERS.cpu[a][0] / NUMBERS.cpu[b][0] - 1) * 100) // how much more CPU Sea uses
  const SETS = {
    load: { name: 'Loading', unit: 'Kick Off to the pitch, seconds. Less is better.', max: 28, result: `With files only, Sea loads the match <b>${gap('load', 1, 2)} s faster</b>. With ten modules on top, the lead is about ${gap('load', 3, 4)} s.` },
    fps: { name: 'Frame rate', unit: 'Frames per second in open play. More is better.', max: 124, result: 'We found no difference. The graphics card sets the limit here.' },
    cpu: { name: 'CPU', unit: 'CPU in play, % of one core. Less is better.', max: 366, result: `<b>sider wins this one.</b> Sea uses ${more(2, 1)} % more with files and ${more(4, 3)} % more with modules.` },
    start: { name: 'Start', unit: 'Start to the ENTER screen, seconds. Less is better.', max: 42, result: "Sea is ahead by less than a second, which you won't notice." },
  }

  return {
    id: 'benchmark', height: 5 * ROW + 6, title: 'Measured against sider', stretch: 72, size: 31, stop: 'Benchmark',
    text: `We ran the same match on the same Mac with Sea and with sider ${benchmark.sider}. We haven't measured it on Windows.`,
    link: ['All numbers, including where sider wins', '/benchmark'],
    tabs: Object.entries(SETS).map(([id, s]) => [id, s.name]),
    initial: () => ({ tab: 'load', from: 'load', move: 1, clock: 0 }),
    act: (s, act, arg) => (act === 'tab' ? { ...s, from: s.tab, tab: arg, move: 0 } : s),
    tick: (s, dt) => ({ ...s, clock: s.clock + dt, move: Math.min(1, s.move + dt / 0.5) }),
    view(s) {
      const set = SETS[s.tab]
      return {
        hint: set.unit, plain: true, buttons: [],
        marks: ROWS.flatMap((name, i) => { const [median, low, high] = NUMBERS[s.tab][i].map((n) => (set.max < 100 ? n.toFixed(1) : `${n}`)); return [
          { x: 0, y: i * ROW + 1, w: 23, h: 44, kind: 'name', text: name, plain: !name.startsWith('Sea') },
          { x: X + W * high / set.max + 1.4, y: i * ROW + 1, h: 44, kind: 'value', text: median, sub: `${low} to ${high}` }] }),
        result: set.result, code: [], note: 'Medians of 3 runs. The thin lines show the lowest and highest.',
      }
    },
    inks: () => [INK.foam, INK.teal, INK.grey],
    paint(g, s, t, w) {
      ROWS.forEach((name, i) => {
        const at = (tab) => NUMBERS[tab][i][0] / SETS[tab].max, len = w * W / 100 * mix(at(s.from), at(s.tab), ease(s.move)), x = w * X / 100, y = i * ROW + 6, sea = name.startsWith('Sea')
        if (name === 'No loader') { g.strokeStyle = plate(0, 0.9); g.lineWidth = 4; g.strokeRect(x + 2, y + 4, len - 4, ROW - 20); return }
        const grad = g.createLinearGradient(x, 0, x + len, 0); grad.addColorStop(0, plate(sea ? 1 : 2, sea ? 0.7 : 0.45)); grad.addColorStop(1, plate(sea ? 1 : 2, sea ? 1 : 0.8)); g.fillStyle = grad
        g.beginPath(); g.moveTo(x, y); for (let k = 0; k <= 8; k++) g.lineTo(x + len + 2 * Math.sin(k * 1.1 + t * 1.5 + i), y + (ROW - 12) * k / 8); g.lineTo(x, y + ROW - 12); g.fill()
      })
    },
    over(ctx, s, t, w) {
      if (s.move < 1) return
      ctx.strokeStyle = INK.foam; ctx.lineWidth = 2
      ROWS.forEach((_, i) => { const [, low, high] = NUMBERS[s.tab][i], x = (v) => w * (X + W * v / SETS[s.tab].max) / 100, y = i * ROW + 23; ctx.beginPath(); ctx.moveTo(x(low), y); ctx.lineTo(x(high), y); for (const v of [low, high]) { ctx.moveTo(x(v), y - 6); ctx.lineTo(x(v), y + 6) } ctx.stroke() })
    },
  }
}
