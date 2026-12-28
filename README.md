<p align="center"><img src="docs/assets/banner.svg" alt="Sea. Endless modding possibilities."></p>

<p align="center">
  <b>A mod loader for FL_2027</b> (based on PES 2021).<br>
  A mod is a folder with files, a script or both. Your CPK archives stay as they are.
</p>

<p align="center">
  <a href="https://github.com/brilyyy/sea-modloader/releases"><img src="https://img.shields.io/github/v/release/brilyyy/sea-modloader?include_prereleases&label=preview&color=137A8C&labelColor=0C2A3A" alt="Newest preview"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-3FB6B2?labelColor=0C2A3A" alt="License: GPL 3.0"></a>
  <a href="docs/GUIDE.md#credits-and-license"><img src="https://img.shields.io/badge/your_mods-any_license-FFC94D?labelColor=0C2A3A" alt="Your mods: any license"></a>
</p>

<p align="center">
  <a href="https://github.com/brilyyy/sea-modloader/releases"><b>Download</b></a> ·
  <a href="docs/GUIDE.md"><b>Guide</b></a> ·
  <a href="docs/SCRIPTING.md"><b>Scripting</b></a> ·
  <a href="docs/PLUGINS.md"><b>Plugins</b></a> ·
  <a href="CHANGELOG.md"><b>Changelog</b></a>
</p>

> [!WARNING]
> **Sea is a preview, and we need Windows testers.** It has only run on macOS through Wine. We saw one crash after full time and don't know the cause.
> Keep a copy of your saves, and do not use Sea online. If you try it on Windows, [tell us how it went](https://github.com/brilyyy/sea-modloader/issues).

## What you can do

| You want to | With Sea |
|---|---|
| 👕 Change a kit, face or ball | Put the file in a folder. No repacking, and no restart when you edit it |
| ❄️ Play in the snow at one club's home | Write one line in a script |
| ⚽ Show the score, a picture or play a sound | A script hears every goal and every minute |
| 🤖 Let an agent write the mod | Tell it to read [`AGENTS.md`](starter/sea/AGENTS.md) in the `sea` folder |
| 🔧 Go where a script can't | Write a plugin in Rust |

Scripts run in a sandbox. If one fails, Sea stops that script and the game goes on. Plugins have full access, so you turn on each one yourself.

## Install

1. Close the game. Unzip the [download](https://github.com/brilyyy/sea-modloader/releases) next to `FL_2027.exe`.
2. Open that folder in File Explorer, type `cmd` in the address bar and press Enter. Run `sea-patcher.exe install`. It keeps a copy of the original exe.
3. Start the game and press **Space**. You see the Sea logo.

Sea works with one build of the game. [The guide](docs/GUIDE.md#install) says which one, and how to remove Sea.

## Your first mod

Save this as `sea/mods/my-mod/main.luau`:

```luau
return {
    init = function(ctx)
        -- Team 101 plays its home matches at night, in the snow.
        ctx.game.rule({ home = 101 }, { time = "night", weather = "snow" })

        -- Space shows the score.
        ctx.on("score", function(s)
            ctx.overlay.text(if s.home then `{s.home} - {s.away}` else nil)
        end)
    end,
}
```

Write `mods = ["my-mod"]` in `sea/sea.toml` and restart the game. From then on, each time you save the script, Sea reloads it while you play.

## Is it fast?

In the same match with the same mods, the frame rate is the same as with sider 7.4.1. With files only, the match loads in 22.7 s instead of 26.4 s. sider uses a
little less CPU. All of it was measured on a Mac through Wine: [the full benchmark](BENCHMARK.md).

## More

- [Guide](docs/GUIDE.md): install, `sea.toml`, problems, building Sea
- [Scripting](docs/SCRIPTING.md) and [plugins](docs/PLUGINS.md): everything a mod can do, with examples
- [Contributing](CONTRIBUTING.md), [design](docs/DESIGN.md) and [game internals](docs/INTERNALS.md): for work on Sea itself

## License

Sea is under the [GPL 3.0 or later](LICENSE). Your mods can have [any license](docs/GUIDE.md#credits-and-license), also a closed one, and the SDK is MIT.

Sea is a fan project with no ties to Konami, and it contains no game files. [sider](https://github.com/pes-modding/sider7) inspired it.
