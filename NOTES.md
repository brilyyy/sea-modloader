# Notes and roadmap

What we know but cannot use yet, and what we want to build with it. For people who work on Sea or write native plugins.
What is already used stands in [INTERNALS](docs/INTERNALS.md) and in the README of each plugin.

- **Seen**: seen in the running game.
- **Read**: read in the game's code or files, not tried in the game.
- **Guess**: from a name or a pattern. Prove it first.

Addresses are RVAs of the build in INTERNALS. The names are ours. Last update: 2026-12-31, Sea 0.25.0.

## Roadmap

In this order. Each step starts with the smallest test that could prove it wrong.

| | Step | First test | Waits for |
|---|---|---|---|
| 1 | [Puddles you can see](#puddles-you-can-see) | a few large puddles on the pitch of one stadium, by file only | when the game shows its rain model |
| 2 | [Clouds that come and go](#sky-and-clouds) | cloud cover 0.2 against 0.6 in one scene | whether the code runs in every stadium |
| 3 | [Light that follows the clouds](#sun-moon-and-fog) | half the sunlight at noon | the same |
| 4 | [Rain slanted by the wind](#rain-and-snow-in-the-air) | the sideways number at 0, and the camera turned round | whether the slant belongs to the world or to the screen |
| 5 | [Heavier or lighter rain during a match](#rain-and-snow-in-the-air) | half the drops after Kick Off | which of the numbers the running effect reads again |
| 6 | [A wetter look](#wet-pitch-players-and-lens) of pitch, players and lens | one texture at a time | which material the game uses when it is wet |
| 7 | [Sound of the rain](#sound) | find its volume | nothing found yet |
| 8 | [Dusk during a match](#sun-moon-and-fog) | log how often the game asks for the time of day | risky, so last |

Before new effects, these need a match with what is already there:

- `weather-engine`: the made-up climate, numbers far past the game's own, and a match without any engine.
- `organic-aero` with the weather: one storm match ran without an error. How strong a puddle should be, and how players take a ball that slows down in one, is still to be judged.
- Snow that starts later by the game's own chance (`"snow_later"` without the engine).

## Weather

### Puddles you can see

Today a puddle slows the ball, and the picture does not show it. Where it is comes from `sea_sdk::env::puddle_depth`, so anything that draws
puddles must use that function too. It has no edge: it also gives water outside the lines.

- Read: the game has its own puddle shaders, `PesShaders/pes3ddf_puddle_decal` and `pes3ddf_puddle_ggx_decal`. They read a colour, a surface, a mask and a second
  surface. Guess: the water moves, because the material has `PuddleSpeed1U`, `1V`, `2U`, `2V` and `PuddleCurTime`.
- Read: 26 stadiums bring a model for rain (`center1_rain.fmdl` or a similar name) with that material and the textures `rain_bsm_alp`, `rain_nrm`, `rain_srm` and `rain_msk_alp`.
- Read: the pitch is drawn by `pes3ddf_pitch_2020`, and the blades of grass by `pes3ddf_turf3d_2020`. The pitch's pixel shader takes textures and eight vectors of its material, and no number that a mod can set today.
- Read: 019b1bc0 turns the models of a stadium on and off at each update. A model with the snow name shows only when the owner's +6c is 2. No such name was found for rain.
- Guess: `PitchEffect` (016e5de0) and `pitch_effects_rgba32` (01995560) draw marks on the pitch during a match.

| Way | For | Against |
|---|---|---|
| The game's puddle material on a flat model of ours, made for each match | fits the game's look, the pitch stays as it is | not known if it shows over the pitch and can come during a match |
| `PitchEffect` | may grow and dry during the match | its purpose is a guess |
| A new pitch shader | every stadium with that shader | the whole look of the pitch has to be built again |

Start with the first. Open: when the rain model is shown, where its mesh lies, how water can grow and dry, and stadium mods without the model.

### Sky and clouds

Read, nothing tried. The sky object of a scene has these numbers, copied to the material at the address on the right.

| Number | Offset | Game's value | Copied at |
|---|---|---|---|
| cloud cover | +130 | 0.4 | 01949e73 |
| softness of the edges | +134 | 0.01 | 01949e86 |
| density | +138 | 0.6, turned into 1 / (1 - d) - 1 | 01949e99 |
| light through the clouds | +13c, +140 | 1, 1 | 01949ea9, 01949ebc |
| how much the wind moves them | +144 | 1 | 01949ecf |

- `cloudiness` of the scene is +264. 01942c8f keeps it between 0 and 1.
- 0194b310 draws the layer for each view. It is the narrowest place to change a number, on the thread of the game that calls it. Writing from another thread is unsafe.
- Clear and overcast are two sets of files. The game was not seen to go from one to the other during play.
- No texture of moving cloud shadows was found. A place for one exists (016c94e0).

### Sun, moon and fog

Read, nothing tried.

- Sunlight +23c, moonlight +240 and starlight +244 of the scene are copied at 019423ab, 019423bc and 019423d1. The brightness of the sky is +268 (01942d1c).
- Fog has a switch at +1f0 and +1f1, a colour at +200, a density at +210 and a height at +214, all copied at 0191e4a9. The switch is off.
- Two classes use the same offsets for other things. Check the class before you write.
- The time of day is chosen from fixed spans (0191c800). Shadows, sky, exposure and floodlights each have their own path, so dusk needs all of them at once.

### Rain and snow in the air

- Seen: number, opacity, size and speed can be changed before a stadium loads, and the opacity also during play. That is what `weather-engine` does.
- Read: 01ab0e00 moves the drops and 01ab2400 turns them into triangles. The numbers of the running effect start at +598 of the object. +5d0 is their number.
- Read: +6cc and +6d4 push the drops sideways. Guess: they are relative to the screen. Then a slant would turn with the camera and look wrong.
- Read: +6d0 and +698 to +6a4 are divisors. A zero there breaks the picture or worse.
- Seen: the buffers hold 16383 drops at most.
- Seen: the ball is not always updated on the thread that starts and stops the effect. The engine waits for the right thread. Whether the game's queue takes commands from two threads is not known, so do not relax that rule.
- Seen: after a dead ball the game can take the rain away. The engine brings it back within a few updates.

### Wet pitch, players and lens

- Read: splashes, drops on the lens, wet skin and wet shirts have their own textures. Which rule picks the wet ones is not known.
- Read: the game puts pitch condition and grass length into one of nine classes (table 0349f718, read near 00872429). The coefficients for friction and bounce behind it were not found, and neither was how often players slip.
- Read: `Draw2D_CameraLensWaterDrops` and `TppRainFilterGBufferMaterial` are shaders for drops on the lens and wet surfaces, by their names. Not tried.

### Lightning

- Seen: a flash that raises the camera's exposure (016824a0) lights pitch, players and sky, and leaves the scoreboard alone.
- Not there: a bolt in the sky, and a flash that casts shadows. The scan of the game's effects found no picture of a bolt.
- Keep the limits: at most two strokes in a flash, and at least one second between flashes. More can cause seizures.
- Missing: a sign for a pause or a replay. Flashes and thunder go by the match clock.

### Sound

The volume of the rain and of the crowd was searched for and not found. The thunder is our own sound, so the game's volume settings do not change it.

### Weather data

- Which way a stadium faces is not known. The engine takes the length of the pitch as north to south.
- The strength of the rain is one value for a match. The data would allow a value for each quarter of an hour, once step 5 works.
- The towns are those of the top clubs of five countries. Other teams get the climate.

## Shaders

- Seen: `ctx.shader` replaces a shader when the game starts.
- Missing: a number that a mod can change while the game runs. Read: the last tone mapping step has one free vector (`b5[17]`, set near 018044b9). Other shaders index the same buffer, so it must be set for that one draw only and put back.
- Read: `m_timeParam` (`b0[4]`) is a clock that many shaders already get. Its unit is not known.

## Matches

- Cup, league and Master League: what `leg` and `stage` hold there is not confirmed in a full season.
- Sea cannot tell an online match from an offline one.
- Events beyond score and clock (cards, substitutions, scenes) and line-ups for scripts are planned. Nothing is built, and each needs a safe source in the game first.

## Sea itself

- Sea has not run on real Windows yet.
- A thread that starts while a hook is being written is not suspended.
- Under Wine, folder changes are found by checking, not by watching. A file that is edited between the game's lookup and its load is untested.
