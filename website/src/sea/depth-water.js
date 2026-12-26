// Light and drifting things over the depth gradient of the start page: one fragment shader on one triangle.
// It only adds light, and less of it behind the column of text. Without WebGL the gradient stands alone.
import { lookAt } from './depth.js'

const SCALE = 0.5, PIXELS = 500_000
const VERTEX = 'attribute vec2 p; void main(){ gl_Position = vec4(p, 0., 1.); }'
const FRAGMENT = `precision mediump float;
uniform vec2 uSize, uPointer, uText, uBall;
uniform float uScale, uTime, uTop, uScroll, uKick, uTrail, uDim;
uniform float uCaustic, uShaft, uLength, uWidth, uDust, uBubble, uSnow, uGlow, uFloor;

float hash(vec2 p){ return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }

// one jittered dot in every cell; only some cells have one
float dots(vec2 p, float cell, float radius, float share){
  vec2 id = floor(p / cell), q = p - (id + .5) * cell;
  float h = hash(id);
  if (h > share) return 0.;
  q -= (vec2(hash(id + 7.), hash(id + 13.)) - .5) * (cell - radius * 4.);
  return smoothstep(radius, radius * .2, length(q)) * (.45 + .55 * hash(id + 3.));
}
// rising bubble: a thin ring
float ring(vec2 q, float r){ return smoothstep(1.5, 0., abs(length(q) - r)); }

float net(vec2 p, float t){
  vec2 q = p + 26. * vec2(sin(p.y / 71. + t * .5), cos(p.x / 83. - t * .4));
  float a = sin(q.x / 31. + t * .31) + sin((q.x * .5 + q.y * .87) / 29. - t * .27) + sin((q.x * -.5 + q.y * .87) / 37. + t * .23);
  return pow(1. - min(1., abs(a) * .8), 3.);
}

void main(){
  vec2 p = vec2(gl_FragCoord.x, uSize.y * uScale - gl_FragCoord.y) / uScale; // css px from the top left
  float below = smoothstep(uTop, uTop + 160., p.y);
  if (below <= 0.) { gl_FragColor = vec4(0.); return; }
  // the pointer pushes what drifts near it
  vec2 away = p - uPointer;
  vec2 m = p - 26. * away / max(length(away), 1.) * exp(-dot(away, away) / 6400.);
  float t = uTime, y = p.y / uSize.y;
  vec3 light = vec3(0.); float a = 0.;
  #define ADD(c, v) { float k = v; light += c * k; a += k; }
  vec3 foam = vec3(.75, .93, .92), teal = vec3(.25, .85, .78);

  if (uCaustic > 0.) ADD(foam, .085 * uCaustic * net(p + vec2(0., uScroll * .12), t) * (1. - .5 * y))
  if (uShaft > 0.) {
    // shafts fan out from above the upper right corner, where the moon is
    vec2 r = p - vec2(uSize.x * .93, -uSize.y * .35);
    float angle = atan(r.x, r.y);
    float s = sin(angle * 23. + t * .11) * sin(angle * 41. - t * .07);
    s = pow(max(0., s), 1. + 3. * (1. - uWidth));
    ADD(foam, .11 * uShaft * s * (1. - smoothstep(uSize.y * uLength * .5, uSize.y * uLength * 1.3, p.y)))
  }
  for (int i = 0; i < 3; i++) {
    float z = float(i + 1) / 3.; // 1 is the nearest layer
    vec2 move = vec2(0., uScroll * .35 * z + uKick * 60. * z);
    if (uDust > 0.) ADD(foam, .22 * uDust * z * dots(m + move + vec2(t * -9. * z + 6. * sin(t * .3 + y * 9.), t * 2. * z), 46. + 30. * z, 1. + 1.4 * z, .45))
    if (uSnow > 0.) ADD(foam, .3 * uSnow * z * dots(m + move + vec2(5. * sin(t * .4 + p.y / 90. + z * 4.), -t * 11. * z), 90. + 40. * z, 1.2 + 1.6 * z, .35))
  }
  if (uBubble > 0.) {
    for (int i = 0; i < 4; i++) {
      float n = float(i), cycle = t / (11. + n * 2.3) + n * .37, k = fract(cycle);
      vec2 at = vec2(uSize.x * hash(vec2(n, floor(cycle))) + 10. * sin(t * 1.3 + n), uSize.y * (1.15 - k * 2.6));
      ADD(foam, .2 * uBubble * (ring(m - at, 5.) + ring(m - at - vec2(9., 24.), 3.)))
    }
  }
  if (uGlow > 0.) {
    for (int i = 0; i < 6; i++) {
      float n = float(i);
      vec2 at = vec2(hash(vec2(n, 1.)), fract(hash(vec2(n, 2.)) - uScroll * .00012)) * uSize + 14. * vec2(sin(t * .17 + n), cos(t * .13 + n * 2.));
      float swell = pow(max(0., sin(t * (.25 + .05 * n) + n * 2.1)), 2.);
      vec2 q = m - at;
      ADD(teal, .28 * uGlow * swell * (exp(-dot(q, q) / 160.) + .3 * exp(-dot(q, q) / 1800.)))
    }
  }
  if (uFloor > 0.) ADD(foam, .06 * uFloor * net(vec2(p.x * .8, p.y * 2.6 + uScroll), t * .6) * smoothstep(.45, .9, y))
  // the ball leaves a few small bubbles when it moves fast through the water
  if (uTrail > .01) {
    for (int i = 0; i < 4; i++) {
      float n = float(i), k = fract(t * .9 + n * .27);
      ADD(foam, .5 * uTrail * (1. - k) * ring(p - uBall - vec2(12. * sin(n * 2.4 + t * 3.), -30. - 70. * k - n * 6.), 2. + n * .7))
    }
  }

  float text = smoothstep(uText.x - 60., uText.x, p.x) * (1. - smoothstep(uText.y, uText.y + 60., p.x));
  a = min(a, .5) * below * mix(1., uDim, text);
  // premultiplied: the colour of what is lit, and as much of it as there is light
  gl_FragColor = vec4(light / max(.001, max(light.r, max(light.g, light.b))) * a, a);
}`

