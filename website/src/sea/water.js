// The open sea of the landing page, drawn with three.js. Heights come from sea.js, so the ball floats on the water you see.
import * as THREE from 'three'
import { waveData, RIPPLES } from './sea.js'

export const COLOURS = { trough: '#007A78', base: '#00A38D', crest: '#45D0BA', far: '#93E6D8', light: '#FFFFFF', cut: '#00817A' }
export const NIGHT = { trough: '#041A2C', base: '#07304A', crest: '#12566B', far: '#1C5570', light: '#FFF1BD', cut: '#06344A' }
const N = waveData.length
const seaGLSL = /* glsl */ `
  uniform vec4 uWaves[${N}]; uniform vec4 uRipples[${RIPPLES}]; uniform float uTime;
  float ripples(vec2 p){ float h=0.; for(int i=0;i<${RIPPLES};i++){ vec4 q=uRipples[i]; float age=uTime-q.z; if(age<0.||age>5.) continue;
    float r=distance(p,q.xy), s=r-1.5*age; h+=q.w*exp(-age*.9-s*s*5.)*cos(6.*s)/(1.+r*.5); } return h; }
  float sea(vec2 p){ float h=ripples(p); for(int i=0;i<${N};i++){ vec4 w=uWaves[i]; h+=w.z*sin(dot(w.xy,p)-w.w*uTime+float(i)*1.7); } return h; }`

