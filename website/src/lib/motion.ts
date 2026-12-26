type Animate = typeof import('./motion-features').animate
/** There as soon as `motionReady` is true, so that an animation can start in the same frame. */
export let animate: Animate
/** False while Motion's late chunk is on its way, or for good if it failed: nothing may start hidden then. */
export let motionReady = false
export const loadMotion = () => import('./motion-features').then((module) => {
  animate = module.animate
  motionReady = true
  return module.default
})

// One set of settings for everything that moves on the site. The water and its colour take 900 ms, in the CSS.
const EASE = [0.22, 1, 0.36, 1] as const
export const LEAVE = { duration: 0.16, ease: 'easeIn' } as const
export const ENTER = { duration: 0.42, ease: EASE }
export const GROUP = { duration: 0.36, ease: EASE }
export const SPRING = { type: 'spring', stiffness: 260, damping: 34 } as const // no bounce
export const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches

let shown: string | undefined
const menu = () => document.querySelector<HTMLElement>('.side .pages')
let menuTop: number | undefined // where the menu stood when the old page left
/** After the router has drawn the new page and scrolled it: the menu starts where it was and glides to its place. */
export function settleMenu() {
  const el = menu(), by = el && menuTop !== undefined ? menuTop - el.getBoundingClientRect().top : 0
  menuTop = undefined
  if (el && Math.abs(by) > 1) void animate(el, { transform: [`translateY(${by}px)`, 'translateY(0px)'] }, ENTER).then(() => { el.style.transform = '' })
}
// the sand goes with the text: the next page has it at another height
const sand = () => [...document.querySelectorAll<HTMLElement>('.sand-edge, .site-footer')]
/** Called by a page that stands on the screen. */
export const arrived = (path: string) => {
  shown = path
  for (const el of sand()) el.style.opacity = ''
}
/** Whether a page at `path` comes from another one, and so has to appear. */
export const comes = (path: string) => motionReady && shown !== undefined && shown !== path && !still()
/** The old text fades out before the router puts the new one in its place. */
export async function leave(path: string) {
  if (typeof document === 'undefined') return
  const old = document.querySelector<HTMLElement>('.turning')
  if (!old) return
  if (shown === path) for (const el of [old, ...sand()]) el.style.opacity = '' // turned back before the new one came
  else if (comes(path)) {
    await animate([old, ...sand()], { opacity: 0 }, LEAVE)
    menuTop = menu()?.getBoundingClientRect().top
  }
}
