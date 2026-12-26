// Pictures made of water lines. A demo paints a small hidden canvas in which red, green and blue are three plates;
// here each plate becomes rows of gentle swell whose thickness is the plate's brightness.
export const INK = { foam: '#F4F7F8', teal: '#3FB6B2', buoy: '#FFC94D', coral: '#E8735A', grey: '#8FA8B3', reef: '#137A8C', night: '#0C2A3A' }
const swell = (x, y, t) => 1.1 * Math.sin(x * 0.013 + y * 0.045 + t * 0.7) + 0.5 * Math.sin(x * 0.034 - y * 0.021 + t * 1.1)
const SCALE = 0.5, STEP = 2 // the hidden canvas has half the size

/** plate(0..2, 0..1): a colour to paint the hidden canvas with. It covers what the other plates have there. */
export const plate = (i, v) => { const k = Math.round(Math.max(0, Math.min(1, v)) * 255); return `rgb(${i === 0 ? k : 0},${i === 1 ? k : 0},${i === 2 ? k : 0})` }

export function createEngraver() {
  const hidden = document.createElement('canvas'), g = hidden.getContext('2d', { willReadFrequently: true })
  return (ctx, w, h, inks, t, paint, pitch = 4) => {
    const sw = Math.ceil(w * SCALE), sh = Math.ceil(h * SCALE)
    if (hidden.width !== sw || hidden.height !== sh) { hidden.width = sw; hidden.height = sh }
    g.setTransform(1, 0, 0, 1, 0, 0); g.fillStyle = '#000'; g.fillRect(0, 0, sw, sh); g.setTransform(SCALE, 0, 0, SCALE, 0, 0)
    g.save(); paint(g); g.restore()
    const data = g.getImageData(0, 0, sw, sh).data
    for (let p = 0; p < 3; p++) {
      ctx.fillStyle = inks[p]; ctx.beginPath()
      for (let y0 = pitch / 2; y0 < h; y0 += pitch) {
        let pts = []
        const a = Math.min(sh - 1, (y0 - pitch / 4) * SCALE | 0) * sw * 4, b = Math.min(sh - 1, (y0 + pitch / 4) * SCALE | 0) * sw * 4 // read on the straight row and draw on the swell: edges stay whole and move with the water
        const close = () => { // one stroke: along its upper edge, back along its lower edge
          if (pts.length > 1) { ctx.moveTo(pts[0][0], pts[0][1] - pts[0][2]); for (const [x, y, r] of pts) ctx.lineTo(x, y - r); for (let i = pts.length - 1; i >= 0; i--) ctx.lineTo(pts[i][0], pts[i][1] + pts[i][2]) }
          pts = []
        }
        for (let x = 0; x <= w; x += STEP) {
          const y = y0 + swell(x, y0, t), sx = Math.min(sw - 1, x * SCALE | 0), r = (data[a + sx * 4 + p] + data[b + sx * 4 + p]) / 510 * pitch * 0.48
          if (r > 0.16) pts.push([x, y, r]); else if (pts.length) close()
        }
        close()
      }
      ctx.fill()
    }
  }
}

/** The ball of the logo: the only solid thing in a picture. */
export function drawBall(ctx, x, y, r, turn = 0) {
  ctx.save(); ctx.translate(x, y); ctx.rotate(turn)
  ctx.beginPath(); ctx.arc(0, 0, r, 0, 7); ctx.fillStyle = INK.foam; ctx.fill(); ctx.lineWidth = Math.max(1, r * 0.1); ctx.strokeStyle = INK.night; ctx.stroke(); ctx.clip()
  ctx.fillStyle = INK.night
  const five = (cx, cy, s, a) => { ctx.beginPath(); for (let i = 0; i < 5; i++) ctx.lineTo(cx + s * Math.sin(a + i * 1.2566), cy - s * Math.cos(a + i * 1.2566)); ctx.closePath(); ctx.fill() }
  five(0, 0, r * 0.36, 0)
  for (let i = 0; i < 5; i++) { const a = i * 1.2566, s = Math.sin(a), c = -Math.cos(a); five(s * r * 0.92, c * r * 0.92, r * 0.34, a + Math.PI); ctx.beginPath(); ctx.moveTo(s * r * 0.3, c * r * 0.3); ctx.lineTo(s * r * 0.7, c * r * 0.7); ctx.lineWidth = r * 0.07; ctx.stroke() }
  ctx.restore()
}
export const mix = (a, b, k) => a + (b - a) * k
export const ease = (k) => { k = Math.max(0, Math.min(1, k)); return k * k * (3 - 2 * k) }
