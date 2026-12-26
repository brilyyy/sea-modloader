// A few things half buried in the sand of the footer. They lie in the free strip under the words and in the far margins.
const PEBBLES = (
  <svg viewBox="0 0 64 22" width="64"><ellipse cx="16" cy="16" rx="14" ry="8" fill="#8C8272" /><ellipse cx="38" cy="18" rx="9" ry="5" fill="#A89978" /><ellipse cx="54" cy="19" rx="6" ry="4" fill="#736A5B" /></svg>
)
const SHELL = (
  <svg viewBox="0 0 48 30" width="48"><path d="M24 30 2 16C4 6 13 1 24 1s20 5 22 15Z" fill="#D9C7A2" /><path d="M24 30 9 9M24 30 17 3M24 30V1M24 30 31 3M24 30 39 9" stroke="#8C7B5C" strokeWidth="1.5" fill="none" /></svg>
)
const STAR = (
  <svg viewBox="0 0 56 44" width="56"><path d="m28 2 6 15 19 1-14 11 5 16-16-9-16 9 5-16L3 18l19-1Z" fill="#E8735A" stroke="#E8735A" strokeWidth="4" strokeLinejoin="round" /><g fill="#FFC94D"><circle cx="28" cy="18" r="2" /><circle cx="28" cy="26" r="2" /><circle cx="20" cy="23" r="1.5" /><circle cx="36" cy="23" r="1.5" /></g></svg>
)
const CRAB = (
  <svg viewBox="0 0 52 30" width="52"><g stroke="#B8506B" strokeWidth="3" strokeLinecap="round" fill="none"><path d="m14 20-9 3-2 6M17 23l-7 5M38 20l9 3 2 6M35 23l7 5M14 15 7 9M38 15l7-6M22 13v-6M30 13V7" /></g><ellipse cx="26" cy="19" rx="14" ry="9" fill="#E8735A" /><g fill="#E8735A"><path d="M8 11a6 6 0 1 1 3-9L7 6Z" /><path d="M44 11a6 6 0 1 0-3-9l4 4Z" /></g><g fill="#0C2A3A"><circle cx="22" cy="6" r="2.5" /><circle cx="30" cy="6" r="2.5" /></g></svg>
)
const TUFT = (
  <svg viewBox="0 0 44 72" width="44"><g className="blades" stroke="#1C7A6E" strokeWidth="5" strokeLinecap="round" fill="none"><path d="M20 72C18 52 6 46 8 24" /><path d="M23 72c0-28 8-40 2-68" /><path d="M26 72c2-18 14-24 12-42" /></g></svg>
)

export function Seabed() {
  return (
    <div className="seabed" aria-hidden="true">
      <span className="tuft">{TUFT}</span>
      <span style={{ left: '12%', bottom: 14, rotate: '-8deg' }}>{SHELL}</span>
      <span style={{ left: '31%', bottom: 4 }}>{PEBBLES}</span>
      <span className="crab">{CRAB}</span>
      <span style={{ right: '17%', bottom: 10, rotate: '14deg' }}>{STAR}</span>
      <span style={{ right: '3%', bottom: 2 }}>{PEBBLES}</span>
      <span className="far" style={{ left: '4%', bottom: '46%', rotate: '22deg' }}>{STAR}</span>
      <span className="far" style={{ right: '5%', bottom: '55%', rotate: '-12deg' }}>{SHELL}</span>
    </div>
  )
}
