// Native plugins: switched on by name in sea.toml, read at the start of the game.
import { plate, drawBall, INK, mix, ease } from './engrave.js'
const LIST = ['native', 'plain', 'none']
const STEPS = ['Logos', 'Licences', 'Movie', 'Title', 'Menu']
const fresh = () => { const set = { mods: 'native', title: true }; return { tab: 'intro', draft: set, live: { ...set }, at: 4, clock: 0 } }
/** Which screens the game shows before its menu. */
export const screens = ({ mods, title }) => (mods === 'native' ? (title ? [4] : [3, 4]) : [0, 1, 2, 3, 4])
export default {
  id: 'plugins', beside: true, height: 250, title: 'Go deeper with Rust', stretch: 82, size: 29, stop: 'Plugins',
  text: "A plugin is a DLL for what scripts can't reach. It has <b>full access to your computer</b>, so Sea runs it only when you write <code>native:</code> before its name.",
  link: ['Native plugins', '/docs/plugins'],
  tabs: [['intro', 'skip-intro']],
  initial: fresh,
  act(s, act) {
    if (act === 'mods') return { ...s, draft: { ...s.draft, mods: LIST[(LIST.indexOf(s.draft.mods) + 1) % LIST.length] } }
    if (act === 'title') return { ...s, draft: { ...s.draft, title: !s.draft.title } }
    if (act === 'start') return { ...s, live: { ...s.draft }, at: 0 }
    return s
  },
  tick: (s, dt) => ({ ...s, clock: s.clock + dt, at: Math.min(4, s.at + dt * 1.6) }),
  view(s) {
    const d = s.draft, l = s.live, dirty = JSON.stringify(d) !== JSON.stringify(l), shown = screens(l)
    const mods = { none: '', plain: '"skip-intro"', native: '"native:skip-intro"' }[d.mods]
    const result = l.mods === 'none' ? 'The mod is not in the list. The game is as it always was.' : l.mods === 'plain' ? 'Without <code>native:</code> the mod is on, but its <code>plugin.dll</code> does not run.'
      : l.title ? 'No logos, licence screens or movie, and the title screen passes by itself.' : 'The title screen stays, and you press the button yourself.'
    return {
      hint: 'Click a value, then restart the game.',
      buttons: [{ act: 'start', text: 'Restart the game', main: true, note: dirty ? 'needs a restart' : '' }],
      marks: STEPS.map((text, i) => ({ x: i * 20, y: 206, w: 19, kind: 'under', text, dim: !shown.includes(i) })),
      result, code: [{ file: 'sea/sea.toml', lang: 'toml', code: `[sea]\nmods = [‹mods|${mods}›]` }, { file: 'sea/mods/skip-intro/config.toml', lang: 'toml', code: `title = ‹title|${d.title}›` }],
    }
  },
  inks: () => [INK.foam, INK.teal, INK.teal],
  paint(g, s, t, w) {
    const shown = screens(s.live), cw = w * 0.2
    STEPS.forEach((_, i) => {
      const on = shown.includes(i), x = i * cw, W = cw * 0.92, y = 60, H = 134, v = on ? 1 : 0.22
      g.fillStyle = plate(1, 0.42 * v); g.fillRect(x, y, W, H); g.fillStyle = plate(0, v)
      if (i === 0) { g.beginPath(); g.arc(x + W / 2, y + H / 2, W * 0.2, 0, 7); g.fill() }
      if (i === 1) for (let r = 0; r < 6; r++) g.fillRect(x + W * 0.14, y + 24 + r * 15, W * (r % 3 === 2 ? 0.4 : 0.72), 6)
      if (i === 2) { g.beginPath(); g.moveTo(x + W * 0.36, y + H * 0.32); g.lineTo(x + W * 0.7, y + H / 2); g.lineTo(x + W * 0.36, y + H * 0.68); g.fill() }
      if (i === 3) { g.fillRect(x + W * 0.18, y + 34, W * 0.64, 22); g.fillStyle = plate(0, v * 0.6); g.fillRect(x + W * 0.34, y + 92, W * 0.32, 8) }
      if (i === 4) for (let r = 0; r < 4; r++) { g.fillStyle = plate(r ? 0 : 2, r ? 0.55 * v : v); g.fillRect(x + W * 0.12, y + 18 + r * 27, W * 0.76, 18) }
    })
  },
  over(ctx, s, t, w) {
    const shown = screens(s.live), p = Math.min(1, s.at / 4) * (shown.length - 1), i = Math.min(shown.length - 1, Math.floor(p)), a = shown[i], b = shown[Math.min(shown.length - 1, i + 1)], u = shown.length === 1 ? mix(0, 4, ease(s.at / 2.2)) : mix(a, b, ease(p - i)); const hop = shown.length === 1 ? Math.sin(Math.PI * ease(s.at / 2.2)) * 26 : Math.sin(Math.PI * ease(p - i)) * 16; drawBall(ctx, (u + 0.46) * w * 0.2, 42 - hop, 13, u * 2.4)
  },
}
