# Changelog

What changed in each version of Sea, newest first. All of these are previews.

## 0.25.0 (2026-12-31)

The weather of a match can be the real one, and it can change while you play.

### New

- The plugin [weather-engine](plugins/weather-engine/README.md) chooses the weather of every match. It takes the real weather of the home team's town on the date of the match, from Open-Meteo, else that of a temperate climate. Rain and snow start and stop during the match, the pitch gets wet and dries, and temperature and wind change.
- The same plugin sets how hard it rains and snows, fades rain and snow in and out, takes numbers past the game's own, and a storm has lightning and thunder.
- `sea:env`: one name for the weather that mods share, as a shared block and a message, with the grip, skid, roll, bounce, spin and puddles of the pitch. A weather engine fills it. Without one it is empty, and every mod uses its own settings.
- [`when.time`](docs/SCRIPTING.md#matching-a-rule) for game rules, and the weathers `"rain_later"` and `"snow_later"`.
- The editor types know every field of a game rule, also those of 0.24.0.

### Changed

- The plugin `environment` is now `weather-engine`: see its [page](plugins/weather-engine/README.md) for how to move. `environment:env` is gone.
- [organic-aero](plugins/organic-aero/README.md) follows the weather engine: wind, air, the pitch, spin and puddles. The numbers of the original are not changed, and the picture does not show the puddles yet.

## 0.24.1 (2026-12-29)

Change game settings in `sea.toml` without opening `Settings.exe`. Your `settings.dat` stays untouched.

### New

- [Game settings](docs/GUIDE.md#game-settings) in `sea.toml` for resolution, fullscreen, HDR, gameplay and replay FPS, VSync and XInput. Run the new `sea-patcher.exe install` once to upgrade the startup patch.

### Fixed

- The Sea badge now disappears when you confirm the title screen with the keyboard or controller. You can still open the overlay with Space.

## 0.24.0 (2026-12-29)

Game rules can tell exhibitions from competitions, and can follow the stadium menu.

### New

- [`when.competition` and `when.choice`](docs/SCRIPTING.md#matching-a-rule) for game rules: a match of a competition or not, and `"home"`, `"random"` or `"fixed"` in the stadium menu.
- The plugin [environment](plugins/weather-engine/README.md) can set the time, season and weather of a match, with weights per competition.

### Changed

- The `game rule:` line in `sea.log` ends with what the stadium menu said.

## 0.23.0 (2026-12-29)

A plugin that does not run is shown on screen, and a refused plugin leaves no changed code behind.

### New

- The bar at the start of the game names the plugins that are off, such as `Sea 0.23.0 | off: my-plugin`. While there are any, the overlay has a last page that lists them.
- [`{key:Up}`](docs/SCRIPTING.md#keys-of-an-open-page) in the text of an overlay page shows the key the player presses for `Up`.
- [`Host::patch` and `Host::near`](docs/PLUGINS.md#memory-services-unsafe) for plugins (plugin ABI 1.5, `sea-sdk` 0.3.0): change code that `hook` cannot, with the other threads suspended.
- `sea-sdk` 0.4.0 has helpers for plugins: [calls and memory](docs/PLUGINS.md#memory-services-unsafe), and [a page of settings](docs/PLUGINS.md#a-page-of-settings).
- The plugin [organic-aero](plugins/organic-aero/README.md): kicks, flight and bounce more like a real ball. A port of Organic Ball and Organic Aero by bobbitozx, with their permission.
- The plugin [loose-ball](plugins/loose-ball/README.md): players fight for a loose ball. A port of Loose Ball by bobbitozx, with their permission.
- `just wine-test` runs the examples of `sea-core` in Wine.

### Changed

- When a plugin is refused, Sea takes back what it changed with `hook` and `patch`.
- The hint under a `ctx.settings` list names the player's own keys, by default `I/K choose, J/L change`.

## 0.22.0 (2026-12-29)

Native plugins can share values that hooks read, a new plugin publishes the weather, and the overlay has new keys.

### New

- [Shared values](docs/PLUGINS.md#shared-values) for plugins (plugin ABI 1.4, `sea-sdk` 0.2.0): one plugin publishes numbers, others read them, also from a hook.
- The plugin [environment](plugins/weather-engine/README.md) publishes wind, temperature, air density, wetness and more, as shared values and as a message for scripts.
- `match_info` has `grass` and `pitch`: the grass length and pitch condition of the match, for scripts and plugins.
- A small bar with the logo and `Sea 0.22.0` shows from the start of the game until the first kickoff, when a script or plugin is active.
- `[sea.overlay] prev`, `next` and `remap` in `sea.toml`, and the standard keys `Nav` with `Host::bind_nav` and `Host::typing` in `sea-sdk`.

### Changed

- **The overlay keys.** Space opens and closes the overlay (before: F1 went through the pages), U and O change the page, and while a page is open I J K L move instead of the arrows; Y H are PageUp and PageDown, N is Minus and M is Home. A `sea.toml` with `key = "F1"` keeps F1 for opening; [the old keys](docs/SCRIPTING.md#keys-of-an-open-page) can all be set back.

### Fixed

- A hook is no longer refused at random (os error 87 or 5) when a thread of the game ends while Sea stops the threads to install it.

## 0.21.0 (2026-12-28)

Mods can change individual shaders in the same pack and adjust menu layouts. Restart the game after either change.

### New

- [`ctx.ui.move` and `ctx.ui.scale`](docs/SCRIPTING.md#changing-a-menu-layout) adjust existing menu objects. Use `sea-ui list` to find targets.
- [`ctx.shader`](docs/SCRIPTING.md#replacing-a-shader) replaces a vertex or pixel shader with a compiled `.cso` file or `.hlsl` source. Sea compiles the source at startup and caches the result.
- `sea-shader` lists the game's shaders, extracts one by name, checks a replacement or writes an HLSL starting point to a new file with `skeleton`.

### Changed

- Sea keeps its shader packs in `sea/cache/.shaders/`. Menu edits go in `sea/cache/.ui/`. The first folder of a mod id can no longer be `.shaders` or `.ui`.

## 0.20.0 (2026-12-27)

Overlay appearance can be tuned, and images can be hidden without removing them.

### New

- `[sea.overlay] opacity` sets the opacity of the overlay panel and its images, from 0 to 1. Default 1.
- `[sea.overlay] image.enable = false` turns image drawing off while the text panel stays on. Default true.
- `ctx.overlay.image(path, { enable = false })` keeps an image loaded and placed but hidden. Plugins get the same `Image::enable` field (plugin ABI 1.3).

## 0.19.0 (2026-12-27)

The folder for your files has a clearer name.

### Changed

- The folder `livecpk` of a mod is now called [`replace_cpk`](docs/GUIDE.md#your-first-mod), and `[sea.livecpk]` in `sea.toml` is now
  [`[sea.replace_cpk]`](docs/GUIDE.md#seatoml). The old names still work. If a mod has both folders, the file in `replace_cpk` wins.
- In `sea.log`, the lines about replaced files start with `replace_cpk`.
- `sea-patcher.exe` says in plain words why it did nothing.

### Fixed

- A `main.luau` saved as "UTF-8 with BOM", as Notepad can do, now runs. Before, it stopped with a syntax error.

## 0.18.1 (2026-12-26)

Sea runs on the original exe.

### Fixed

- Sea accepts the game's own `FL_2027.exe`. Before, it only knew the copy changed by SkillMod.
- Waiting for the disk no longer counts against a script's 50 ms. A busy disk could stop a callback halfway and leave only some of its files replaced.
  The free time is [up to 2 seconds per callback](docs/SCRIPTING.md#how-scripts-run).

## 0.18.0 (2026-12-25)

Mods can talk to each other, make files and show their own settings page.

### New

- [`ctx.provide`](docs/SCRIPTING.md#files-made-by-the-script) replaces a game file with data that the script made.
- [`ctx.served`](docs/SCRIPTING.md#reading-what-is-served) reads the file that other mods give the game.
- [`ctx.settings`](docs/SCRIPTING.md#settings-page) puts sliders, toggles and choices on the mod's overlay page.
- [Messages and calls](docs/SCRIPTING.md#messages-and-calls) between scripts, plugins and mods.
- [`require`](docs/SCRIPTING.md#modules) splits a script over several files.
- [Type definitions](docs/SCRIPTING.md#editor-support), so your editor can check a script.
- [Plugins](docs/PLUGINS.md#services) get the score, the kits, sound, saved values and the game rules. This is plugin ABI 1.2.

## 0.17.2 (2026-12-25)

### Fixed

- A replaced file loads even if its path on the disk has letters outside ASCII, such as é.

## 0.17.1 (2026-12-25)

### New

- Four more [key names](docs/SCRIPTING.md#overlay-keys-and-saved-values): `Enter`, `Escape`, `Backspace` and `Minus`.

## 0.17.0 (2026-12-25)

One rule can cover many folders, and plugins see more of the match.

### New

- A [rewrite rule](docs/SCRIPTING.md#replacing-a-file) can have `*` in place of one folder.
- `ctx.overlay.is_open` tells a script whether its page is on the screen.
- [Plugins](docs/PLUGINS.md#services) can show images and ask which file the game would get without them. They also get the stage, season, time and weather.
  This is plugin ABI 1.1. Older plugins still load.

## 0.16.2 (2026-12-25)

### Fixed

- Replaced stadiums such as Old Trafford are no longer black. The game got the size of the new file but the data of the old one.

## 0.16.1 (2026-12-25)

### New

- [`pretend`](docs/SCRIPTING.md#match-information) in `sea.toml` shows mods an exhibition as another match. You can test a mod for a cup final without playing the cup.

## 0.16.0 (2026-12-25)

### New

- [Match information](docs/SCRIPTING.md#match-information) has the season, time and weather.
- A [game rule](docs/SCRIPTING.md#game-rules) can ask for a stage, such as only the final.

## 0.15.3 (2026-12-25)

### Faster

- A [mounted folder](docs/SCRIPTING.md#mounting-a-folder) is read only where the game asks for a file. It can hold any number of files. The limit was 20,000.

## 0.15.2 (2026-12-25)

### New

- The overlay key always shows something: a small bar with Sea's logo and version. Before, nothing happened if no mod had text.
- The overlay uses Cascadia Mono, which comes with Sea.
- `Space` is a key name.

## 0.15.1 (2026-12-24)

### Faster

- Sea no longer scans the LiveCPK folders at the start. It reads a folder when the game first asks for a file in it.
- A replaced file is opened once, not twice.
- The DLLs are smaller.

## 0.15.0 (2026-12-24)

One list for all mods.

### Changed

- [`sea.toml`](docs/GUIDE.md#seatoml) has everything under `[sea]`.
- Mods and plugins share the list `mods`. Write `native:` before a name to let its plugin run.

### New

- Sea logs a warning if `sea.toml` was written for another version.

## 0.14.0 (2026-12-24)

### New

- [`ctx.toml`](docs/SCRIPTING.md#files-and-settings) reads a TOML file of the mod.

## 0.13.0 (2026-12-24)

### New

- [`ctx.game.video`](docs/SCRIPTING.md#competition-videos) picks the video before a match of a league or cup. We haven't seen it in the game yet.

## 0.12.0 (2026-12-24)

### New

- A [game rule](docs/SCRIPTING.md#game-rules) can ask for a season, and can set the weather to cloudy.
- The plugin [skip-intro](plugins/skip-intro/README.md) skips the logos, the opening movie and the title screen.

## 0.11.0 (2026-12-24)

### New

- [`ctx.sound`](docs/SCRIPTING.md#images-and-sound) plays MP3 files as well as WAV, and can fade out.

## 0.10.0 (2026-12-24)

### New

- [`ctx.game.uniform`](docs/SCRIPTING.md#sleeve-badges-and-the-armband) sets the sleeve badges of both teams and the UEFA armband.

### Fixed

- A file larger than the original is no longer cut off. The game could load forever.

## 0.9.0 (2026-12-24)

The first version with a number.

### New

- Files in a mod folder replace the ones in the CPK archives, while the game runs.
- Luau scripts in a sandbox. Saving a script reloads it.
- Scripts can see the teams, the score and the clock, and change the stadium, weather, kits and camera.
- Text, images, sounds, keys and controller buttons for scripts.
- Native plugins in Rust.
- `sea-patcher.exe` adds Sea to the game's exe, and takes it out again.
