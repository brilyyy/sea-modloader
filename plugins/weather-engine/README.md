# weather-engine

The weather engine of Sea. It chooses the weather of every match in place of the game, lets rain and snow start and stop during the
match, and publishes wind, temperature, rain and more as [`sea:env`](#the-values), so that other mods share the same weather.
It is a native plugin ([what that means](../../docs/PLUGINS.md)). The game is not known to have wind: only mods that read the values
feel it. Without an active weather engine `sea:env` is empty, and every mod uses its own constants.

## Install

Build it (see [PLUGINS](../../docs/PLUGINS.md#build-and-enable)). Copy `weather_engine.dll` to `sea/mods/weather-engine/plugin.dll` and
[`config.toml`](config.toml) to `sea/mods/weather-engine/config.toml`, [`map_places.csv`](map_places.csv) next to them for the real weather,
and the six `content/thunder_*.wav` to `sea/mods/weather-engine/content/` for thunder. Add `"native:weather-engine"` to `mods` in
`sea/sea.toml`. It needs Sea 0.25.0. Only one weather engine can run.

### From `environment`

The plugin was called `environment`. Rename the folder `sea/mods/environment` to `sea/mods/weather-engine`, put the new `plugin.dll` in it,
and change `"native:environment"` to `"native:weather-engine"` in `sea.toml`. Never have both in `mods`. An old `config.toml` still loads.
What is different:

- It chooses the weather also without a `[match]` table. `weather = "real"` and `"game"` are now `"auto"`, and so is `season = "game"`.
- `environment:env` is gone. Mods read `sea:env`. A mod that still reads the old name uses its own settings.

## The weather of a match

```toml
[match]
time = "game"      # game | day | night
season = "auto"    # auto | summer | winter
weather = "auto"   # auto | map | fine | cloudy | rain | snow | rain_later | snow_later
rain = "game"      # game | drizzle | light | moderate | heavy | storm
snow = "game"      # game | flurries | light | moderate | heavy | blizzard
```

A line that is not there is the first choice of its line, so no table is needed. The overlay has a page for these five; `0` saves them to
`config.toml` and drops its comments.

- `time`: day or night stays the menu's choice with `"game"`.
- `season`: `"auto"` follows the month: winter from November to March. For a home team south of the equator (by `map_places.csv`) the month is
  half a year later. Snow always sets winter.
- `weather = "auto"` is the [real weather](#real-weather), else the [climate](#climate).
- `"map"` rolls the weather from the weights of the competition in `map_competitions.csv`, in the mod folder: lines of `tournament;` and then
  the weights for summer fine; cloudy; rain; winter fine; cloudy; rain; snow. It is the file of the sider weather module, so existing files work;
  this plugin brings none. A competition that is not listed has the climate. The file is read when the game starts.
- `"rain_later"` kicks off overcast and dry, and it starts to rain at a minute the engine picks. `"snow_later"` is the same for snow, in winter.
  The picture follows at once, or where the game's threads do not allow that yet, as soon as they do, at the latest at the next change of camera; `sea.log` says which.

The engine holds what falls for the whole match: the game's own later rain (30 in 100) is switched off. If Sea or the plugin does not find the
game's code for that, the game keeps its chance, and `sea.log` says so. If another mod's rule won and the game has another weather than the
engine chose, the engine changes nothing in that match and publishes what the game has. A mod that should win goes before this one in `mods`.
Leave the Luau mod `weather` out of `mods`: both set the weather. A setting the engine wrote stays until the game's menu sets it again.

### Climate

Without a real weather (no connection, a late answer, or a home team without a town) the engine makes one for a temperate European climate:
temperature, humidity, pressure, cloud, wind with gusts and its direction, rain or snow (snow only from November to March), how hard, and the
minutes it starts and stops. Thunderstorms come from May to September. The month is that of `date` in `config.toml`, else of the career (with
the mod `matchday`), else of today. Each match gets a new one.

### Real weather

With `weather = "auto"` the engine takes the weather that was at the home team's town: at the hour of the career's fixture, else at 15:00 by
day and 20:00 by night. Rain or snow starts and stops during the match at the minute it did there, with 15 minutes of half time counted. For
central Europe, France, northern Italy and North America the data knows the quarter of an hour. Elsewhere it knows the hour, and the moment
inside it is made up. Its strength is the one of the wettest quarter of the match, for rain or snow, and stays the same. Temperature, humidity, pressure, cloud
and wind follow the match through the hours of Kick Off and the two after it.

The wind blows from the real direction, and its gusts reach the real ones. Which way a stadium faces is not known: the engine takes the length
of the pitch as north to south (`x` towards north, `z` towards east). A `wind` given as a number in `config.toml` still wins. Thunderstorms are
known from 2022 on.

- Where: `map_places.csv` in the mod folder, one row per team. It lists the top clubs of England, Italy, Spain, Germany and France.
- When: `date = "2026-01-17"` at the top of `config.toml`, else the date of the career (with the mod `matchday`), else today. A day the archive
  does not have yet, such as one of a career in the future, is read from the latest year that has it.
- The answer takes a second or two. Kick Off sooner, and the match has the climate's weather. Answers are kept in `cache/`.

Weather data by [Open-Meteo.com](https://open-meteo.com) ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)) (from 2022 its
historical forecasts, before that its archive),
free for non-commercial use. Only the town's coordinates and the date are sent, over plain HTTP.

### How hard it rains

`rain` changes the number of drops and how opaque they are, and `storm` also how fast they fall. `"game"` with `weather = "auto"` or `"map"`
follows the engine's weather, which never takes the game's own rain (for a real one: under 0.5 mm in the hour drizzle, under 2.5 light, under
7.6 moderate, above that heavy; a thunderstorm is storm). With a weather chosen by hand, `"game"` is the game's own rain. Snow has [its own line](#how-hard-it-snows).

| `rain` | drops | opacity, times the game's |
|---|---|---|
| `drizzle` | 100 | 1.0 |
| `light` | 250 | 1.4 |
| `moderate` | 500 | 1.8 |
| `heavy` | 1000 | 2.3 |
| `storm` | 2000 | 3.0, and the drops fall 1.3 times as fast |

The drops are drawn with the game's own textures. The plugin's textures are an option: `texture = true` or one of the texture numbers in
[`[rain]`](#rain). They are soft upright streaks in one light colour, from a light grey that is sparse and short (`drizzle`) to a near white
that is dense and long (`storm`), and show more by day than the game's dark grey ones. A texture that another mod serves is left to it.

The plugin reads each stadium's rain effect from the game's `Data` folder, or takes the file another mod serves for it, and writes a changed
copy to `content/rain/` in its own folder. A pack that does not check out stays as it is (`sea.log` says how many, and why).

### How hard it snows

`snow` changes the number, size, opacity and fall speed of the game's flakes. `"game"` with `weather = "auto"` or `"map"` follows the
engine's weather (for a real one: under 0.2 cm in the hour flurries, under 0.5 light, under 1.5 moderate, under 3 heavy, above that
blizzard). With a weather chosen by hand, `"game"` is the game's own snow.

| `snow` | flakes | size | opacity | fall speed |
|---|---|---|---|---|
| the game's | 1000 | 0.04 | 1.17 | 3.0 |
| `flurries` | 300 | 0.030 | 1.2 | 2.5 |
| `light` | 700 | 0.035 | 1.3 | 2.8 |
| `moderate` | 1500 | 0.040 | 1.4 | 3.0 |
| `heavy` | 3000 | 0.045 | 1.5 | 3.4 |
| `blizzard` | 6000 | 0.050 | 1.6 | 5.0 |

The flakes are drawn with the game's own textures. The plugin's textures are an option: `texture = true` or one of the texture numbers in
`[snow]`. They go from small single grains for flurries up to large loose clumps for a blizzard, with faint flecks on the lens and slanted
strokes in a blizzard. The game takes the flakes' numbers when it loads a stadium, so a change in the overlay shows from the
next one.

`[snow]` sets numbers by hand: `count` (1 to 16383), `size`, `opacity`, `speed`; `texture` (as in `[rain]`), `texture_colour` (0 to 255),
`texture_size` (radius of a flake, 1 to 20 pixels of 64), `texture_grains` (1 to 32), `screen_texture_colour`, `screen_texture_share` (0 to 1),
`screen_texture_size` (radius of a fleck, 1 to 32 pixels) and `screen_texture_strokes` (part of the flecks that are strokes, 0 to 1).

## Coming and going

Rain and snow that start or stop during a match fade over `fade` seconds of play (`[params]`, 0 to 600, `"auto"` is 20; 0 is at once). It stands
still in a pause. The state at the start of a half is there at once, and so is it after a restart. The plugin multiplies the game's opacity while
it draws and puts it back after. If Sea or the plugin does not find the game's code, the change is at once, and `sea.log` says so.

## Numbers

`[params]` sets numbers in place of the presets, also past what the game has. Each is `"auto"` or a number.

| Key | | `"auto"` |
|---|---|---|
| `rain_drops` | drops in the air, 1 to 16383 | by `rain` |
| `rain_alpha` | factor on the opacity of the drops | by `rain` |
| `flash` | light a flash adds at its brightest, in parts of the light there | 1.25 |
| `thunder_min`, `thunder_max` | seconds between two flashes | 25, 90 |
| `thunder_volume` | 0 to 1 | 1 |
| `grip`, `skid`, `roll`, `bounce`, `bite`, `spin_decay` | factors of [the pitch](#the-pitch) | by the weather |
| `puddles` | standing water, 0 to 1 | by the rain |
| `fade` | seconds of play over which rain and snow [come and go](#coming-and-going), 0 to 600 | 20 |

`wind` at the top of the file has no limit either. Refused, with a line in `sea.log`, are numbers in `[params]` that are negative or not finite,
and more than 16383 drops or none: the game's buffers break beyond that. An opacity ends at 255, the volume of Sea ends at 1. Flashes are never
less than 1 second apart. Very high numbers are untried, and may cost frames or look wrong.

### `[rain]`

Every number of the rain effect, under the name the game gives it, written as it is. What is not listed keeps the preset's number, or the
game's. It applies to rain; snow has [`[snow]`](#how-hard-it-snows).

```toml
[rain]
near_zone_speed = 150
width = 2.5
```

| Keys | |
|---|---|
| `num_unit` | drops, 1 to 16383; wins over `rain_drops` |
| `fov`, `width`, `height`, `fade_limit`, `fade_speed` | of the drops; `fade_speed` is a whole number |
| `near_zone_speed`, `near_zone_dist`, `near_zone_area_x`, `near_zone_area_z` | the drops close to the camera |
| `far_zone_speed`, `far_zone_dist`, `far_zone_area_x`, `far_zone_area_z` | the drops further away |
| `screen_dist`, `screen_speed_u_0`, `screen_speed_v_0`, `screen_wrap_rate_u_0`, `screen_wrap_rate_v_0`, and the same with `_1` | the two layers on the lens |
| `texture` | `true`: the plugin's textures; `false`: always the game's; not listed: the game's, unless a texture number is set |
| `texture_colour`, `texture_share`, `texture_length` | the drops' texture: grey 0 to 255, part of it the streaks cover 0 to 1, their mean length in pixels up to 1024 |
| `screen_texture_colour`, `screen_texture_share`, `screen_texture_length` | the same for the lens |

What the game does with numbers far from its own is untried.

## Lightning and thunder

In a storm (`rain = "storm"`, or a thunderstorm of the engine's weather) a lightning lights up the scene now and then, while the clock of a
period runs and it rains. About one in three is near, two in five at a middle distance, one in four far, and `sea.log` says which. Its thunder follows after half a second to 6 seconds. Close by it is a loud crack and a bright flash, far away a soft
rumble and a faint one. There is no bolt in the sky. The volume is not the game's, and the plugin cannot see a pause or a replay.

A flash is under a second and has two strokes, and no number changes that: more flashes can cause seizures. It lights the pitch, the players
and the sky, not the scoreboard. To turn either off, for example when flashes of light are bad for you:

```toml
[storm]
thunder = false
lightning = false
```

## The values

Each value in `config.toml` is `"auto"`, a number, or not there. A value that is not there is not published: a mod that reads it then uses its
own setting. The weather values are those of a match: before teams are chosen they are not set. `overlay = true` shows the values in the overlay.

Plugins read the [shared block](../../docs/PLUGINS.md#shared-values) `sea:env`. A value that is not set is `NaN`.

| Place | Name | |
|---|---|---|
| 0, 1 | `wind_x`, `wind_z` | m/s, with gusts, the way it blows; x runs from goal to goal, z across the pitch |
| 2 | `wind` | m/s, without gusts |
| 3 | `temperature` | degrees C |
| 4 | `humidity` | percent |
| 5 | `pressure` | hPa |
| 6 | `air_density` | kg/m³ |
| 7, 8 | `rain`, `snow` | 0 to 1, how much of it falls now: 0 or 1, and between them while it [comes or goes](#coming-and-going) |
| 9 | `wetness` | of the pitch, 0 to 1: rain fills it in about 10 minutes of the match, sooner when it pours, snow brings it to 0.5, it dries in about an hour, to 0.5 with a wet pitch setting |
| 10 | `cloud` | 0 to 1 |
| 11 | `night` | 0 or 1 |
| 12 | `altitude` | metres, only for a stadium listed under `[altitude]` |
| 13 | `seed` | a whole number that is new each match |
| 14, 15 | `grass_length`, `pitch_condition` | the settings of the match: grass 0 long, 1 normal, 2 short; pitch 0 dry, 1 normal, 2 wet |
| 16 to 21 | `grip`, `skid`, `roll`, `bounce`, `bite`, `spin_decay` | factors of [the pitch](#the-pitch), 1 on a dry pitch in mild weather |
| 22 | `puddles` | standing water, 0 none to 1 |

### The pitch

For mods that move the ball: the engine gives numbers and moves no ball itself. A mod multiplies its own number by a factor, so without an
engine `get_or` 1 is right. The factors are starting values, estimates that no match has tuned yet. Between them they go evenly with
`wetness`, under snow up to the 0.5 that snow brings.

| | `grip` | `skid` | `roll` | `bounce` | `bite` | `spin_decay` |
|---|---|---|---|---|---|---|
| soaked (`wetness` 1) | 0.75 | 1.30 | 0.92 | 0.95 | 0.75 | 1.10 while it rains |
| snow on the ground | 0.85 | 0.80 | 1.50 | 0.75 | 1.10 | 1.05 while it snows |
| below 0 degrees C and dry | 0.85 | 1.10 | 0.95 | 1.10 | 0.85 | 1 |

- They say what the weather does and nothing else. What the game changes by itself in rain and with the length of the grass is not in them, so
  a mod with its own factor for a wet pitch takes one of the two, not both.
- `spin_decay` also goes with `air_density` over 1.225, and follows rain and snow as they come and go.
- Each stadium has its own `grip`, `skid` and `roll`, up to 6 % away, the same every time.
- `puddles` rises while it pours (`heavy` or `storm`) on a soaked pitch, from 0 to 1 in about 20 minutes of the match, and is gone about 25
  minutes after that ends.
- Where the water stands is `sea_sdk::env::puddle_depth(seed, puddles, x, z)`: the same in every mod. The picture of the pitch does not show it.
- Each factor and `puddles` can be set by hand in `[params]`; `puddles` is 0 to 1.

A weather or a strength picked by hand with `rain` or `snow` has a typical wind when the engine makes the weather: rain 3, 4, 6, 9 and 15 m/s
from `drizzle` to `storm`, snow 2, 3, 5, 8 and 16 from `flurries` to `blizzard`. A `wind` given as a number wins.

Scripts listen to the message [`sea:env`](../../docs/SCRIPTING.md#messages-and-calls). It is a table with the names above, without `wind_x` and
`wind_z`, without what is not set, and rounded. It is sent at once for rain, snow, the seed or a new match, else at most every 5 seconds:

```luau
ctx.on("sea:env", function(env)
    ctx.log("wind " .. (env.wind or 0))
end)
```

## Seen in the game

Real rain, and a dry first half with rain from the second, have been seen with `environment`. The plan by the minute, the values
that change, the fade and the snow by strength have been seen too (2026-12-31, mock data). `organic-aero` used the values of the pitch for one storm match, without an
error; how the ball feels with them is still to be judged. The climate and the numbers of `[params]` are not yet seen in the game.

What is known and not built yet, such as puddles you can see, clouds that move and slanted rain, is in the repository's [notes](../../NOTES.md#weather).

## Port notice

This is a port, written anew, of the ideas of the **WeatherConditions** work by Baris and sltpn3, and of the weather settings by
zlac. No code and no texts of theirs are in it. We found no written permission from the authors. Sorry about that. If
you are one of them and want credit changed or this gone, write to <https://github.com/brilyyy>.
