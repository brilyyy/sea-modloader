// The loop a coding agent works in, from starter/sea/AGENTS.md: save, Sea reloads, sea.log answers. A drawing, not a live agent.
import { plate, INK, drawBall } from './engrave.js'
const DONE = 1.4 // seconds from a save to the log line
const fresh = () => ({ tab: 'loop', step: 0, t: DONE })
const done = (s) => s.t >= DONE

export default {
  id: 'agent', height: 210, title: 'Tell your agent what you want', stretch: 77, size: 30, stop: 'Build',
  text: '', link: ['Scripting', '/docs/scripting'],
  tabs: [['loop', 'The loop']],
  initial: fresh,
  act: (s, act) => (act !== 'save' || !done(s) ? s : s.step === 2 ? fresh() : { ...s, step: s.step + 1, t: 0 }),
  tick: (s, dt) => ({ ...s, t: Math.min(DONE, s.t + dt) }),
  view(s) {
    const ok = s.step === 2 && done(s), failed = s.step === 1 && done(s)
    return {
      hint: "Save the agent's first try, then its fix.",
      buttons: [{ act: 'save', text: ['Save the first try', 'Save the fix', 'Start again'][s.step], main: true }],
      marks: [
        { x: 2, y: 6, w: 26, text: 'main.luau', kind: 'under' },
        { x: 37, y: 6, w: 26, text: 'Sea', kind: 'under' },
        { x: 72, y: 6, w: 26, text: 'The game', kind: 'under' },
        ...(ok ? [{ x: 75, y: 82, w: 20, text: '<b>1 - 0</b>', kind: 'under' }] : []),
      ],
      result: !done(s) ? 'Sea is reloading.' : failed ? 'The script has a mistake. Sea keeps the old version running and writes the reason to <code>sea.log</code>, where your agent can read it.' : ok ? 'It runs. Press F1 in the game to see the score.' : 'The agent has written <code>main.luau</code>. Nothing is saved yet.',
      log: failed ? '[my-mod] script reload failed: …' : ok ? '[my-mod] script reloaded' : '',
      code: [],
    }
  },
  inks: () => [INK.foam, INK.teal, INK.buoy],
  paint(g, s, t, w) {
    const box = (x, y, bw, bh, ink) => { g.strokeStyle = ink; g.lineWidth = 8; g.strokeRect(x * w, y, bw * w, bh) }
    box(0.04, 40, 0.22, 140, plate(0, 1))
    g.fillStyle = plate(1, 0.9)
    // the agent writes: the lines grow while a save is on its way
    const written = s.step ? Math.min(1, s.t / 0.5) : 1
    for (let i = 0; i < 6; i++) g.fillRect(0.07 * w, 56 + i * 19, (0.09 + 0.07 * Math.abs(Math.sin(i * 7))) * w * Math.min(1, Math.max(0, written * 6 - i)), 9)
    if (s.step === 1) { g.fillStyle = plate(2, 1); g.fillRect(0.07 * w, 56 + 3 * 19, 0.12 * w, 9) }
    box(0.74, 56, 0.22, 100, plate(0, 1))
    g.fillStyle = plate(1, 0.4); g.fillRect(0.75 * w, 64, 0.2 * w, 84)
    if (s.step === 2 && done(s)) { g.fillStyle = plate(2, 1); g.fillRect(0.78 * w, 76, 0.14 * w, 36) }
    for (const [a, b] of [[0.28, 0.42], [0.58, 0.72]]) {
      g.fillStyle = plate(1, 0.8)
      for (let i = 0; i < 4; i++) g.fillRect((a + ((i / 4 + t * 0.2) % 1) * (b - a)) * w, 106, 0.02 * w, 8)
    }
    if (!done(s)) { g.fillStyle = plate(2, 1); const k = s.t / DONE; g.beginPath(); g.arc((0.28 + 0.44 * k) * w, 110, 11, 0, 7); g.fill() }
  },
  over(ctx, s, t, w) { drawBall(ctx, w / 2, 110, 26, s.step && !done(s) ? s.t * 5 : 0) },
}
