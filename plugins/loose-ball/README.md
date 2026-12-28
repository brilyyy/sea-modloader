# loose-ball

Players fight for a loose ball instead of watching one man collect it.
This is a port of the mod Loose Ball 3.9 by **bobbitozx** to a native plugin ([what that means](../../docs/PLUGINS.md)).
It works only with the one game build Sea knows. Another build is refused.

## Install

Build it (see [PLUGINS](../../docs/PLUGINS.md#build-and-enable)). Copy `loose_ball.dll` to `sea/mods/loose-ball/plugin.dll` and
[`config.toml`](config.toml) next to it. Add `"native:loose-ball"` to `mods` in `sea/sea.toml`. It needs Sea 0.23.0.

If you also use sider, remove `loose_ball.lua` there. Otherwise both send players.

## What it changes

- On a loose ball, the first player who can reach it goes, when his team would only watch.
- The last defender and the striker can stay in place, and a ball that rolls out to the team's own benefit is left alone.
- The keeper comes out when he is clearly first to the ball.
- On a ground pass, one opponent goes to cut it if he can be there before the receiver.

If something else already changed that part of the game's code, the plugin refuses to load and changes nothing.

## Settings

Open the overlay with Space. The keys below are the ones Sea has [by default](../../docs/SCRIPTING.md#keys-of-an-open-page).

| Key | |
|---|---|
| I, K or 6, 7 | row |
| J, L or 8, 9 | -1, +1 |
| H, Y | -5, +5 |
| N, M | off, on |
| 0 or Enter | save to `config.toml`. Without it a change lasts until the game ends |
| T | a test: each pass gets either the game's own choice or the plugin's, and the results are counted in `loose_ball_test.toml` |
| D | detailed records in `sea/sea.log` |

The page also counts the passes that were cut. Some values in `config.toml` are fixed, as in the original.

## Tests

`cargo test -p loose-ball`. With `LOOSE_BALL_LUA` (the original script) and `luajit`, `-- --include-ignored` also compares the rows and values of the page with the original.

## Credits

[Loose Ball](https://evoweb.uk/threads/loose-ball-a-smarter-ai-who-fights-for-the-ball-an-attempt-to-remove-the-magnetization-where-one-player-gets-the-ball-and-the-other-just-watches.108470/) is by **bobbitozx**, and this port is shared with their permission. The code and the texts here are
new, and the original script is not included. If you like it, support the original work at
[ko-fi.com/immersivereality](https://ko-fi.com/immersivereality). Something wrong with this port, or a question about it? Contact
[brilyyy](https://github.com/brilyyy).
