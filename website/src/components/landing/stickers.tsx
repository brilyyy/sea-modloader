// What Sea does, as five stickers of the album. The one that is picked fills the slot above them.
import { useState } from 'react'

const FEATURES = [
  { id: 'weather', name: 'Real weather', words: 'weather-engine brings rain, snow and storms into the match. The card on the right is a demo script.', alt: 'Teams walking out in a blizzard, with a card that says snow and strong wind' },
  { id: 'shared', name: 'Mods talk', words: 'One script hears what the weather is, asks another for a forecast and gets an answer.', alt: 'A match in a storm with a panel of messages between two scripts' },
  { id: 'live', name: 'Live edit', words: 'A face texture, edited twice while the game kept running.', alt: 'The same player four times, with the original face and three test colours' },
  { id: 'shader', name: 'Shader mods', words: 'The red plates are one replaced pixel shader, not edited textures.', alt: 'A match where the plates of the screen are red' },
  { id: 'overlay', name: 'Overlay', words: 'A page for each mod, with settings you can change during a match.', alt: 'A match with the settings page of weather-engine on the left' },
]

export function Stickers() {
  const [on, setOn] = useState(0)
  const now = FEATURES[on]!
  return (
    <>
      <div className="slot">
        <img key={now.id} src={`/features/${now.id}.webp`} width="1200" height="675" alt={now.alt} fetchPriority="high" />
      </div>
      <fieldset className="stickers js-only">
        <legend className="sr-only">What Sea does</legend>
        {FEATURES.map((f, i) => (
          <label key={f.id}>
            <input type="radio" name="feature" className="sr-only" checked={on === i} onChange={() => setOn(i)} />
            <img src={`/features/${f.id}.webp`} width="1200" height="675" alt="" />
            <span><b aria-hidden="true">{101 + i}</b> {f.name}</span>
          </label>
        ))}
      </fieldset>
      <p className="taken" aria-live="polite">{now.words}</p>
    </>
  )
}
