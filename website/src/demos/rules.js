// Match conditions set by a script, on a drawn stadium.
import { plate, INK, mix } from './engrave.js'
const TIME = ['day', 'night'], WEATHER = ['fine', 'cloudy', 'rain', 'snow'], TRY = ['rain', 'hail', 'snow'], FACTOR = [0.7, 1, 1.4, 2], FOV = [0.8, 0.9, 1, 1.2]
const next = (list, v) => list[(list.indexOf(v) + 1) % list.length]
const GAME = { time: 'day', weather: 'fine' } // what the game chose itself in this drawing
const first = { rules: { home: 101, time: 'night', weather: 'snow' }, camera: { distance: 1.4, fov: 0.9 }, mistake: { home: 101, time: 'day', weather: 'rain' } }
const fresh = (tab) => ({ tab, draft: { ...first[tab], ...(tab === 'mistake' && { weather: 'hail' }) }, live: { ...first[tab] }, home: 101, far: false, log: '', show: null, clock: 0 })
/** The conditions of the match at Kick Off. */
export const conditions = (s) => s.tab === 'camera' || s.live.home !== s.home ? GAME : { time: s.live.time, weather: s.live.weather }
const target = (s) => { const c = conditions(s), cam = s.tab === 'camera' && s.far ? s.live : { distance: 1, fov: 1 }; return { night: +(c.time === 'night'), cloud: c.weather === 'fine' ? 0 : 1, rain: +(c.weather === 'rain'), snow: +(c.weather === 'snow'), zoom: 1 / (cam.distance * cam.fov) } }
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b)