export function createWater(canvas, sea) {
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true, powerPreference: 'low-power' })
  renderer.outputColorSpace = THREE.LinearSRGBColorSpace // colours leave the shader exactly as written
  renderer.setClearColor(0, 0)
  const scene = new THREE.Scene(), camera = new THREE.PerspectiveCamera()
  const col = (hex) => ({ value: new THREE.Color().setStyle(hex, THREE.LinearSRGBColorSpace) })
  const u = {
    uWaves: { value: waveData.map((w) => new THREE.Vector4(...w)) }, uRipples: { value: sea.ripples.map((r) => new THREE.Vector4(...r)) }, uTime: { value: 0 },
    uEye: { value: 4 }, uFocal: { value: 900 }, uNear: { value: 10 }, uHalf: { value: 1 }, uLightX: { value: 0 }, uPx: { value: 1 }, uSpread: { value: 1 },
    uTrough: col(COLOURS.trough), uBase: col(COLOURS.base), uCrest: col(COLOURS.crest), uFar: col(COLOURS.far), uLight: col(COLOURS.light), uCut: col(COLOURS.cut),
  }
  const mat = (vertexShader, fragmentShader, more) => new THREE.ShaderMaterial({ uniforms: u, vertexShader, fragmentShader, side: THREE.DoubleSide, ...more })
  const add = (geo, m, order) => { const o = new THREE.Mesh(geo, m); o.frustumCulled = false; o.renderOrder = order; scene.add(o); return o }

  // surface: a grid that is even on the screen, not in the world, so near and far cost the same
  add(new THREE.PlaneGeometry(2, 1, 200, 160), mat(/* glsl */ `${seaGLSL}
    uniform float uNear,uHalf,uFocal; varying vec2 vP;
    void main(){ float d=uNear/(1.-(position.y+.5)*.9995); vec2 p=vec2(position.x*uHalf*d/uFocal,-d); vP=p;
      gl_Position=projectionMatrix*viewMatrix*vec4(p.x,sea(p)*(1.-smoothstep(150.,500.,d)),p.y,1.); }`, /* glsl */ `${seaGLSL}
    uniform float uEye,uFocal,uLightX,uPx,uSpread; uniform vec3 uFar,uTrough,uBase,uCrest,uLight; varying vec2 vP;
    float hash(vec2 p){ return fract(sin(dot(p,vec2(12.9898,78.233)))*43758.5453); }
    void main(){
      float d=-vP.y, foot=d*d/(uEye*uFocal*uPx); // how much sea one pixel covers, in depth
      vec2 g=vec2(0.); float lost=0.;
      for(int i=0;i<${N};i++){ vec4 w=uWaves[i]; float k=length(w.xy), L=6.2832/k, see=1.-smoothstep(.15*L,.6*L,foot*abs(w.y)/k+d/uFocal*.7);
        float a=dot(w.xy,vP)-w.w*uTime+float(i)*1.7; g+=see*w.z*w.xy*(cos(a)+.35*cos(2.*a+1.)); lost+=(1.-see)*w.z*k; }
      if(foot<.5){ float e=.03, h=ripples(vP); g+=vec2(ripples(vP+vec2(e,0.))-h,ripples(vP+vec2(0.,e))-h)/e; }
      // small wind waves, only for the light
      float f1=dot(vP,vec2(2.3,4.1))-uTime*1.5, f2=dot(vP,vec2(-3.7,5.9))-uTime*1.9, fine=1.-smoothstep(.2,1.1,foot);
      vec2 gl=g+fine*.05*vec2(cos(f1)-cos(f2),cos(f1)+cos(f2));
      vec3 n=normalize(vec3(-g.x,1.,-g.y)), v=normalize(vec3(-vP.x,uEye,d));
      float fres=pow(1.-max(dot(n,v),0.),4.), s=clamp(g.y*6.5,-1.,1.);
      vec3 c=mix(uBase,uTrough,smoothstep(0.,1.,s)); c=mix(c,uCrest,smoothstep(0.,1.,-s)*.8);
      c=mix(c,uFar,clamp(fres*.55,0.,.6)); c=mix(c,uFar,smoothstep(60.,1400.,d)*.75);
      // last light: a path from the horizon to the ball, on the faces that mirror it
      float sx=(vP.x/d*uFocal-uLightX)/uSpread, w=30.+30.*exp(-d/45.), path=exp(-sx*sx/(w*w));
      vec3 r=reflect(-v,normalize(vec3(-gl.x*1.6,1.,-gl.y*1.6)));
      float spark=(1.-smoothstep(.02,.30,r.y))*path; spark=mix(spark,path*.42,smoothstep(.02,.16,lost));
      c=mix(c,uLight,clamp(spark*.85,0.,.85));
      gl_FragColor=vec4(c+(hash(gl_FragCoord.xy)-.5)/255.,1.); }`), 1)

  // the cut: a glass wall where the page goes under water; its colour is the first colour of the page's depth gradient
  add(new THREE.PlaneGeometry(2, 1, 260, 1), mat(/* glsl */ `${seaGLSL}
    uniform float uNear,uHalf,uFocal; void main(){ vec2 p=vec2(position.x*uHalf*uNear/uFocal,-uNear); gl_Position=projectionMatrix*viewMatrix*vec4(p.x,position.y>0.?sea(p):-60.,p.y,1.); }`,
    'uniform vec3 uCut; void main(){ gl_FragColor=vec4(uCut,1.); }', { depthWrite: false }), 2)

  // the ball of the logo: patches at the 12 corners of an icosahedron, seams halfway between two patches
  const g = 1.618034, l = Math.hypot(1, g), ico = []
  for (const a of [1, -1]) for (const b of [g, -g]) ico.push([0, a / l, b / l], [a / l, b / l, 0], [b / l, 0, a / l])
  const ball = add(new THREE.SphereGeometry(0.5, 64, 40), mat(/* glsl */ `varying vec3 vO,vN,vW;
    void main(){ vO=normalize(position); vN=normalize(mat3(modelMatrix)*position); vec4 c=modelMatrix*vec4(0.,0.,0.,1.); vec3 r=mat3(modelMatrix)*position; vW=c.xyz+r;
      vec4 a=projectionMatrix*viewMatrix*vec4(c.xy+r.xy,c.z,1.), b=projectionMatrix*viewMatrix*vec4(vW,1.); gl_Position=vec4(a.xy,b.z/b.w*a.w,a.w); }`, /* glsl */ `${seaGLSL}
    uniform vec3 uCut,uLight; uniform float uEye; varying vec3 vO,vN,vW;
    void main(){ vec3 I[12]; ${ico.map((v, i) => `I[${i}]=vec3(${v.map((x) => x.toFixed(6))});`).join('')}
      float a=-1.,b=-1.; vec3 A=I[0]; vec3 o=normalize(vO);
      for(int i=0;i<12;i++){ float d=dot(o,I[i]); if(d>a){b=a;a=d;A=I[i];}else b=max(b,d); }
      // five sides: distance to the plane that cuts the corner off, measured towards the five neighbours
      float side=-1.; for(int i=0;i<12;i++){ float k=dot(A,I[i]); if(k>.3&&k<.6) side=max(side,dot(o,normalize(I[i]-A*k))/a); }
      vec3 n=normalize(vN), v=normalize(vec3(-vW.x,uEye-vW.y,-vW.z)), ink=vec3(.063,.149,.290), skin=vec3(.957,.969,.973);
      float w=fwidth(side)+.001, ws=fwidth(a-b)+.001; float m=max(1.-smoothstep(.255-w,.255+w,side),1.-smoothstep(.014,.014+ws*1.5,a-b));
      vec3 c=mix(skin,ink,m);
      c*=.78+.22*clamp(dot(n,normalize(vec3(.25,.7,-.55)))+.35,0.,1.);       // light from the horizon, behind the ball
      c+=uLight*.35*pow(1.-max(dot(n,v),0.),3.)*step(0.,n.y);
      float under=sea(vW.xz)-vW.y; c=mix(c,uCut,smoothstep(-.012,.012,under)*(.62+.2*smoothstep(0.,.5,under)));
      c=mix(c,uLight,(1.-smoothstep(0.,.02,abs(under)))*.7);                  // wet line
      gl_FragColor=vec4(c,1.); }`), 3)

  const uniform = { trough: u.uTrough, base: u.uBase, crest: u.uCrest, far: u.uFar, light: u.uLight, cut: u.uCut }
  let L, sink = 0
  /** CSS px of the canvas: { w, h, horizon, waterline, ball, lightX, dprMax } */
  function layout(l) {
    L = l; const dpr = Math.min(devicePixelRatio || 1, l.dprMax), focal = l.w > 640 ? 900 : 620
    renderer.setPixelRatio(dpr); renderer.setSize(l.w, l.h, false)
    u.uFocal.value = focal; u.uNear.value = focal / l.ball; u.uHalf.value = l.w / 2 + 60; u.uLightX.value = l.lightX - l.w / 2; u.uPx.value = dpr; u.uSpread.value = l.w > 640 ? 1 : 0.45
    aim()
  }
  function aim() { // the waterline stays where the page has it; sinking brings the horizon down to it
    const f = u.uFocal.value, eye = ((L.waterline - L.horizon) / L.ball) * (1 - sink * 0.94), hz = L.waterline - eye * L.ball, F = 60000
    u.uEye.value = eye; camera.position.set(0, eye, 0); camera.updateMatrixWorld()
    const e = camera.projectionMatrix.elements; e.fill(0); e[0] = (2 * f) / L.w; e[5] = (2 * f) / L.h; e[9] = (2 * hz) / L.h - 1; e[10] = -(F + 1) / (F - 1); e[11] = -1; e[14] = (-2 * F) / (F - 1)
    camera.projectionMatrixInverse.copy(camera.projectionMatrix).invert()
    return hz
  }
  const depth = 0.56 // the ball's centre lies this far behind the glass
  return {
    renderer, layout,
    /** page x -> x in balls at the ball's distance */
    toSea: (x) => ((x - L.w / 2) * (u.uNear.value + depth)) / u.uFocal.value,
    /** ball position -> centre and diameter in CSS px of the canvas */
    toPage: (p) => { const s = u.uFocal.value / -p[2]; return { x: L.w / 2 + p[0] * s, y: L.waterline - u.uEye.value * L.ball + (u.uEye.value - p[1]) * s, size: s } },
    /** 0 = floating in front of the open sea, 1 = eyes at the waterline; returns the horizon in CSS px */
    setSink(v) { sink = Math.min(1, Math.max(0, v)); return aim() },
    setNight(on) { for (const [name, hex] of Object.entries(on ? NIGHT : COLOURS)) uniform[name].value.setStyle(hex, THREE.LinearSRGBColorSpace) },
    showBall(on) { ball.visible = on },
    get homeZ() { return -(u.uNear.value + depth) },
    render({ p, q, t }) {
      u.uTime.value = t; sea.ripples.forEach((r, i) => u.uRipples.value[i].fromArray(r))
      ball.position.fromArray(p); ball.quaternion.fromArray(q); renderer.render(scene, camera)
    },
    dispose() { scene.traverse((o) => { o.geometry?.dispose(); o.material?.dispose() }); renderer.dispose() },
  }
}
