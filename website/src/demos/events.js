// A small match runs a script: goals and the clock arrive as an event, a key press as another.
import { plate, drawBall, INK, mix, ease } from './engrave.js'
const fresh = (tab) => ({ tab, home: 0, away: 0, minute: tab === 'score' ? 12 : 31, play: false, open: true, count: 0, stored: 0, note: '', from: 0, to: 0, fly: 1, since: 0, clock: 0 })
export const period = (m) => (m < 45 ? 'first_half' : m === 45 ? 'half_time' : m < 90 ? 'second_half' : 'finished')
const LAST = 90
const minuteOn = (s) => (s.minute >= LAST ? s : { ...s, minute: s.minute + 1, play: s.play && s.minute + 1 < LAST })

export default {
  id: 'events', height: 260, title: 'React to every goal', stretch: 108, size: 25, stop: 'Events',
  text: 'Your script hears about each goal and each minute, and can answer with text, a picture or a sound. Players open its text page with Space.',
  link: ['Score and clock', '/docs/scripting/score-and-clock'],
  tabs: [['score', 'Goals and clock'], ['key', 'A saved value']],
  initial: () => fresh('score'),
  act(s, act, arg) {
    if (act === 'tab') return fresh(arg)
    if (act === 'play') return { ...s, play: !s.play && s.minute < LAST, since: 0 }
    if (act === 'minute') return minuteOn(s)
    if (act === 'again') return { ...fresh('score'), minute: 0, open: s.open }
    if (act === 'goal' && s.minute < LAST) return { ...s, [arg]: s[arg] + 1, from: s.to, to: arg === 'home' ? 1 : -1, fly: 0 }
    if (act === 'f1') return { ...s, open: !s.open }
    if (act === 'f6') return { ...s, count: s.count + 1, stored: s.count + 1, note: '' }
    if (act === 'reload') return { ...s, count: s.stored, note: 'reloaded' }
    return s
  },
  tick(s, dt) {
    let n = { ...s, clock: s.clock + dt, fly: Math.min(1, s.fly + dt / 0.7) }
    if (s.fly >= 1 && s.to && (n.rest = (s.rest ?? 0) + dt) > 0.9) n = { ...n, from: s.to, to: 0, fly: 0, rest: 0 } // back to the centre
    if (s.play && (n.since = s.since + dt) > 0.6) n = { ...minuteOn(n), since: 0 }
    return n
  },
  view(s) {
    const key = s.tab === 'key', per = period(s.minute), over = per === 'finished'
    const text = key ? `F6 pressed ${s.count} times` : `${s.home} - ${s.away}  ${over ? per : `${s.minute}'`}`
    return {
      hint: key ? 'Press F6 a few times, then reload the script.' : 'Score a goal, or let the clock run.',
      buttons: key
        ? [{ act: 'f6', text: 'F6', key: true }, { act: 'reload', text: 'Reload the script' }, { act: 'f1', text: 'Space', key: true, pressed: s.open }]
        : [...(over ? [{ act: 'again', text: 'Play again', main: true }] : [{ act: 'goal', arg: 'home', text: 'Goal for home', main: true }, { act: 'goal', arg: 'away', text: 'Goal for away' }, { act: 'minute', text: 'Next minute' }, { act: 'play', text: s.play ? 'Stop the clock' : 'Run the clock', motion: true }]), { act: 'f1', text: 'Space', key: true, pressed: s.open }],
      marks: s.open ? [{ x: 2, y: 10, kind: 'panel', text: `<b>my-mod</b>${text}` }] : [],
      result: key ? (s.note ? `The new version starts fresh, and <code>ctx.store</code> gives it the ${s.stored} back.` : s.count ? `The key called the script. It kept the ${s.count} in <code>ctx.store</code>.` : 'Waiting for F6. The game receives the key too.')
        : `The script got <code>{ home = ${s.home}, away = ${s.away}, period = "${per}"${over ? '' : `, minute = ${s.minute}`} }</code>`,
      code: [{ file: 'sea/mods/my-mod/main.luau', lang: 'luau', code: key
        ? 'return {\n    init = function(ctx)\n        local count = ctx.store.get("count") or 0\n        local function show()\n            ctx.overlay.text(`F6 pressed {count} times`)\n        end\n        ctx.key("F6", function()\n            count += 1\n            ctx.store.set("count", count)\n            show()\n        end)\n        show()\n    end,\n}'
        : "return {\n    init = function(ctx)\n        ctx.on(\"score\", function(s)\n            if s.period == nil then\n                ctx.overlay.text(nil)\n                return\n            end\n            local clock = if s.minute then `{s.minute}'` else s.period\n            ctx.overlay.text(`{s.home} - {s.away}  {clock}`)\n        end)\n    end,\n}" }],
      log: s.note ? '[my-mod] script reloaded' : '',
    }
  },
  inks: () => [INK.foam, INK.teal, INK.buoy],
  paint(g, s, t, w, h) { // the pitch from above
    const m = 10, W = w - 2 * m, H = h - 2 * m, x = (u) => m + W * (u + 1) / 2, y = (v) => m + H * v, c = Math.min(H * 0.2, W * 0.13)
    for (let i = 0; i < 10; i++) { g.fillStyle = plate(1, i % 2 ? 0.62 : 0.4); g.fillRect(m + W * i / 10, m, W / 10 + 1, H) }
    g.strokeStyle = plate(0, 0.95); g.lineWidth = 3.5; g.strokeRect(m, m, W, H); g.beginPath(); g.moveTo(w / 2, m); g.lineTo(w / 2, h - m); g.stroke(); g.beginPath(); g.arc(w / 2, h / 2, c, 0, 7); g.stroke()
    for (const d of [-1, 1]) { const b = W * 0.14; g.strokeRect(d < 0 ? m : w - m - b, y(0.22), b, H * 0.56); g.strokeRect(d < 0 ? m : w - m - b * 0.4, y(0.36), b * 0.4, H * 0.28) }
    const at = this.where(s, t), drift = (i) => [0.05 * Math.sin(t * 0.5 + i * 1.7), 0.035 * Math.cos(t * 0.43 + i * 2.3)]
    const SPOTS = [[-0.94, 0.5], [-0.62, 0.2], [-0.66, 0.5], [-0.62, 0.8], [-0.3, 0.32], [-0.32, 0.7], [-0.12, 0.5]]
    for (const side of [-1, 1]) SPOTS.forEach(([u, v], i) => { const [a, b] = i ? drift(i + side) : [0, 0.03 * Math.sin(t)]; const px = x(-side * u * -1 * 1 + a + (i ? at[0] * 0.14 : 0)), py = y(v + b + (i ? (at[1] - 0.5) * 0.15 : 0)); g.fillStyle = plate(1, 0.05); g.beginPath(); g.arc(px, py, 10, 0, 7); g.fill(); g.fillStyle = side < 0 ? plate(0, 1) : plate(2, 1); g.beginPath(); g.arc(px, py, 7, 0, 7); g.fill() })
  },
  where(s, t) { const k = ease(s.fly), idle = s.to ? 0 : 1; return [mix(s.from * 1.0, s.to * 1.0, k) + idle * 0.12 * Math.sin(t * 0.6) * k, 0.5 + 0.1 * Math.sin(k * Math.PI) + idle * 0.12 * Math.sin(t * 0.83) * k] },
  over(ctx, s, t, w, h) { const [u, v] = this.where(s, t); drawBall(ctx, 10 + (w - 20) * (u * 0.985 + 1) / 2, 10 + (h - 20) * v, 10, t + u * 6) },
}
