/** How the hero's brand reaches the header's logo: the scroll at which it arrives, how far it goes sideways, how much it shrinks. */
export function handover() {
  const masthead = document.querySelector('.hero .masthead'), brand = masthead?.querySelector<HTMLElement>('.brand'), logo = document.querySelector('.site-header .logo img')
  if (!masthead || !brand || !logo) return
  const from = masthead.getBoundingClientRect(), to = logo.getBoundingClientRect() // the header is fixed, so `to` does not scroll
  return {
    end: Math.max(1, from.top + scrollY + brand.offsetTop + brand.offsetHeight / 2 - (to.top + to.height / 2)),
    x: to.left - from.left,
    scale: to.height / brand.querySelector('img')!.offsetHeight,
  }
}
