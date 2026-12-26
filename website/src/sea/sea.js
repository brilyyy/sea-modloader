// The water and the floating ball as plain numbers: no three.js, no DOM. One unit is the ball's diameter, y is up, z is towards the viewer.
// dir in degrees (0 = towards the viewer), wavelength and height in balls
export const WAVES = [
  { dir: 12, length: 19, height: 0.05 },
  { dir: -28, length: 11, height: 0.034 },
  { dir: 41, length: 6.1, height: 0.019 },
  { dir: -63, length: 3.4, height: 0.01 },
  { dir: 20, length: 1.9, height: 0.005 },
]
export const G = 3.4, SPEED = 0.6, RIPPLES = 8, STEP = 1 / 120
export const waveData = WAVES.map(({ dir, length, height }) => {
  const k = (2 * Math.PI) / length, a = (dir * Math.PI) / 180
  return [Math.sin(a) * k, Math.cos(a) * k, height, Math.sqrt(G * k) * SPEED]
})

export function createSea({ home = [0, 0], range = [2, 0.4], flat = false } = {}) {
  const ripples = Array.from({ length: RIPPLES }, () => [0, 0, -99, 0]) // x, z, start, strength
  let next = 0, time = 0, rest = 0, lastRipple = 0
  const height = (x, z, t = time) => {
    let h = 0
    if (!flat) for (let i = 0; i < waveData.length; i++) { const w = waveData[i]; h += w[2] * Math.sin(w[0] * x + w[1] * z - w[3] * t + i * 1.7) }
    for (const [rx, rz, t0, a] of ripples) { const age = t - t0; if (a && age >= 0 && age < 5) { const r = Math.hypot(x - rx, z - rz), s = r - 1.5 * age; h += (a * Math.exp(-age * 0.9 - s * s * 5) * Math.cos(6 * s)) / (1 + r * 0.5) } }
    return h
  }
  const ripple = (x, z, a) => { ripples[next] = [x, z, time, Math.max(-0.16, Math.min(0.16, a))]; next = (next + 1) % RIPPLES }

  // 26 points on the ball: each one is pushed up while it is under water, and dragged along by the water
  const N = 26, R = 0.5, FLOAT = 0.42 // share of the height that is under water at rest
  const points = Array.from({ length: N }, (_, i) => { const y = 1 - (2 * i + 1) / N, r = Math.sqrt(1 - y * y), a = i * 2.39996; return [Math.cos(a) * r * R, y * R, Math.sin(a) * r * R] })
  const b = { p: [home[0], (0.5 - FLOAT) * 1, home[1]], v: [0, 0, 0], w: [0, 0, 0], q: [0, 0, 0, 1] }, prev = { p: [...b.p], q: [...b.q] }
  let pull = 1
  function step() {
    const f = [0, -G, 0], tq = [0, 0, 0], e = 0.05
    let wet = 0
    for (const r of points) { // a sphere looks the same from every side, so the points need no turning
      const x = b.p[0] + r[0], y = b.p[1] + r[1], z = b.p[2] + r[2], h = height(x, z), under = Math.min(1, Math.max(0, (h - y) / 0.06 + 0.5))
      if (!under) continue
      wet += under / N
      const up = (G / FLOAT / N) * under, sx = (height(x + e, z) - h) / e, sz = (height(x, z + e) - h) / e, vy = (h - height(x, z, time - 0.02)) / 0.02
      const u = [b.v[0] + b.w[1] * r[2] - b.w[2] * r[1], b.v[1] + b.w[2] * r[0] - b.w[0] * r[2], b.v[2] + b.w[0] * r[1] - b.w[1] * r[0]]
      const c = (2.6 / N) * under, F = [-up * sx - c * u[0], up - c * 1.6 * (u[1] - vy), -up * sz - c * u[2]]
      for (let i = 0; i < 3; i++) f[i] += F[i]
      tq[0] += r[1] * F[2] - r[2] * F[1]; tq[1] += r[2] * F[0] - r[0] * F[2]; tq[2] += r[0] * F[1] - r[1] * F[0]
    }
    for (const [i, j] of [[0, 0], [2, 1]]) { // soft pull home, firm at the edge of its range
      const d = b.p[i] - home[j], over = Math.max(0, Math.abs(d) - range[j]) * Math.sign(d)
      f[i] -= 0.22 * pull * d + 14 * over + (over ? 2.5 * b.v[i] : 0)
    }
    for (let i = 0; i < 3; i++) { b.v[i] = Math.max(-5, Math.min(5, (b.v[i] + f[i] * STEP) * 0.9995)); b.p[i] += b.v[i] * STEP; b.w[i] = Math.max(-9, Math.min(9, (b.w[i] + (tq[i] / 0.1) * STEP) * 0.9985)) } // 0.1 = 2/5 m r²
    for (const [i, j] of [[0, 0], [2, 1]]) { const d = b.p[i] - home[j], m = range[j] * 1.25; if (Math.abs(d) > m) { b.p[i] = home[j] + Math.sign(d) * m; b.v[i] *= -0.3 } }
    if (b.p[1] > 1.1) { b.p[1] = 1.1; b.v[1] = Math.min(0, b.v[1]) }
    const [x, y, z, w] = b.q, [a, c, d] = b.w, s = STEP / 2, q = [x + s * (a * w + c * z - d * y), y + s * (c * w + d * x - a * z), z + s * (d * w + a * y - c * x), w - s * (a * x + c * y + d * z)], l = Math.hypot(...q)
    b.q = q.map((k) => k / l)
    time += STEP
    const fuss = Math.hypot(b.v[0], b.v[2]) * 0.05 + Math.abs(b.v[1]) * 0.09 // the water answers the ball
    if (wet > 0.05 && fuss > 0.03 && time - lastRipple > 0.32) { ripple(b.p[0], b.p[2], fuss * -Math.sign(b.v[1] || 1)); lastRipple = time }
  }
  return {
    ball: b, height, ripple, ripples,
    get time() { return time },
    set time(t) { time = t },
    setHome(h, r, p = 1) { home = h; range = r; pull = p },
    push(x, y, z) { b.v[0] += x; b.v[1] += y; b.v[2] += z; b.w[2] -= x * 1.2; b.w[0] += z * 1.2 },
    step,
    /** advance by real seconds in fixed steps; returns the pose between the last two steps */
    advance(dt) {
      rest += Math.min(dt, 0.1)
      while (rest >= STEP) { prev.p = [...b.p]; prev.q = [...b.q]; step(); rest -= STEP }
      const k = rest / STEP; return { p: b.p.map((v, i) => prev.p[i] + (v - prev.p[i]) * k), q: b.q, t: time + rest - STEP }
    },
  }
}
