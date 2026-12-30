# Guide

Sea loads files, scripts and plugins into the game from plain folders. Your CPK archives stay as they are. When you change a mod's files,
you see the change without restarting the game.

> **Sea is a preview.** Sea has only run on macOS through Wine, not yet on real Windows.
> Leagues, cups and Master League are barely tested. Keep a copy of your saves.

## What it does

- **Files without repacking.** Put a file in a mod folder, using its game path. The game loads your file instead of the one in the CPK.
  Edits apply the next time the game loads the file. A new file is seen after a few seconds.
- **Luau scripts.** A script can react to the teams, the score and the clock. It can swap files per team, and change the stadium, weather,
  kits, camera, sleeve badges or competition videos. Each script runs in a sandbox. Saving it reloads it.
- **On screen.** Text pages, PNG images, sounds, keys and controller buttons for your scripts.
- **Shaders and menus.** A script can [replace single shaders](SCRIPTING.md#replacing-a-shader) and
  [move or scale menu objects](SCRIPTING.md#changing-a-menu-layout). Both need a game restart after a change.
- **Native plugins.** Rust DLLs for what a script cannot do. A plugin has full access to the game, so you turn on each one separately.

## Install

You need `FL_2027.exe`, in the one build Sea knows. It is 461,007,872 bytes, and its original SHA-256 is `ef263e85…a09642d1`.
Sea also accepts a copy whose import was changed by SkillMod.

1. Close the game. Download the zip from the [releases](https://github.com/brilyyy/sea-modloader/releases), and copy what is in it next to
   `FL_2027.exe`: the folder `sea` and `sea-patcher.exe`. If you update Sea, keep your own `sea/sea.toml`.
2. Open a terminal in the game's folder: in File Explorer, click the address bar, type `cmd` and press Enter. Run `sea-patcher.exe status`. For a fresh install it says `original`. If it says `sea-legacy`, run the new installer in step 3 to upgrade. If it says `sea-installed`, the patch is current. If it says `sider-installed`, restore the original exe first.
   Sea does not install over sider.
3. Run `sea-patcher.exe install`. It keeps the original as `FL_2027.exe.pre-sea`.
4. Start the game as usual. The file `sea/sea.log` shows whether Sea runs.

To remove it, run `sea-patcher.exe uninstall` and delete the `sea` folder.

**Do not use Sea online.** It cannot tell an online match from an offline one.

## Game settings

From Sea 0.24.1, run `sea-patcher.exe install` once with the new patcher, even if you already use Sea.
In `sea/sea.toml`, add this example and keep only the lines you want under `[settings]`.

```toml
[settings]
width = 1920
height = 1080
fullscreen = false
hdr = false
fps = 60
replay_fps = 60
vsync = 1
xinput = true
```

Restart the game. Sea changes only the in-memory copy. Remove a key to use the value from
`settings.dat` or the game's default again. The log says `settings: applied [settings] in memory` on success.
An unknown key or invalid value skips the entire table and leaves other Sea features alone.

Use a resolution your display supports (each dimension must be between 1 and 16384).
Gameplay and replay/demo FPS each take 30 or 60. VSync takes 0 (Off), 1 (On 1) or 2 (On 2).
Set `xinput` to false for DirectInput. This leaves controller mappings alone.

## Your first mod

A mod is a folder in `sea/mods`. All parts are optional:

```text
sea/
├── sea.dll
├── sea.toml          which mods are on
├── sea.log
└── mods/
    └── my-mod/
        ├── replace_cpk/  files under their game path, always on
        ├── content/      files a script picks
        ├── main.luau     the script
        ├── config.toml   its settings
        └── plugin.dll    a native plugin
```

To turn it on, edit `sea/sea.toml`, then restart the game:

```toml
[sea]
version = "0.25.0"
mods = ["my-mod"]
```

Then add a script at `sea/mods/my-mod/main.luau`:

```luau
return {
    init = function(ctx)
        -- Team 101 plays its home matches at night, in the snow.
        ctx.game.rule({ home = 101 }, { time = "night", weather = "snow" })

        ctx.on("score", function(s)
            ctx.overlay.text(if s.home then `{s.home} - {s.away}` else nil)
        end)
    end,
}
```

Press **Space** in the game to see the text.

A coding agent can write it for you. Start the agent in the `sea` folder and tell it to read [`AGENTS.md`](../starter/sea/AGENTS.md).

## Ready to use

| Plugin | |
|---|---|
| [`skip-intro`](../plugins/skip-intro/README.md) | no logos, opening movie or title screen |
| [`weather-engine`](../plugins/weather-engine/README.md) | real or made-up weather for every match, and wind, temperature and rain for other mods; build it from the source |
| [`organic-aero`](../plugins/organic-aero/README.md) | kicks, flight and bounce more like a real ball, by bobbitozx; build it from the source |
| [`loose-ball`](../plugins/loose-ball/README.md) | players fight for a loose ball, by bobbitozx; build it from the source |

Its `config.toml` has all its settings.

## `sea.toml`

| Setting | Default | Meaning |
|---|---|---|
| `[sea] version` | | the Sea version the file was written for. Another minor version logs a warning |
| `[sea] mods` | `[]` | active mods. If two change the same thing, the first one wins. `"native:<id>"` also lets the mod's `plugin.dll` run |
| `[sea.replace_cpk] enabled` | `true` | use the `replace_cpk` folders. Before Sea 0.19.0 they were called `livecpk`. That name still works, for the folder and for this table |
| `[sea.replace_cpk] roots` | `[]` | more folders of loose files, relative to the game folder, after all mods |
| `[sea.overlay] enabled`, `key`, `opacity`, `image.enable` | `true`, `"Space"`, `1.0`, `true` | the panel, the key that opens and closes it, the opacity of the panel and images, and whether images are drawn |
| `[sea.overlay] prev`, `next`, `remap` | `"U"`, `"O"`, I J K L to move | the keys of an [open page](SCRIPTING.md#keys-of-an-open-page) |
| `[sea.probe] cpk_prepare`, `match` | `false` | extra log lines for finding problems |
| `[sea.probe] pretend` | off | `{ tournament = 4, stage = 53 }` reports every exhibition to mods as a match of that tournament and stage, for trying mods |

Changes need a restart. If you make a mistake in this file, Sea writes it to `sea.log` and turns off only what that setting controls. The game keeps running.

## If something goes wrong

Look in `sea/sea.log`. `sea.prev.log` holds the session before it. After a crash, copy the log before you start the game again.
A line with `access violation` near the end shows where the crash happened. To play without mods, set `mods = []` under `[sea]`.

## Build

You need Rust and MinGW-w64. On macOS:

```sh
brew install mingw-w64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu -p sea-core -p sea-patcher
```

This makes `sea.dll` and `sea-patcher.exe` in `target/x86_64-pc-windows-gnu/release/`. Build a plugin the same way. For example,
`-p match-log` gives `match_log.dll`.

## Credits and license

[`organic-aero`](../plugins/organic-aero/README.md) is a port of [Organic Ball and Organic Aero](https://evoweb.uk/threads/update-3-0-live-random-deflections-and-soft-touch-organic-ball-organic-aero-a-new-ball-physics-system-for-pes-2021-fl-2026-27.108353/), and [`loose-ball`](../plugins/loose-ball/README.md) of
[Loose Ball](https://evoweb.uk/threads/loose-ball-a-smarter-ai-who-fights-for-the-ball-an-attempt-to-remove-the-magnetization-where-one-player-gets-the-ball-and-the-other-just-watches.108470/), both by bobbitozx and shared with their permission.

Sea was inspired by [sider](https://github.com/pes-modding/sider7). It shares no code with sider. Thanks to its authors.

Sea is a fan project. It is not affiliated with Konami and contains no game files.

The overlay draws its text in [Cascadia Mono](https://github.com/microsoft/cascadia-code). That font is under the SIL Open Font License 1.1
([license](../crates/sea-core/assets/cascadia-mono/LICENSE)). Sea uses it unchanged.

[Symphonia](https://github.com/pdeljanov/Symphonia) decodes MP3. It is under the [MPL 2.0](https://mozilla.org/MPL/2.0/). Sea uses it unchanged.

Sea is under the [GNU GPL, version 3 or later](../LICENSE). If you give out a changed Sea, you give out its source too.
Do you need Sea under other terms? Ask [brilyyy](https://github.com/brilyyy).

**Your mod can have any license you choose, also a closed one.** An [exception](../LICENSE-EXCEPTION.md) to the GPL says so.

| Your mod | Its license | What Sea asks of you |
|---|---|---|
| A Luau script | any | nothing |
| Files only, such as kits or faces | any, for what you made yourself | nothing |
| A native plugin made with `sea-sdk` | any | give the [MIT license text](../crates/sea-sdk/LICENSE) of the SDK along with it |
| Has code copied from Sea's GPL parts | GPL | give out its source |

These parts are under the MIT license, so you can copy from them: `crates/sea-sdk`, `plugins/match-log`, `starter/` and the code examples
in `docs/`.

Write the license of your mod in its folder. Without one, others may not share it or build on it. For game files, logos and the work of others,
you need the permission of their owners. Sea cannot give it.

### Say that it was made with Sea

When you share a mod, please say so in its README and on its download page. You don't have to, but it helps players find what they need to run it.
Copy the line that fits:

```md
Made for [Sea](https://github.com/brilyyy/sea-modloader), a mod loader for FL_2027.
Made with the [Sea SDK](https://github.com/brilyyy/sea-modloader), for native plugins in FL_2027.
```

This does not mean that Sea made or checked the mod. Please don't write it in a way that suggests so.
