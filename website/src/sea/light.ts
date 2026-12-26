// Light on the water at the top of a page. It moves for a few seconds after a page opens and while the pointer is over it, then settles.
const FRAGMENT = `precision mediump float;
uniform vec2 uSize; uniform float uTime, uDepth;
void main(){
  vec2 p = vec2(gl_FragCoord.x, uSize.y - gl_FragCoord.y);
  vec2 q = p + 26. * vec2(sin(p.y / 71. + uTime * .5), cos(p.x / 83. - uTime * .4));
  float a = sin(q.x / 31. + uTime * .31) + sin((q.x * .5 + q.y * .87) / 29. - uTime * .27) + sin((q.x * -.5 + q.y * .87) / 37. + uTime * .23);
  float net = pow(1. - min(1., abs(a) * .8), 3.);
  float k = net * mix(.12, .07, uDepth) * smoothstep(0., .45, p.x / uSize.x) * (1. - smoothstep(.25, 1., p.y / uSize.y));
  gl_FragColor = vec4(vec3(.75, .93, .92) * k, k);
}`
const LASTS = 4500 // ms; under the 5 s after which moving things need a pause button

export function mountLight(canvas: HTMLCanvasElement) {
  const gl = canvas.getContext('webgl', { antialias: false, depth: false })
  if (!gl) return
  const program = gl.createProgram()
  for (const [type, source] of [[gl.VERTEX_SHADER, 'attribute vec2 p; void main(){ gl_Position = vec4(p, 0., 1.); }'], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
    const shader = gl.createShader(type)!
    gl.shaderSource(shader, source)
    gl.compileShader(shader)
    gl.attachShader(program, shader)
  }
  gl.linkProgram(program)
  gl.useProgram(program)
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW)
  gl.enableVertexAttribArray(0)
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)
  const [size, clock, deep] = ['uSize', 'uTime', 'uDepth'].map((n) => gl.getUniformLocation(program, n)), calm = matchMedia('(prefers-reduced-motion: reduce)')
  let time = 7, depth = 0, until = 0, last = 0, raf = 0
  const draw = () => {
    const w = canvas.clientWidth, h = canvas.clientHeight
    if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; gl.viewport(0, 0, w, h) }
    gl.uniform2f(size!, w, h)
    gl.uniform1f(clock!, time)
    gl.uniform1f(deep!, depth)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }
  const frame = (now: number) => {
    const left = until - now
    raf = left > 0 && !document.hidden ? requestAnimationFrame(frame) : 0
    time += Math.min(0.05, (now - last) / 1000) * Math.max(0, Math.min(1, left / 1500)) // slows down before it stands still
    last = now
    draw()
  }
  const stir = () => {
    if (calm.matches) return draw()
    until = performance.now() + LASTS
    if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) }
  }
  const onPointer = (e: PointerEvent) => { if (e.clientY + scrollY < canvas.clientHeight * 0.7) stir() }
  addEventListener('pointermove', onPointer, { passive: true })
  const fit = new ResizeObserver(draw)
  fit.observe(canvas)
  return { to(next: number) { depth = next; stir() }, destroy() { cancelAnimationFrame(raf); removeEventListener('pointermove', onPointer); fit.disconnect() } }
}