export function mountDepthWater(main, canvas) {
  const gl = canvas.getContext('webgl', { antialias: false, depth: false, stencil: false, premultipliedAlpha: true })
  if (!gl) return
  const program = gl.createProgram()
  for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
    const shader = gl.createShader(type)
    gl.shaderSource(shader, source)
    gl.compileShader(shader)
    gl.attachShader(program, shader)
  }
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return console.warn(gl.getProgramInfoLog(program))
  gl.useProgram(program)
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW)
  gl.enableVertexAttribArray(0)
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)
  const places = {}
  const set = (name, ...v) => gl[`uniform${v.length}f`]((places[name] ??= gl.getUniformLocation(program, name)), ...v)

  const calm = matchMedia('(prefers-reduced-motion: reduce)')
  const waterline = document.createElement('div') // --waterline in px
  waterline.style.cssText = 'position:absolute;top:var(--waterline);left:0;width:0;height:0'
  main.append(waterline)
  let paused = false, raf = 0, last = 0, time = 7, quality = 1, slow = 0, scroll = scrollY, kick = 0, trail = 0
  let pointer = [-999, -999], text = [0, 0]

  const still = () => paused || calm.matches
  const draw = () => {
    const w = canvas.clientWidth, h = canvas.clientHeight
    if (!w) return
    const s = Math.min(SCALE, Math.sqrt(PIXELS / (w * h))) * quality
    const cw = Math.round(w * s), ch = Math.round(h * s)
    if (canvas.width !== cw || canvas.height !== ch) {
      canvas.width = cw
      canvas.height = ch
      gl.viewport(0, 0, cw, ch)
    }
    const top = waterline.offsetTop + 60 - scrollY
    const depth = (scrollY + h / 2 - waterline.offsetTop) / Math.max(1, main.offsetHeight - h / 2 - waterline.offsetTop)
    const look = lookAt(depth)
    const ball = main.querySelector('.diver').getBoundingClientRect()
    set('uSize', w, h)
    set('uScale', s)
    set('uTime', time)
    set('uTop', top)
    set('uScroll', still() ? 0 : scrollY)
    set('uKick', kick)
    set('uTrail', trail)
    set('uBall', ball.x + ball.width / 2, ball.y)
    set('uPointer', ...pointer)
    set('uText', ...text)
    set('uDim', w < 1024 ? 0.35 : 0.3) // keeps the text AA at the brightest moment
    set('uCaustic', look.caustic)
    set('uShaft', look.shaft)
    set('uLength', look.shaftLength)
    set('uWidth', look.shaftWidth)
    set('uDust', look.dust)
    set('uBubble', look.bubble)
    set('uSnow', look.snow)
    set('uGlow', look.glow)
    set('uFloor', look.floor)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }
  const frame = (now) => {
    raf = requestAnimationFrame(frame)
    const dt = last ? (now - last) / 1000 : 0
    // a device that cannot keep up gets fewer pixels
    if (dt > 0.025 && dt < 0.5) slow++
    else slow = Math.max(0, slow - 1)
    if (slow > 30 && quality > 0.5) {
      quality *= 0.7
      slow = 0
    }
    last = now
    time += Math.min(0.1, dt)
    const moved = dt ? (scrollY - scroll) / Math.max(1, innerHeight) / (dt * 30) : 0 // screens per 1/30 s, at any frame rate
    scroll = scrollY
    kick += (Math.max(-1, Math.min(1, moved * 12)) - kick) * (1 - Math.exp(-3.8 * dt))
    trail = Math.max(trail * Math.exp(-2.2 * dt), Math.min(1, Math.abs(moved) * 14 - 0.2))
    draw()
  }
  const run = () => {
    cancelAnimationFrame(raf)
    raf = 0
    last = 0
    kick = trail = 0
    if (!still() && !document.hidden) raf = requestAnimationFrame(frame)
    else draw()
  }
  const measure = () => {
    const stop = main.querySelector('.stop')?.getBoundingClientRect()
    if (stop) text = [stop.left, stop.right]
    if (!raf) draw()
  }

  const abort = new AbortController()
  const listen = { passive: true, signal: abort.signal }
  addEventListener('scroll', () => raf || draw(), listen)
  addEventListener('pointermove', (e) => { pointer = [e.clientX, e.clientY] }, listen)
  addEventListener('pointerdown', (e) => { pointer = [e.clientX, e.clientY] }, listen)
  addEventListener('pointerup', (e) => { if (e.pointerType === 'touch') pointer = [-999, -999] }, listen)
  document.documentElement.addEventListener('pointerleave', () => { pointer = [-999, -999] }, listen)
  document.addEventListener('visibilitychange', run, listen)
  calm.addEventListener('change', run, listen)
  const resize = new ResizeObserver(measure)
  resize.observe(main)
  measure()
  run()

  return {
    setPaused(next) {
      paused = next
      run()
    },
    destroy() {
      cancelAnimationFrame(raf)
      abort.abort()
      resize.disconnect()
      waterline.remove()
    },
  }
}
