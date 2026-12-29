# environment

Publishes the weather around the pitch, so that other mods can use the same wind, temperature and rain.
It is a native plugin ([what that means](../../docs/PLUGINS.md)). It changes nothing in the game by itself: a mod has to read the values,
as [`organic-aero`](../organic-aero/README.md#with-the-mod-environment) does.
The game is not known to have wind, so the plugin makes it up, anew for each match.

## Install

Build it (see [PLUGINS](../../docs/PLUGINS.md#build-and-enable)). Copy `environment.dll` to `sea/mods/environment/plugin.dll` and
[`config.toml`](config.toml) to `sea/mods/environment/config.toml`. Add `"native:environment"` to `mods` in `sea/sea.toml`.
It needs Sea 0.22.0.

## Settings

Each value in `config.toml` is `"auto"`, a number, or not there. A value that is not there is not published: a mod that reads it then
uses its own setting. Without `config.toml`, only `rain`, `snow` and `night` are published. `overlay = true` shows the values in the overlay.

## The values

Plugins read the [shared block](../../docs/PLUGINS.md#shared-values) `environment:env`. A value that is not set is `NaN`.

| Place | Name | |
|---|---|---|
| 0, 1 | `wind_x`, `wind_z` | m/s, with gusts; x runs from goal to goal, z across the pitch |
| 2 | `wind` | m/s, without gusts |
| 3 | `temperature` | degrees C |
| 4 | `humidity` | percent |
| 5 | `pressure` | hPa |
| 6 | `air_density` | kg/m³ |
| 7, 8 | `rain`, `snow` | 0 or 1, the weather setting of the match |
| 9 | `wetness` | of the pitch, 0 to 1: rain 1, snow or a wet pitch setting 0.5 |
| 10 | `cloud` | 0 to 1 |
| 11 | `night` | 0 or 1 |
| 12 | `altitude` | metres, only for a stadium listed under `[altitude]` |
| 13 | `seed` | a whole number that is new each match |
| 14, 15 | `grass_length`, `pitch_condition` | the settings of the match: grass 0 long, 1 normal, 2 short; pitch 0 dry, 1 normal, 2 wet |

Scripts listen to the message [`environment:env`](../../docs/SCRIPTING.md#messages-and-calls), sent when the match changes. It is a table
with the names above, without `wind_x` and `wind_z`, and without what is not set:

```luau
ctx.on("environment:env", function(env)
    ctx.log("wind " .. (env.wind or 0))
end)
```
