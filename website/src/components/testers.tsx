import { ISSUES } from '@/lib/site'

/** The call for testers, on the start page and on the docs home. It is content, not a live alert. */
export function Testers() {
  return (
    <aside className="testers" aria-labelledby="testers">
      <span className="bang" aria-hidden="true">!</span>
      <div>
        <p id="testers"><b>Windows testers wanted</b></p>
        <p>Sea has only run on macOS through Wine.<span className="max-sm:hidden"> If you have FL_2027 on a Windows PC, help us find out what works.</span></p>
        <a href={ISSUES}>Tell us how it went</a>
      </div>
    </aside>
  )
}
