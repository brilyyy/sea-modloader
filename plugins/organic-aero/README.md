# organic-aero

Kicks vary a little, and the ball flies, curls, drops and bounces more like a real one.
This is a port of the mods Organic Ball 0.36 and Organic Aero 0.42 by **bobbitozx** to one native plugin ([what that means](../../docs/PLUGINS.md)).
It works only with the one game build Sea knows. Another build is refused.

## Install

Build it (see [PLUGINS](../../docs/PLUGINS.md#build-and-enable)). Copy `organic_aero.dll` to `sea/mods/organic-aero/plugin.dll` and
[`config.toml`](config.toml) next to it. Add `"native:organic-aero"` to `mods` in `sea/sea.toml`. It needs Sea 0.23.0.

If you also use sider, remove `organic_ball.lua` and `organic_aero.lua` there. Otherwise both change the ball.

## What it changes

- **The kick**: small differences in speed and direction, the speed of ground passes (dry and in rain), and other ball values each match.
- **The flight**: the drag of a real match ball, curl, late bend, knuckle balls, spin that fades, and wind.
- **The bounce**: grip and skid of the pitch, backspin that bites, and a wet pitch in rain.
- **Contacts**: how the ball comes off a body, a soft touch and the hands of the keeper.
- **The net**: softer. If another mod changes the net, this part turns itself off and says why in `sea/sea.log`.

## Settings

Open the overlay with Space. The plugin has two lists, ORGANIC BALL and ORGANIC AERO, and `B` goes from one to the other. The keys below are
the ones Sea has [by default](../../docs/SCRIPTING.md#keys-of-an-open-page).

| Key | |
|---|---|
| I, K or 6, 7 | row |
| J, L or 8, 9 | -1, +1 |
| H, Y | big step |
| N, M | off, on |
| 0 or Enter | save. Every change is also saved at once |

The plugin writes `config.toml` itself. When you update the mod, keep your own file.

## With the mod environment

If [`environment`](../environment/README.md) is on too, both use the same weather. What it publishes replaces the settings here:

| Value | |
|---|---|
| wind | in place of the row Wind, up to 10 m/s |
| air density | the drag of a real ball, and the curl: thin air slows and bends the ball less |
| wetness | a wet or dry pitch, while the row Wet grass is on automatic. Rain that starts during the match still counts |
| seed | the ball of the match: the same seed gives the same ball |

What it does not publish stays as set here. `environment = false` in `config.toml` turns all of this off. The top of the ORGANIC AERO list
shows when the wind and the air come from there.

## Limits

- Exact flights, the keeper and long sessions are not checked in every situation. Tell us what looks wrong.
- Some values in `config.toml` are fixed, as in the original. Another value is logged and not used.
- The keys that switched the original on and off without its menu are not here.

## Tests

`cargo test -p organic-aero`. With `SEA_ORIGINAL` (an unchanged `FL_2027.exe`), `ORGANIC_LUA` (the folder of the two original scripts) and
`luajit`, `-- --include-ignored` also checks the hook sites and compares the rows and values of both lists with the originals.

## Credits

[Organic Ball and Organic Aero](https://evoweb.uk/threads/update-3-0-live-random-deflections-and-soft-touch-organic-ball-organic-aero-a-new-ball-physics-system-for-pes-2021-fl-2026-27.108353/) are by **bobbitozx**, and this port is shared with their permission. The code and the texts here are new, and
the original scripts are not included. If you like it, support the original work at
[ko-fi.com/immersivereality](https://ko-fi.com/immersivereality). Something wrong with this port, or a question about it? Contact
[brilyyy](https://github.com/brilyyy).
