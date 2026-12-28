import { RELEASE, version } from '@/lib/site'
import { Animal } from '../animal'
import { Icon } from '../icon'
import { Testers } from '../testers'
import { Button } from '../ui/button'
import { Peel } from './peel'

/** The first page of the album: one match with a sticker on it, and the pack to take home. */
export function Hero({ paused, togglePause }: { paused: boolean; togglePause: () => void }) {
  return (
    <div className="hero">
      <picture>
        <source media="(max-width:640px) and (prefers-color-scheme:dark)" srcSet="/hero-still-night-small.webp" width="2560" height="542" />
        <source media="(prefers-color-scheme:dark)" srcSet="/hero-still-night-wide.webp" width="5120" height="1084" />
        <source media="(max-width:640px)" srcSet="/hero-still-small.webp" width="2560" height="542" />
        <img className="photo" src="/hero-still-wide.webp" width="5120" height="1084" alt="" />
      </picture>
      <div className="water" aria-hidden="true" />
      <div className="spread">
        <h1>Stick a mod on it. Peel it off again.</h1>
        <div className="first">
          <Peel />
          <p className="taken">Arsenal v Aston Villa in FL_2027, a picture from the game without mods. The snow sticker is a drawing.</p>
        </div>
        <div className="pack">
          <p className="word">Sea</p>
          <img src="/ball.svg" width="190" height="190" alt="" />
          <p>A mod loader and mod engine for FL_2027. The game's own files stay as they are underneath.</p>
          <Button asChild variant="ink"><a href={RELEASE}>Download</a></Button>
          <p className="release">{version} preview</p>
          <p className="ways"><a href="#install">How to install</a><a href="#make">Build with an agent</a></p>
        </div>
        <Animal name="jellyfish" width={104} className="float one" />
        <Animal name="fish-school" width={150} className="float two" />
        <Animal name="coral-fan" width={150} className="three" />
      </div>
      <div className="notes">
        <Testers />
        <button type="button" className="icon-button pause js-only" onClick={togglePause} aria-label={paused ? 'Resume the animation' : 'Pause the animation'}>
          <Icon name={paused ? 'play' : 'pause'} />
        </button>
      </div>
    </div>
  )
}