export default {
  id: 'rules', height: 260, title: 'Change a match with one line', stretch: 125, size: 23, stop: 'Scripts',
  text: 'This line sets the time and weather for one team\'s home matches. Edit it, save, and it counts <b>from the next Kick Off</b>.',
  link: ['Game rules', '/docs/scripting/game-rules'],
  tabs: [['rules', 'Weather and time'], ['camera', 'Camera'], ['mistake', 'A mistake']],
  initial: () => { const s = fresh('rules'); return { ...s, show: target(s) } },
  act(s, act, arg) {
    if (act === 'tab') { const n = fresh(arg); return { ...n, show: target(n) } }
    if (act === 'home') return { ...s, home: Number(arg) }
    if (act === 'f6') return { ...s, far: !s.far }
    if (act === 'save') return s.draft.weather === 'hail' ? { ...s, log: 'failed' } : { ...s, live: { ...s.draft }, far: false, log: 'reloaded' }
    if (act === 'set') { const d = s.draft, list = { home: [101, 102], time: TIME, weather: s.tab === 'mistake' ? TRY : WEATHER, distance: FACTOR, fov: FOV }[arg]; return { ...s, draft: { ...d, [arg]: next(list, d[arg]) }, log: '' } }
    return s
  },
  tick(s, dt) {
    const goal = target(s), show = { ...s.show }
    for (const k in goal) show[k] = Math.abs(goal[k] - show[k]) < 0.004 ? goal[k] : mix(show[k], goal[k], 1 - Math.exp(-dt * 5))
    return { ...s, show, clock: s.clock + dt }
  },
  view(s) {
    const d = s.draft, dirty = !same(s.draft, s.live), c = conditions(s), match = s.live.home === s.home, cam = s.tab === 'camera'
    const code = cam // short lines: every value is visible on a phone without scrolling the code
      ? `return {\n  init = function(ctx)\n    local far = false\n    ctx.key("F6", function()\n      far = not far\n      ctx.game.camera(if far then {\n        distance = ‹set:distance|${d.distance}›,\n        fov = ‹set:fov|${d.fov}›,\n      } else nil)\n    end)\n  end,\n}`
      : `return {\n  init = function(ctx)\n    ctx.game.rule(\n      { home = ‹set:home|${d.home}› },\n      {\n        time = ‹set:time|"${d.time}"›,\n        weather = ‹set:weather|"${d.weather}"›,\n      }\n    )\n  end,\n}`
    const state = `${c.time === 'night' ? 'Night' : 'Day'}, ${{ fine: 'fine', cloudy: 'cloudy and dry', rain: 'rain', snow: 'snow' }[c.weather]}.`
    const result = s.log === 'failed' ? "Sea can't load this version, so the old one keeps running. It tries again when you save the file."
      : cam ? (s.far ? `The camera has ${s.live.distance} times the distance and ${s.live.fov} times the field of view.` : "The game's own camera. Press F6.")
      : `${state} ${match ? `Team ${s.home} is at home, so the rule counts.` : `The rule is for team ${s.live.home}, so the game's own conditions stay.`}`
    return {
      hint: { rules: 'Click a value in the code, then save.', camera: 'Press F6, then change a number and save.', mistake: 'FL_2027 has no "hail". Save it and see what Sea does.' }[s.tab],
      buttons: [{ act: 'save', text: 'Save', main: true, note: dirty ? 'not saved' : '' }, ...(cam ? [{ act: 'f6', text: 'F6', pressed: s.far, key: true }] : [{ act: 'home', arg: '101', text: 'Team 101 at home', pressed: s.home === 101 }, { act: 'home', arg: '102', text: 'Team 102 at home', pressed: s.home === 102 }])],
      note: cam ? 'Free kicks, corners, penalties and cutscenes keep their own cameras.' : '',
      marks: [], result, code: [{ file: 'sea/mods/my-mod/main.luau', lang: 'luau', code }],
      log: s.log === 'failed' ? '[my-mod] script reload failed: …' : s.log ? '[my-mod] script reloaded' : '',
    }
  },
  inks: () => [INK.foam, INK.teal, INK.buoy],
  // Four pictures that differ in their large areas. Day: bright sky, yellow sun. Night: empty sky, moon, yellow lamps. Rain: long strokes
  // on a darker pitch. Snow: a white pitch whose lines are left out of the drawing, and flakes only above it.
  paint(g, s, t, w, h) {
    const { night, cloud, rain, snow, zoom } = s.show, scale = Math.max(0.6, Math.min(w / 704, h / 285)), cx = w / 2, mid = h * 0.5
    const sky = g.createLinearGradient(0, 0, 0, mid); sky.addColorStop(0, plate(1, mix(0.3, 0.02, night))); sky.addColorStop(1, plate(1, mix(0.62, 0.09, night))); g.fillStyle = sky; g.fillRect(0, 0, w, h)
    g.save(); g.translate(cx, mid); g.scale(scale, scale); const far = mix(1, zoom, 0.35); g.scale(far, far); g.translate(0, -150)
    if (cloud < 0.97) { g.fillStyle = night > 0.5 ? plate(0, 1 - cloud) : plate(2, 1 - cloud); g.beginPath(); g.arc(-150, 44, mix(24, 18, night), 0, 7); g.fill(); if (night > 0.5) { g.fillStyle = plate(1, 0.03); g.beginPath(); g.arc(-141, 39, 16, 0, 7); g.fill() } }
    if (cloud > 0.03) for (const [x, y, r] of [[-190, 38, 34], [-140, 30, 44], [-88, 42, 30], [70, 44, 28], [118, 32, 42], [170, 42, 32]]) { g.fillStyle = plate(0, cloud * mix(0.7, 0.3, night)); g.beginPath(); g.ellipse(x + 10 * Math.sin(t * 0.12 + y), y, r * 1.4, r * 0.55, 0, 0, 7); g.fill() }
    g.fillStyle = plate(1, mix(0.5, 0.3, night)); g.beginPath(); g.moveTo(-620, 160); g.lineTo(-500, 98); g.lineTo(500, 98); g.lineTo(620, 160); g.fill() // the far stand
    for (let r = 0; r < 4; r++) for (let i = -46; i <= 46; i++) { const f = Math.abs(Math.sin(i * 12.9 + r * 78.2) * 43758.5 % 1); if (f < 0.4) continue; g.fillStyle = plate(0, mix(0.6, 0.35, night) * f + 0.1); g.fillRect(i * 10 - 3, 107 + r * 12, 6, 7) }
    g.fillStyle = plate(0, mix(0.65, 1, snow)); g.fillRect(-510, 97 - mix(8, 13, snow), 1020, mix(8, 13, snow)) // the roof, with snow on it
    const lamp = Math.min(270, w / scale / 2 - 45)
    for (const x of [-lamp, lamp]) { g.fillStyle = plate(0, 0.8); g.fillRect(x - 2.5, 34, 5, 56); if (night > 0.02) { const l = g.createRadialGradient(x, 28, 6, x, 28, 62); l.addColorStop(0, `rgba(0,0,255,${0.6 * night})`); l.addColorStop(1, 'rgba(0,0,255,0)'); g.globalCompositeOperation = 'lighter'; g.fillStyle = l; g.fillRect(x - 62, -34, 124, 124); g.globalCompositeOperation = 'source-over' } g.fillStyle = night > 0.5 ? plate(2, 1) : plate(0, 0.45); g.fillRect(x - 24, 18, 48, 17) }
    g.restore()
    g.save(); g.translate(cx, mid); g.scale(scale * zoom, scale * mix(1, zoom, 0.8)) // the pitch, seen from the other stand
    const P = (u, v) => { const k = 1 / (1.62 - v * 0.95); return [u * 330 * k, 4 + (k - 0.617) * 160] } // u -1..1 along, v 0 far .. 1 near
    const quad = (u0, v0, u1, v1) => { g.beginPath(); for (const [u, v] of [[u0, v0], [u1, v0], [u1, v1], [u0, v1]]) g.lineTo(...P(u, v)); g.closePath(); g.fill() }
    const white = snow > 0.5, dim = mix(1, 0.72, Math.max(night * 0.9, rain))
    g.fillStyle = white ? plate(0, 0.42) : plate(1, 0.3 * dim); quad(-2.4, -0.12, 2.4, 1.5)
    for (let i = 0; i < 10; i++) { g.fillStyle = white ? plate(0, mix(0.86, 0.8, night)) : plate(1, (i % 2 ? 0.95 : 0.68) * dim); quad(-1 + i / 5, 0, -1 + (i + 1) / 5 + 0.004, 1) }
    g.strokeStyle = white ? plate(0, 0) : plate(0, 1); g.lineWidth = white ? 5 : 4
    const path = (pts) => { g.beginPath(); for (const [u, v] of pts) g.lineTo(...P(u, v)); g.stroke() }
    path([[-1, 0], [1, 0], [1, 1], [-1, 1], [-1, 0]]); path([[0, 0], [0, 1]]); path(Array.from({ length: 33 }, (_, i) => [0.17 * Math.cos(i / 5.09), 0.5 + 0.2 * Math.sin(i / 5.09)]))
    for (const d of [-1, 1]) path([[d, 0.2], [d * 0.7, 0.2], [d * 0.7, 0.8], [d, 0.8]])
    for (let i = 0; i < 8; i++) { const [x, y] = P(-0.8 + i * 0.23 + 0.03 * Math.sin(t * 0.5 + i), 0.25 + 0.5 * Math.abs(Math.sin(i * 7))); g.fillStyle = plate(0, 0); g.fillRect(x - 7, y - 32, 14, 34); g.fillStyle = i % 2 ? plate(2, 1) : white ? plate(1, 1) : plate(0, 1); g.fillRect(x - 4.5, y - 20, 9, 20); g.beginPath(); g.arc(x, y - 25, 4.6, 0, 7); g.fill() }
    g.restore()
    const rnd = (i, k) => Math.abs(Math.sin(i * k) * 4375.5) % 1; g.lineCap = 'round'
    if (rain > 0.05) { g.strokeStyle = plate(0, 1); g.lineWidth = 3.4; for (let i = 0; i < w / 11 * rain; i++) { const y = ((rnd(i, 47.3) + t * 1.4) % 1) * (h + 60) - 50, x = rnd(i, 91.7) * (w + 30) - y * 0.16; g.beginPath(); g.moveTo(x, y); g.lineTo(x - 7, y + 40); g.stroke() } }
    if (snow > 0.05) { g.fillStyle = plate(0, 1); for (let i = 0; i < w / 13 * snow; i++) { const y = ((rnd(i, 47.3) + t * 0.07) % 1) * (mid - 8), x = (rnd(i, 91.7) * w + 10 * Math.sin(t * 0.6 + i)) % w; g.beginPath(); g.arc(x, y, 4 + (i % 2), 0, 7); g.fill() } }
  },
}
