// A few things half buried in the sand of the footer. They lie in the free strip under the words and in the far margins.
const art = (name: string, width: number, height: number, className?: string) => (
  <img src={`/art/seabed/${name}.svg`} alt="" width={width} height={height} loading="lazy" decoding="async" className={className} />
)
const ROCKS = art('rock-cluster', 68, 27)
const SCALLOP = art('scallop', 44, 35)
const CONCH = art('conch', 64, 37)
const CORAL = art('coral-branch', 52, 59)
const URCHIN = art('urchin', 40, 36)
const FISH = art('fish-small', 52, 28)
const WEED = art('seaweed', 48, 80, 'blades')

export function Seabed() {
  return (
    <div className="seabed" aria-hidden="true">
      <span className="tuft">{WEED}</span>
      <span style={{ left: '12%', bottom: 10, rotate: '-8deg' }}>{SCALLOP}</span>
      <span style={{ left: '31%', bottom: 2 }}>{ROCKS}</span>
      <span className="crab">{FISH}</span>
      <span style={{ right: '17%', bottom: 2 }}>{CORAL}</span>
      <span style={{ right: '3%', bottom: 2 }}>{URCHIN}</span>
      <span className="far" style={{ left: '4%', bottom: '46%', rotate: '-6deg' }}>{CONCH}</span>
      <span className="far" style={{ right: '5%', bottom: '55%', rotate: '12deg' }}>{SCALLOP}</span>
    </div>
  )
}
