// The shape every demo module has. The modules are plain JavaScript; initial(), act() and tick() are pure.
export type Button = { act: string; arg?: string; text: string; main?: boolean; key?: boolean; motion?: boolean; pressed?: boolean; note?: string }
export type Mark = { x: number; y: number; w?: number; h?: number; text: string; sub?: string; kind?: string; act?: string; arg?: string; label?: string; on?: boolean; off?: boolean; dim?: boolean; plain?: boolean; wide?: boolean }
export type Code = { file: string; lang: string; code: string }
export type View = { hint: string; plain?: boolean; buttons: Button[]; marks: Mark[]; result: string; log?: string; code: Code[]; note?: string; explain?: [what: string, how: string] }
export type State = { tab: string; play?: boolean }
export type Demo = {
  id: string; title: string; text: string; link: [string, string]; tabs: [string, string][]; stop: string; stretch: number; size: number; height: number; beside?: boolean
  initial(): State
  act(state: State, action: string, arg?: string): State
  tick(state: State, dt: number): State
  view(state: State): View
  inks(state: State): string[]
  paint(g: CanvasRenderingContext2D, state: State, time: number, width: number, height: number): void
  over?(ctx: CanvasRenderingContext2D, state: State, time: number, width: number, height: number): void
}
export type DemoData = Pick<Demo, 'id' | 'title' | 'text' | 'link' | 'tabs' | 'stop' | 'stretch' | 'size' | 'height' | 'beside'> & { view: View; still?: boolean }
