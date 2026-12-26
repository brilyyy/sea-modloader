// What the water looks like at a depth: 0 just under the surface, 1 on the floor. Every part blends into the next.
const smooth = (a, b, x) => { const k = Math.min(1, Math.max(0, (x - a) / (b - a))); return k * k * (3 - 2 * k) }

export function lookAt(depth) {
  const d = Math.min(1, Math.max(0, depth))
  return {
    caustic: 1 - smooth(0.08, 0.36, d),
    shaft: 1 - smooth(0.2, 0.62, d),
    shaftLength: 0.45 + 0.55 * smooth(0.05, 0.45, d), // of the screen
    shaftWidth: 1 - 0.6 * smooth(0.05, 0.5, d),
    dust: smooth(0.12, 0.34, d) * (1 - smooth(0.55, 0.75, d)),
    bubble: smooth(0.2, 0.36, d) * (1 - smooth(0.55, 0.68, d)),
    snow: smooth(0.52, 0.72, d),
    glow: smooth(0.58, 0.76, d) * (1 - smooth(0.9, 1, d)),
    floor: smooth(0.86, 1, d),
  }
}
