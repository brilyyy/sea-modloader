# Luau scripting

Put your script in `sea/mods/example/main.luau`. Then turn the mod on in `sea/sea.toml`:

```toml
[sea]
mods = ["example"]
```

Mods start and get events in list order. A mod can also have a `replace_cpk/` folder. Before Sea 0.19.0 its name was `livecpk/`, and that name still works. Scripts run even when `replace_cpk` is turned off.

A script returns a table. The table can have an optional `init(ctx)` function.

```luau
return {
    init = function(ctx)
        ctx.log("ready")
        ctx.rewrite("Asset/model/ball/ball.ftex", "content/ball.ftex")
        ctx.on("file_loaded", function(event)
            if event.replaced then
                ctx.log(event.path .. " (" .. event.len .. " bytes)")
            end
        end)
    end,
}
```

Put the replacement file at `sea/mods/example/content/ball.ftex`.

## At a glance

| Call | Does |
|---|---|
| `ctx.rewrite(path, "content/file")` | [replaces one game file](#replacing-a-file) |
| `ctx.ui.move(file, target, x, y)`, `ctx.ui.scale(file, target, x, y)` | [move or scale a menu object](#changing-a-menu-layout) |
| `ctx.shader(name, file)` | [replaces one shader](#replacing-a-shader) |
| `ctx.mount("content/dir", true)` | [replaces every file a folder has](#mounting-a-folder) |
| `ctx.provide(path, data)` | [replaces one game file with data the script made](#files-made-by-the-script) |
| `ctx.served(path)` | [the bytes other mods give the game for a path](#reading-what-is-served) |
| `require("./name")` | [splits a script over several files](#modules) |
| `ctx.on("match_info", fn)` | [teams, stadium, tournament, kits](#match-information) |
| `ctx.on("score", fn)` | [goals and clock](#score-and-clock) |
| `ctx.on("file_loaded", fn)` | [every file the game loads](#log-and-loaded-files) |
| `ctx.game.rule(when, set)` | [stadium, weather, match length, kits and more](#game-rules) |
| `ctx.game.camera(values)` | [distance, height and field of view](#camera) |
| `ctx.game.uniform(values)` | [sleeve badges and the UEFA armband](#sleeve-badges-and-the-armband) |
| `ctx.game.video(when, path)` | [the competition video before a match](#competition-videos) |
| `ctx.overlay.text(text)`, `ctx.overlay.image(path, options)` | [text](#overlay-keys-and-saved-values) and [images](#images-and-sound) on the screen |
| `ctx.sound(path, options)` | [plays a WAV or MP3 file](#images-and-sound) |
| `ctx.key(name, fn)` | [a key or controller button](#overlay-keys-and-saved-values) |
| `ctx.every(seconds, fn)` | [a timer](#timers) |
| `ctx.emit(name, value, options)`, `ctx.on("mod:name", fn)` | [messages between mods and plugins](#messages-and-calls) |
| `ctx.expose(name, fn)`, `ctx.call(mod, name, value, fn)` | [calls between mods and plugins](#messages-and-calls) |
| `ctx.store.get(key)`, `ctx.store.set(key, value)` | [values kept between sessions](#overlay-keys-and-saved-values) |
| `ctx.settings(list, fn)` | [sliders, toggles and choices on the mod's page](#settings-page) |
| `ctx.read(path)`, `ctx.toml(path)`, `ctx.config` | [the mod's own files and settings](#files-and-settings) |
| `ctx.log(message)` | [a line in `sea/sea.log`](#log-and-loaded-files) |
| `ctx.api` | the API version, the integer `1` |

## How scripts run

#### Timing

The game never waits for a script. Events reach a script a moment later. What a script sets becomes visible when `init` or the callback ends, even if a callback errors.

#### Limits

Each mod has its own sandboxed Luau VM, the runtime that runs its script, with 32 MiB of memory.

| Limit | Value |
|---|---|
| `init` | 5 seconds |
| Each callback | 50 ms |
| Waiting for files in a `ctx` call or `require` | not counted, up to 2 seconds in all for `init` and for each callback |

The game's files wait for `init`, so keep it short.

#### Reading and writing

A script reads files of its own mod with `ctx.read`, `ctx.toml` and [`require`](#modules). It can also read what the game would get from other mods, with [`ctx.served`](#reading-what-is-served). It writes only through `ctx.store` and `ctx.provide`. `loadstring`, `print` and `warn` are not available.

#### Errors

An error from a `ctx` function is an object. After `pcall`, use `tostring(problem)` to read it. A script that fails during `init` is turned off. An error in a callback is logged, and the other callbacks keep running.

#### Mods together

If mods conflict, the first one in `mods` wins. When a script [reloads](#reloading), its old rules are gone. [Menu edits](#changing-a-menu-layout) and [shaders](#replacing-a-shader) stay until you close the game.

## Replacing a file

`ctx.rewrite(path, "content/file")` maps one exact game path to a file in this mod's `content/` folder. Pass `nil` as the second argument to remove the rule. The change applies the next time the game loads that path.

#### Paths

Matching ignores case and slash direction. The path must be relative, not empty, and shorter than 512 bytes. It may not contain `..` or name a CPK.

The target must be an existing regular file. Use only normal relative parts in its path.

#### Which rule wins

A rule beats mounts and `replace_cpk` files. It also works when `replace_cpk` is turned off. If the file is unavailable or empty, Sea tries the [next candidate](#mounting-a-folder).

#### Wildcards

**Wildcard** (needs Sea 0.17.0): one whole folder in `path` can be `*`, as in `Asset/model/character/face/real/*/#Win/suit.fmdl`. The `*` stands for one folder only, never for more folders or the file name. A wildcard rule takes the same place in the order as other rules, also for files the game's CPKs do not have.

Inside one mod, an exact rule beats a wildcard rule. If two wildcard rules match, the one added last wins.

**`""` as the second argument** (needs Sea 0.17.0), for a `path` without `*`: this mod's wildcard rules, from its script and its plugin, leave that path alone. The lookup goes on to the next mod. `nil` removes it, as with any rule.

#### Limits

| Limit | Value |
|---|---|
| Path | shorter than 512 bytes |
| Rules per mod | 10,000 |
| Wildcard rules per mod | 100 |

Each call checks the target on disk. Under Wine, that takes about 0.25 ms. So register large sets in `init`. In a callback, register about 100 at most.

## Log and loaded files

- `ctx.log(message)` writes to `sea/sea.log` with the mod ID. A message is cut at 1,024 characters.
- Each mod gets 100 messages per process. Callback errors count too.
- `ctx.on("file_loaded", fn)` registers a callback during initialization. The event gives the requested file `path`, `len` (the actual size of the extracted file in bytes), and `replaced`, a boolean that is true when Sea replaced the file.
- `file_loaded` events may be dropped when the queue is full.

## Reloading

Save `main.luau`, `config.toml` or a file the script [requires](#modules) while the game runs. Sea replaces that mod's script within about two seconds, then logs `[id] script reloaded`.

#### The new version

The new version starts fresh. `init` runs again, and its variables, handlers, rules, mounts and timers replace the old ones. It gets 100 new log lines. If it subscribes and a state is known, it receives the current `match_info` and `score`. Other mods are not affected. A changed rule applies the next time the game loads that path.

#### When it fails

If the new version has an error, the old one keeps running. That covers a syntax error, an error in `init`, and an `init` that runs over budget. Sea writes the reason to the log and tries again the next time the file changes. This also lets you fix a script that failed when the game started.

A deleted or renamed `main.luau` keeps the old script running.

#### What is watched

Sea watches only the size and modification time of `main.luau`, `config.toml` and required files. Saving a file in `content/`, or one that `ctx.read` or `ctx.toml` reads, does not reload the script. Creating or deleting `config.toml` does.

#### Restart needed

A mod with no `main.luau` when the game started needs a restart. Changes to `sea.toml`, [menu layouts](#changing-a-menu-layout) and [shaders](#replacing-a-shader) also need a restart.

## Match information

`match_info` tells a script what is known about the chosen match. It fires when that changes: first when both teams are chosen, then when the tournament and stadium are known. It fires again, with every field `nil`, when the match is cleared.

```luau
return {
    init = function(ctx)
        ctx.on("match_info", function(m)
            -- Arsenal at home gets another ball.
            local ball = nil
            if m.home == 101 then
                ball = "content/ball.ftex"
            end
            ctx.rewrite("Asset/model/ball/ball.ftex", ball)
        end)
    end,
}
```

#### Fields

`m.home`, `m.away`, `m.tournament` and `m.stadium` are numbers. `m.home` and `m.away` are team ids. Each one is `nil` when unknown. Free Training has no tournament.

`m.leg` and `m.stage` are numbers from the game's schedule record. They are `nil` for exhibitions (the reset values 3 and 55). Their meaning comes from reading the code. It is not confirmed:

- `leg`: 0 is the first or only leg, 1 is the second.
- `stage`: the matchday, counted from 0 in a league.
- `stage`: about 46 to 53 in a knockout, where 53 is the final.

Native plugins also get `m.stage`, `m.season`, `m.time` and `m.weather` (needs Sea 0.17.0), and `m.leg` and the kits (needs Sea 0.18.0).

#### Kits and conditions

`m.home_kit`, `m.away_kit`, `m.home_gk_kit` and `m.away_gk_kit` are kit numbers, starting at 1. They are `nil` until a kit is chosen. They follow the kit menu, so the event fires when they change. Sea checks every 500 ms. For a short time after a team change, they can show the previous team's kits.

`m.season` (`"summer"`, `"winter"`), `m.time` (`"day"`, `"night"`) and `m.weather` (`"fine"`, `"cloudy"`, `"rain"`, `"snow"`) need Sea 0.16.0. They show the match conditions, after [rules](#game-rules). They come with `m.stadium` at Kick Off. They are `nil` until then, and when the game holds a random or unknown value.

`m.grass` and `m.pitch` are the grass length and the pitch condition, numbers, as in the [game rules](#game-rules): `grass` 0 long, 1 normal, 2 short; `pitch` 0 dry, 1 normal, 2 wet. This comes from reading the code and is not confirmed in the game. They need Sea 0.22.0, also in native plugins.

#### Testing a final

To test a final rule in an exhibition, set `pretend = { tournament = 4, stage = 53 }` under `[sea.probe]` in `sea.toml` (needs Sea 0.16.1). Use the tournament your rule asks for, then restart. Exhibitions are then reported to mods as that match, while the game still plays an exhibition.

Remove `pretend` afterwards. This test does not prove what the game reports in a real final.

#### Timing

The event is asynchronous, so a rule set here may miss files the game has already requested. Quick changes can merge into one event with the latest state. That state is never lost to a full queue.

A reloaded script gets the current state again, also when it subscribes for the first time. A rematch keeps the same data and sends no event. There is no kick-off or full-time signal; see `score`.

#### Known gaps

Exhibition matches and Free Training have been seen in the game, and one Champions League match up to Kick Off. Leagues, Master League, online and random stadium are untested.

## Score and clock

`score` tells a script the goals and the clock of the running match. It fires when a field changes, about once per game minute. It fires once more, with every field `nil`, when the match is gone.

```luau
return {
    init = function(ctx)
        ctx.on("score", function(s)
            if s.period == nil then
                ctx.overlay.text(nil)
                return
            end
            local text = `{s.home} - {s.away}`
            if s.home_penalties then
                text ..= ` ({s.home_penalties} - {s.away_penalties} pens)`
            end
            text ..= "  " .. (if s.minute then `{s.minute}'` else s.period)
            ctx.overlay.text(text)
        end)
    end,
}
```

| Field | Value |
|---|---|
| `s.home`, `s.away` | goals in normal and extra time, without the shoot-out |
| `s.home_penalties`, `s.away_penalties` | shoot-out goals; `nil` before the shoot-out, and after a match without one |
| `s.period` | `before`, `first_half`, `half_time`, `second_half`, `full_time`, `extra_first_half`, `extra_half_time`, `extra_second_half`, `extra_full_time`, `penalties` or `finished`. `full_time` and `extra_full_time` are only the breaks before extra time and penalties; a match ends with `finished` |
| `s.minute` | whole minutes played (45:59 is 45, added time goes on: 46, 47); `nil` in `before`, `extra_full_time`, `penalties` and `finished` |

- Sea checks the game every 500 ms. It keeps only the latest state. A slow script may miss a minute, but it never misses the current score.
- A reloaded script gets the current state, also when it subscribes for the first time.
- `home` is the home side, the same team as `m.home` of `match_info`.
- Native plugins get the same data as `Event::Score` (needs Sea 0.18.0).

## Mounting a folder

`ctx.mount("content/dir", true)` makes a folder of the mod act like an extra `replace_cpk/` root. Every file below it replaces the game path that matches its path inside the folder. Pass `false` to turn the mount off. This example picks a folder for the home team from a map file.

`sea/mods/example/maps/teams.txt`, one `team id, folder` per line:

```text
101, arsenal
```

With that file, `sea/mods/example/content/arsenal/Asset/model/ball/ball.ftex` replaces `Asset/model/ball/ball.ftex` while team 101 is at home.

```luau
return {
    init = function(ctx)
        local maps = {}
        for line in string.gmatch(ctx.read("maps/teams.txt"), "[^\r\n]+") do
            local team, folder = string.match(line, "^%s*(%d+)%s*,%s*(%S+)")
            if team then maps[tonumber(team)] = "content/" .. folder end
        end

        local active
        ctx.on("match_info", function(m)
            if active then ctx.mount(active, false) end
            active = maps[m.home]
            if active then ctx.mount(active, true) end
        end)
    end,
}
```

#### Order

For one game path, Sea checks rewrite rules of all mods, then mounts of all mods, then the `replace_cpk` folders, then the game. Between mods, the first in `mods` wins. Inside one mod, the mount turned on last wins. Turning on a mount that is already on does not move it. A file that cannot be used (unavailable or empty) falls back to the next candidate.

#### Paths

The folder is a path under `content/`, with the same rules as a rewrite target. `content` itself is not allowed. A folder that does not exist is an error, also with `false`.

#### Scanning and changes

Sea does not scan a mounted folder. A folder inside it is read when the game first asks for a file in it, and Sea remembers it until the script reloads. A mount can hold any number of files.

While a mount is on, Sea notices added, removed or renamed files within a few seconds, as with `replace_cpk`. Edits to existing files apply at once. Symbolic links are followed. CPK files are never served. As with rules, a change applies the next time the game loads a path.

## Changing a menu layout

Sea 0.21.0 can move and scale existing menu objects. This works in the team select screen and the match menu; other screens are untested. Use these functions only in `init`. Restart the game to see changes. Reloading a script checks the calls and keeps the layout from startup.

To find a target, run `sea-ui list <game folder> <file> [text]`. Start without the last argument to see the movies and clips in each archive. Add part of an object name to narrow the list.

```text
sea-ui list "C:\Games\FL27" common/menu/general/teamSelectMatch.bin teamSelect_home
```

Copy the first field of a line with `position` and `scale`. For example, `teamSelectMatch:#3/teamSelect_home` names the home side. This moves it 130 pixels to the left and makes it 10% larger.

```luau
return {
    init = function(ctx)
        local file = "common/menu/general/teamSelectMatch.bin"
        local target = "teamSelectMatch:#3/teamSelect_home"
        ctx.ui.move(file, target, -130, 0)
        ctx.ui.scale(file, target, 1.1, 1.1)
    end,
}
```

- Use `common/menu/...bin` or a three-letter language folder such as `eng/menu/...bin`. File paths ignore case. Copy target names with their original case.
- A target is `[movie:]clip/object`. Use a class name, a sprite id like `#3` or `root` for the clip. Use the instance name or the depth from the second field, such as `@1`, for the object. You can omit `movie:` if the clip is unique. For an ambiguous clip, check the movie names in `sea/sea.log`.
- `move` adds x and y in pixels on a 1920 × 1080 canvas, each from −4096 to 4096. `scale` multiplies the existing horizontal and vertical scales by factors from 0.01 to 100. Both numbers must be finite.
- A mod can register up to 1,024 edits. Repeating the same function, file and target replaces the earlier edit. Pass `nil` in place of both numbers to remove it, as in `ctx.ui.move(file, target, nil)`.

Sea starts with the first file a mod supplies. Otherwise it edits each matching archive entry separately and uses the one the game selects by offset and sizes. If those values match different files, Sea skips that entry.

If a mod later supplies a different file for the same menu, for example through [`ctx.mount`](#mounting-a-folder), Sea uses that file without the `ctx.ui` edits. The edits return when Sea uses the original path or archive again.

For the same object, the first mod in `mods` wins each property, even if one mod uses a name and another uses a depth. One mod can move an object and another can scale it. A missing target skips only that edit. Check `sea/sea.log` for the path and reason.

## Replacing a shader

`ctx.shader(name, file)` (needs Sea 0.21.0) replaces one vertex shader (`.vs`) or pixel shader (`.ps`). Call it only in `init`. **Restart the game after a change.** Reloading the script checks the calls but leaves the shaders as they were.

```luau
return {
    init = function(ctx)
        ctx.shader("PesShaders/Draw2D_Flash.ps", "content/flash.cso")
    end,
}
```

#### Finding a name

Run `sea-shader list` with your game folder. Add part of a name to narrow the list. Copy the full name exactly, including the pack and the ending.

```text
sea-shader list "C:\Games\FL27" Draw2D
sea-shader check "C:\Games\FL27" PesShaders/Draw2D_Flash.ps content/flash.cso
```

The list shows what each shader reads and writes. Run the second command from your mod's folder to check your file against the game's shader.

#### Your file

Put the compiled `.cso` file in `content/`, as with [`ctx.rewrite`](#replacing-a-file). Use DXBC, shader model 4.0 to 5.0, and keep the reflection data. Each file can be up to 1 MiB. A mod can set up to 256 names. A second call for the same name replaces the first. Pass `nil` for the file to remove it.

Sea starts with the pack a mod already supplies, or the game's own pack. Several mods can change different shaders in it. For each name the first mod in `mods` whose shader passes the checks wins. If Sea skips a shader, look in `sea/sea.log` for the reason.

#### Writing HLSL

You can give Sea a source file instead. To start with the inputs, outputs and resources of a shader, run this from your mod's folder.

```text
sea-shader skeleton "C:\Games\FL27" PesShaders/Draw2D_Flash.ps content/flash.hlsl
```

The command creates a new file and refuses to overwrite one. The generated `main` returns zeros. Fill it in before you play. For example, this complete `content/flash.hlsl` gives the menu a warm tint.

```hlsl
Texture2D<float4> inTexture : register(t8);
SamplerState g_sampler : register(s0);

float4 main(float3 uv : TEXCOORD0, float4 mul : TEXCOORD1,
            float4 add : TEXCOORD2, float4 color : COLOR0) : SV_Target0 {
    float4 pixel = inTexture.Sample(g_sampler, uv.xy) * color * mul + add;
    clip(pixel.a - uv.z);
    return pixel * float4(0.25, 0.2125, 0.175, 1.0);
}
```

Keep `mul` and `add` so the game can scale and offset the colour and alpha, and keep `clip` to discard pixels with alpha below `uv.z`.
The game scales RGB by `0.25` to keep the menu at its usual brightness, so the tint above multiplies that scale by `(1.0, 0.85, 0.7)`.

In the script above, change the call to `ctx.shader("PesShaders/Draw2D_Flash.ps", "content/flash.hlsl")`.

At startup Sea calls the system's `d3dcompiler_47` with entry point `main`. It uses `vs_5_0` for `.vs` and `ps_5_0` for `.ps`. Keep the source in one file of at most 1 MiB. Sea does not support `#include`. Look in `sea/sea.log` for warnings and errors. Sea caches the result and checks it like any other `.cso`.

Wine may use a different compiler. A checked `.cso` is the safe way to publish your shader.

## Files and settings

#### `ctx.read` and `ctx.toml`

`ctx.read("maps/teams.txt")` returns a file of the mod's folder as a string, at most 1 MiB, without a leading UTF-8 BOM. The path must be relative, and it may not contain `.`, `..` or empty parts. A missing file or a folder is an error.

`ctx.toml("maps/videos.toml")` (needs Sea 0.14.0) returns a TOML file of the mod's folder as a table. It follows the same path rules, size limit and value types as `ctx.read` and `ctx.config`. A missing file or broken TOML is an error that names the file and the line of the mistake.

#### `ctx.config`

`ctx.config` is a table made from `config.toml` in the mod's folder, at most 1 MiB. Without the file, it is empty. Dates become strings. A broken `config.toml` fails the load, like a script error.

## Files made by the script

`ctx.provide(path, data)` (needs Sea 0.18.0) replaces the game file `path` with `data`, a string (any bytes) or a `buffer`.

```luau
return {
    init = function(ctx)
        local list = {}
        for i = 1, 10 do
            table.insert(list, `line {i}`)
        end
        ctx.provide("common/example/list.txt", table.concat(list, "\n"))
    end,
}
```

#### How it works

It works like [`ctx.rewrite`](#replacing-a-file), but the file is made from `data`. It follows the same path rules and place in the order, and it does not allow `*`. If `ctx.rewrite` and `ctx.provide` both set one path, the last call wins. `nil` removes either one.

#### Where the files go

Sea writes the data to `sea/cache/<mod id>/`, under a name made from its content, so a file the game is reading never changes. The next start of the game removes these files.

#### Limits

| Limit | Value |
|---|---|
| Each file | 16 MiB |
| Each mod | 64 MiB and 1,000 files |
| Written while the game runs | 1 GiB, reloads included |
| Script memory | 32 MiB |

Sea counts what the script provides now. Empty data is an error.

Replaced content stays on disk until the next start. After the 1 GiB limit, new content is an error. Content the script provided before is not written again, and it still works. Building a long string needs several times its size in memory, so use a `buffer` for more than a few MiB.

#### Time

Making the data takes time, and that time counts. Writing it does not (see [How scripts run](#how-scripts-run)). Provide large files in `init`, and keep each file made in a callback to about 1 MiB. A callback that runs over its 50 ms ends with an error. The files it already provided stay.

### Reading what is served

`ctx.served(path)` (needs Sea 0.18.0) returns the file the game would get for `path` if this mod were not there, as a string. That file can come from the rules, mounts and `replace_cpk` folders of other mods, or from `[sea.replace_cpk] roots`. It is `nil` when the game would use its own file, which Sea cannot read. A file over 16 MiB is an error.

```luau
return {
    init = function(ctx)
        local done = false
        ctx.on("match_info", function()
            local data = ctx.served("common/example/names.txt")
            if data and not done then
                done = true
                ctx.provide("common/example/names.txt", (string.gsub(data, "Man Red", "Manchester United")))
            end
        end)
    end,
}
```

#### When to call

**Call it from a callback.** While the game starts, `init` runs before Sea knows what all mods serve. Then the result is `nil`, or only a part. It does not follow later changes in the other mod, so call it again when you need the current file.

#### Order of mods

This mod must be above the other one in `mods`, or the game does not use the file this mod makes.

#### Changing bytes

To change bytes, copy the string with `buffer.fromstring`. The string and the copy share the 32 MiB, so this works up to about 10 MiB.

## Modules

`require("./lib/names")` (needs Sea 0.18.0) runs `lib/names.luau` and returns what that file returns.

```luau
-- lib/names.luau
return { [101] = "Arsenal" }
```

```luau
-- main.luau
local names = require("./lib/names")
return {
    init = function(ctx)
        ctx.log(names[101])
    end,
}
```

#### Paths

The path starts with `./` or `../`, and it is relative to the file that asks. It cannot leave the mod's folder. Sea adds `.luau` to it. Symbolic links are followed, as with `ctx.read`. Files of other mods cannot be required.

#### Running a file

A file runs once, and later calls get the same value. It is a text file of at most 1 MiB. It has the same sandbox rules as `main.luau`, but its own globals. If the file needs `ctx`, pass it in, for example as an argument of a function the file returns.

`require` works at the top of a file, in `init` and in callbacks, within their time budget.

#### Loops and limits

Files that require each other are an error, and the error names them. A chain of more than 32 files, where each waits for the next, is also an error.

#### Reloads

Sea watches every required file, as it watches `main.luau`. Saving one reloads the script. This also happens when the file was missing or broken before.

## Editor support

`sea/sea.d.luau` describes `ctx` for [luau-lsp](https://github.com/JohnnyMorganz/luau-lsp). With it, your editor offers completion and type checks. Add the file to the definition files of luau-lsp. In VS Code, that setting is `luau-lsp.types.definitionFiles`. Then name the type in your script:

```luau
return {
    init = function(ctx: SeaContext)
        ctx.log("ready")
    end,
}
```

## Timers

`ctx.every(seconds, fn)` calls `fn` every `seconds`. Use a value from 0.1 to 86,400. It returns a function that stops the timer. You can call that function from inside `fn` too:

```lua
local stop
stop = ctx.every(1, function()
    ctx.log("once")
    stop()
end)
```

- A mod can have 32 active timers.
- Timers run on the script thread, with the 50 ms budget of a callback.
- Errors are logged as `every: ...`.
- Missed ticks are not made up.
- A reload removes them.

## Overlay, keys and saved values

This example counts presses of F6. It keeps the count and shows it in the overlay.

```luau
return {
    init = function(ctx)
        local count = ctx.store.get("count") or 0
        local function show()
            ctx.overlay.text(`F6 pressed {count} times`)
        end
        ctx.key("F6", function()
            count += 1
            ctx.store.set("count", count)
            show()
        end)
        show()
    end,
}
```

### `ctx.overlay.text(text)`

Sets this mod's overlay page. Pass `nil` to remove it.

The text can be at most 4,096 bytes of UTF-8 and 40 lines, otherwise it is an error. Sea keeps drawing the text until it changes. A reload removes the text, unless the new script sets it again.

The overlay starts closed. **Space** opens it, on the page that was open last, and closes it. **U** and **O** go to the page before and after. From startup until the game accepts the title screen prompt, a small bar with Sea's logo and version shows while the overlay is closed (with a script or plugin active). It also names the native plugins that are off, and the overlay then has a last page that lists them. While no mod has text, the overlay opens a small bar with Sea's logo and version. Each page shows the mod ID and its text in the top left. Long lines are cut off, not wrapped. Characters the font lacks, such as Japanese, show as boxes. A change appears within a few frames.

Settings in `sea/sea.toml`, with their defaults (a restart applies them):

```toml
[sea.overlay]
enabled = true
key = "Space"
prev = "U"
next = "O"
remap = { I = "Up", J = "Left", K = "Down", L = "Right", Y = "PageUp", H = "PageDown", N = "Minus", M = "Home" }
opacity = 1.0       # 0 to 1, for the panel and its images
image.enable = true # false draws no images; the text panel stays
```

#### Keys of an open page

While a page is open, `remap` decides what mods get: pressing **I** reaches `ctx.key("Up", ...)`, **J** `Left`, **K** `Down`, **L** `Right`, **Y** `PageUp`, **H** `PageDown`, **N** `Minus` and **M** `Home`. The keys that were moved away (the arrows, `PageUp`, `PageDown`, `Minus`, `Home`) then reach no mod, so they are left to the game. `U` and `O` reach no mod either. While the overlay is closed, every key arrives as it is pressed.

So in your script, use the names `Up`, `Down` and so on for moving, and the player chooses the physical keys. To name a key in the text of a page, write `{key:Up}` (needs Sea 0.23.0): the page shows `I`, or whatever the player presses for `Up`. This works with every [key name](#key-names). A key of your own works too, but while a page is open a key that `remap`, `prev` or `next` uses does that instead.

Writing `remap` replaces the whole table, and `remap = {}` turns it off. `prev = ""` and `next = ""` turn the page keys off; with both off, `key` goes through the pages and then closes. The keys of before Sea 0.22.0 are `key = "F1"`, `prev = ""`, `next = ""`, `remap = {}`. The game still receives every key.

A bad `enabled`, `key`, `prev`, `next` or `remap` turns the overlay off, and Sea logs it. A bad `opacity` or `image.enable` keeps its default and is logged. On a multisampled or unsupported back buffer, the overlay is not drawn, and Sea logs the reason. A floating-point HDR back buffer is one example of an unsupported one.

### `ctx.overlay.is_open()`

`ctx.overlay.is_open()` (needs Sea 0.17.0) returns `true` while the overlay shows this mod's page. Use it to make keys act only while your page is open. It returns `false` while another page, or no page, is open. It also returns `false` when the overlay is off, and during `init`.

### `ctx.key(name, fn)`

`fn` runs once per key press while the game is in the foreground. Pass `nil` to remove it. Each mod has one handler per key, and a new one replaces the old. Every mod with a handler is called, in mod order, including for the overlay key.

#### Key names

Names are `F1` to `F12`, `A` to `Z`, `0` to `9`, `Space`, `Insert`, `Delete`, `Home`, `End`, `PageUp`, `PageDown`, `Up`, `Down`, `Left`, `Right`, `Enter`, `Escape`, `Backspace`, `Minus`, and the [controller buttons](#controller-buttons). Any other name is an error. `Minus` is the key right of `0`.

`Enter`, `Escape`, `Backspace` and `Minus` need Sea 0.17.1.

#### Timing

The game still receives the key. Sea checks keys about every 20 ms, so a shorter tap can be missed, and so can a press while the event queue is full. A handler has the 50 ms budget of a callback. Errors are logged as `key: ...`.

#### Controller buttons

`PAD_A`, `PAD_B`, `PAD_X`, `PAD_Y`, `PAD_LB`, `PAD_RB`, `PAD_LT`, `PAD_RT`, `PAD_UP`, `PAD_DOWN`, `PAD_LEFT`, `PAD_RIGHT`, `PAD_START`, `PAD_BACK`, `PAD_LS`, `PAD_RS`. The last two are the stick buttons. The names follow the Xbox layout.

```luau
ctx.key("PAD_BACK", function() ctx.log("back") end)
```

- **The game still receives the button.** Pick one that the game does not use at that moment.
- Sea reads XInput from controllers 1 to 4. Any one of them counts. A controller plugged in later is found within 2 seconds.
- A trigger counts from half way.
- A pad that only speaks DirectInput is not seen. Without XInput, Sea logs one line, and these keys never fire.
- They also work as `[sea.overlay] key`.

### `ctx.store.get(key)`, `ctx.store.set(key, value)`

`ctx.store` keeps small settings in `sea/data/<id>.toml`. A key is a string. A value is a string (valid UTF-8), a finite number or a boolean. Setting `nil` removes the key. `get` returns `nil` for a key that is not there.

- A mod can use at most 64 KiB. A `set` that goes over that limit is an error.
- Sea writes the file after `init`, or after a callback that changed a value, through a temporary file and a rename. If `init` fails, nothing is written.
- A broken file is never overwritten. A file is broken when it is not TOML, or when it is over 64 KiB. Sea logs it, `get` returns `nil`, and `set` raises an error.
- Sea reads the file when the script loads. Edit it only while the game is closed. A running script overwrites edits made by hand.
- The `plugin.dll` of the same mod has [its own values](PLUGINS.md#services), in another file. Send what both need in a [message](#messages-and-calls).

## Settings page

`ctx.settings(list, fn)` (needs Sea 0.18.0) puts a list of settings on this mod's [overlay page](#ctxoverlaytexttext). Open the page with **Space**, the default key. Pick a line with `Up` and `Down`, and change it with `Left` and `Right`: by default **I**, **K**, **J** and **L** ([keys of an open page](#keys-of-an-open-page)).

```luau
return {
    init = function(ctx)
        local function show()
            ctx.overlay.text(`Volume is {ctx.store.get("volume")}`)
        end
        ctx.settings({
            { key = "volume", label = "Volume", type = "slider", min = 0, max = 1, step = 0.1, default = 0.8 },
            { key = "night", label = "Night only", type = "toggle", default = false },
            { key = "style", label = "Style", type = "choice", values = { "classic", "modern" }, default = "classic" },
        }, function(key, value)
            ctx.log(`{key} is now {value}`)
            show()
        end)
        show()
    end,
}
```

```text
Volume is 0.8

> Volume      0.8
  Night only  off
  Style       classic
I/K choose, J/L change
```

#### Setting up

Call it once, in `init`. A mistake in the list is an error, and the error says which entry is wrong. Every entry has `key`, `type` and `default`. `label` is optional. Without it, the key is shown.

A `slider` also has `min`, `max` and `step`. Its values are `min`, `min + step`, and so on up to `max`. `default` must be one of those values. A `choice` has `values`, a list of strings.

#### Limits

| Limit | Value |
|---|---|
| Settings | 1 to 32 |
| Keys and labels | 1 to 48 bytes each |
| Choice values | 1 to 32, each 1 to 24 bytes |
| Slider steps | at most 10,000 |

#### Stored values

The values are kept in [`ctx.store`](#ctxstoregetkey-ctxstoresetkey-value) under their keys. After the call, `ctx.store.get(key)` returns what the page shows. That is the default while nothing is stored, or when the stored value has another type or is outside the range. The default itself is not written.

`ctx.store.set` on such a key changes the page too. A value of the wrong type, or outside the range, is an error. A slider value between two steps goes to the nearer step. `nil` goes back to the default. `ctx.store.set` does not call `fn`.

#### Changes and keys

`fn(key, value)` runs after a change made on the page. It has the 50 ms budget of a callback, and it is not called at load.

Left and Right stop at the ends of a slider, turn a toggle over, and go round the values of a choice. The game still receives the keys. Each press counts once, and holding a key does not repeat it.

While this mod's page is open, Up, Down, Left and Right move the list. The script's own [`ctx.key`](#ctxkeyname-fn) handlers for these four keys are not called then. At other times, they are called.

#### The page

Text from `ctx.overlay.text` shows above the list. A long list shows in parts, and each part follows the selected line. If the text and the list do not fit in 40 lines and 4,096 bytes, the list gets at least 3 lines, and the text is cut and ends in `...`.

A reload keeps the values and the selected line. Plugins do not have this call.

## Images and sound

```luau
return {
    init = function(ctx)
        local shown = false
        ctx.key("F7", function()
            shown = not shown
            ctx.overlay.image("content/logo.png", if shown then { x = 0.8, y = 0.05, width = 0.15 } else nil)
            if shown then ctx.sound("content/whistle.wav", { volume = 0.5 }) end
        end)
    end,
}
```

### `ctx.overlay.image(path, options)`

Shows a PNG of the mod, with its transparency. `path` is under `content/`, with the same rules as a rewrite target. `options` is a table with these keys:

- `x` and `y`: 0 to 1 of the screen, for the image's top left corner. The default is 0.
- `width`: above 0, up to 1 of the screen width, keeping the aspect ratio. The default is one image pixel per screen pixel.
- `page = true` (needs Sea 0.17.0): draws the image only while this mod's overlay page is open.
- `enable = false` (needs Sea 0.20.0): keeps the image loaded and placed but hides it. The default is `true`.

With `page`, the mod also needs text, so that it has a page. The text panel covers the top left, so place the image beside it. `{}` takes all defaults, and `nil` removes the image.

#### Changing images

Setting the same file again moves the image, without reading the file again. To show a changed file, remove the image and set it again, or reload the script. A reload removes images, unless the new script sets them again.

#### Order

Without `page`, an image is visible as long as it is set, even with the overlay closed. All images are under the text panel. Between mods, the first in `mods` is on top. Inside a mod, the newest image is on top. Setting an image again does not make it newer.

#### Overlay needs

The overlay draws images. So `[sea.overlay] enabled = false` or `[sea.overlay] image.enable = false` turns images off too, and so does a back buffer the overlay cannot draw on. If this graphics device cannot draw images, Sea logs one line, and the text panel keeps working. `[sea.overlay] opacity` also applies to images.

#### Limits

| Limit | Value |
|---|---|
| Images per mod | 8 |
| Size | 2048 x 2048 pixels |
| File | 8 MiB, PNG only |

A file that is missing, too large or not a PNG is an error.

### `ctx.sound(path, options)`

Plays a WAV or MP3 file of the mod, once. It returns a function that stops the sound. `path` is under `content/`. `options.volume` is 0 to 1. The default is 1.

```luau
local stop = ctx.sound("content/anthem.mp3", { volume = 0.8 })
-- later
stop(3) -- fades to silence over 3 seconds; stop() ends at once
```

#### Files

- WAV: PCM, 8 or 16 bit, mono or stereo, 1 to 192 kHz.
- MP3: layer 3, mono or stereo.

Sea reads the file's content, not its name, to tell the format. Another format, or a file over the size limit, is an error. Each call reads the file within the callback's budget. MP3 is decoded while it plays. Damaged frames are skipped, and a cut-off file ends early.

#### Stopping

`stop(seconds)` takes 0 to 60. Any other value is an error. Another call can shorten a fade. It cannot lengthen a fade or bring the sound back.

#### Limits

| Limit | Value |
|---|---|
| Sounds playing at once, all mods | 8 |
| Size of a file | 10 MiB |

A new sound over the limit is ignored and logged. If one of the 8 is fading out, the new sound plays, and the oldest fading sound ends.

#### Reloads and devices

A reload stops the mod's sounds at once, including fading ones. Without a sound device, nothing plays. Sea logs one line, and the script sees no error. The game's volume settings do not apply.

## Game rules

`ctx.game.rule(when, set)` changes the settings of a match at Kick Off. That is when the game fixes the stadium and conditions. A script would be too late by then. So the condition is data, and Sea checks it inside the game without waiting for Luau.

Seen working in the game: `stadium`, `time`, `weather`, `season`, `home_kit`, `away_kit` and `when.season`. The other settings come from reading the code. They are untested.

```luau
return {
    init = function(ctx)
        -- Tournament 86 is played in the snow, at stadium 4.
        ctx.game.rule({ tournament = 86 }, { stadium = 4, weather = "snow" })
        -- Long, hard matches when team 101 is at home.
        ctx.game.rule({ home = 101 }, { minutes = 20, level = 5 })
    end,
}
```

#### Matching a rule

`when` can have `home` and `away` (team ids), `tournament`, `stadium`, `season`, `time`, `stage`, `competition` and `choice`. Every field you give must equal the match, as the game chose it before any rule changed it. `{}` always matches.

`season` is `"summer"` or `"winter"`. A random or unknown season matches neither. `time` is `"day"` or `"night"` in the same way, and needs Sea 0.25.0. `stage` has the same values as `m.stage`, and 53 is a final. Exhibitions match no stage. For a test, see `pretend` under [match information](#match-information). `stage` needs Sea 0.16.0, and it is not yet seen in the game.

`competition` is `true` for a match with a stage and `false` for one without, such as an exhibition. Do not use `tournament` for this: an exhibition of two clubs of one league has that league's id.

`choice` is what the stadium menu says: `"home"` (the home team's ground), `"random"` or `"fixed"` (one stadium). A rule that sets `stadium` does not change what later commits of the same match see here. What the game stores for home and random comes from reading the code, and is not yet confirmed in the game. `competition` and `choice` need Sea 0.24.0.

#### Changing settings

A `set` replaces the rule with the same `when`. `nil` removes it. Unknown keys, wrong types and values out of range are errors. A mod can have at most 1,000 rules. Like rewrite rules, they are gone when the script reloads.

When several rules match, Sea decides each setting on its own. The first mod in `mods` wins. Inside one mod, the last call wins.

| `set` key | Value |
|---|---|
| `stadium` | stadium id, 1 to 65532 |
| `time` | `"day"`, `"night"` |
| `weather` | `"fine"`, `"cloudy"` (overcast, dry), `"rain"`, `"snow"`, `"rain_later"`, `"snow_later"` |
| `season` | `"summer"`, `"winter"` |
| `grass`, `pitch` | grass length: 0 long, 1 normal, 2 short. Pitch condition: 0 dry, 1 normal, 2 wet |
| `minutes` | match length, 1 to 30 (the menu offers 5 to 30) |
| `level` | difficulty, 0 to 6 |
| `injuries`, `extra_time`, `penalties` | `true`, `false` |
| `substitutions` | 0 to 6 |
| `home_condition`, `away_condition` | 0 to 4 |
| `home_kit`, `away_kit` | kit number, 1 to 9, see [Kit rules](#kit-rules) |
| `home_gk_kit`, `away_gk_kit` | the same, goalkeepers |

#### Weather and snow

`weather` also sets the game's rain or snow variant. So `"rain"` rains, and `"cloudy"` does not. `"rain_later"` starts dry, and the game may start the rain during the match (30 in 100). `"snow_later"` does the same for snow (its dry start has been seen in the game, snow by this chance has not). The log line shows both. The game has snow only in winter.

`weather = "snow"` or `"snow_later"` without `season` also sets winter. With `"summer"`, it is an error. If separate rules, or a rule and the game's own weather, still give snow in summer, one of two things happens. Either the rule that asked for snow is ignored for the weather, or the season is left alone.

#### Logs and effects

`m.stadium` of `match_info` shows the new stadium. Data the game works out from the stadium before Kick Off, such as capacity, may still describe the old one. A written setting stays until the game's menu sets it again, even after the rule is removed.

Sea logs each commit that changed something in `sea.log`, with the old and new values and the mod. If the game holds an unexpected value, nothing is written, and Sea logs the first such case.

#### Online matches

**Online matches: Sea cannot tell them apart from offline ones.** A rule also applies to them. Do not run rules, or Sea, online.

### Kit rules

```luau
-- Team 101 always wears its second kit at home.
ctx.game.rule({ home = 101 }, { home_kit = 2 })
```

#### Choosing kits

`when` works as it does for the other keys. Sea makes the choice at Kick Off and writes it while the match loads, overwriting what the kit menu or the game chose. Only the number changes, within the same team and kit variant. Sea changes it only if the team has that kit. Otherwise the game's choice stays, and `sea.log` says why, once per match.

`m.home_kit` of `match_info` then shows the new number.

#### Known gaps

**Some modes may ignore kit rules.** The game has a second match loader that Sea does not reach. It is unknown which mode uses it.

Collar and tight fit cannot be set. Where the game builds them, nothing in the code tells a menu preview from a match. Kit colours are textures. Replace them with `ctx.mount`.

## Camera

`ctx.game.camera(values)` moves the camera in play.

```luau
return {
    init = function(ctx)
        local far = false
        ctx.key("F6", function()
            far = not far
            ctx.game.camera(if far then { distance = 1.4, fov = 0.9 } else nil)
        end)
    end,
}
```

#### What each value does

`distance`, `height` and `fov` change the game's own view. 1 changes nothing. `distance` moves the camera along its line of sight. `height` raises or lowers it. `fov` widens or narrows the picture.

#### Calls and mods

A call replaces what this mod set before, and `nil` gives everything back. It works in `init` and in callbacks. It is gone after a reload, or without the mod. For each factor, the first mod in `mods` that sets it wins.

#### Limits

| Limit | Value |
|---|---|
| `distance`, `height`, `fov` | factors from 0.5 to 2.0 |
| Field of view | stays between 5 and 100 degrees |

#### Known gaps

Sea does not reach the vertical camera types (menu types 9 and 10). Free kicks, corners, goal kicks, penalties, kickoff and cutscenes keep their own cameras. Replays looked normal in the game.

A small `distance` may cut into the picture on some camera types. A large `distance` may show stand geometry.

## Sleeve badges and the armband

`ctx.game.uniform(values)` (needs Sea 0.10.0) chooses the sleeve badges of both teams and the UEFA captain armband.

```luau
return {
    init = function(ctx)
        ctx.rewrite("Asset/model/character/uniform/badge/#windx11/badge99.ftex", "content/badge.ftex")
        ctx.on("match_info", function(m)
            local league = m.tournament == 17
            ctx.game.uniform(if league then { right = 99, uefa_armband = false } else nil)
        end)
    end,
}
```

#### Choosing badges

`left` and `right` are badge ids. Each is a whole number from 0 to 100. 0 means no badge. 1 to 99 is the file `badge<id>.ftex`, and the number in the file name has at least two digits. 100 is the respect badge, `respect_badge.ftex`. `uefa_armband` is `true` or `false`.

#### Calls

Every key is optional. A key you leave out keeps the game's choice. A call replaces what this mod set before, and `nil` gives everything back. Anything else is an error, and it changes nothing.

#### When it applies

It applies to both teams, not referees, until it is changed or the script reloads. Decide it per match, in `match_info`. It applies the next time the game builds a uniform. For each key, the first mod in `mods` that sets it wins.

#### Badges in the game

The game has badges 00 to 46, except 24 and 31, and 64 to 73. To add a badge, use a free number with [`ctx.rewrite`](#replacing-a-file).

## Competition videos

`ctx.game.video(when, path)` (needs Sea 0.13.0) plays a video before a match of your own league, cup, Master League or Become a Legend. Like `ctx.game.rule`, the condition is data that Sea checks inside the game. Not yet seen in the game.

```luau
return {
    init = function(ctx)
        -- The first matchday of tournament 17.
        ctx.game.video({ tournament = 17, stage = 0 }, "movie/intro/en1.usm")
    end,
}
```

#### Matching a video

`when` can have `tournament`, `stage`, `leg`, `home` and `away`. They have the same meaning as in [`match_info`](#match-information), and `leg` can be 0 to 2. Every field you give must equal the match, and `{}` always matches. An unknown value matches no condition, such as no tournament, or the reset stage and leg.

#### The video file

`path` is a game path to a `.usm` file, such as one in `dt70_x64.cpk`. [`ctx.rewrite`](#replacing-a-file), mounts and `replace_cpk` work on it, as on any file. The path must be relative ASCII without `..`, and under 504 bytes. `nil` removes the rule for `when`.

#### Which rule wins

Calling again with the same `when` replaces the rule. The first mod in `mods` with a matching rule wins. Inside one mod, the last call wins. A mod can have at most 1,000 rules, and a bad call is an error. A reload removes the rules.

#### When it plays

A rule wins over the game's own video for that match. Without a rule, the game plays what it always did. Exhibitions never show a video. The video plays at the start of the match day, before the mode's main menu. `match_info` arrives too late to set a rule for it, so set rules ahead.

#### Logs

`sea.log` has a line for each video. If a video is not shown, the line says why. The game passes over a missing file.

## Messages and calls

Scripts and [plugins](PLUGINS.md) talk to each other in two ways (needs Sea 0.18.0). A message can be heard by anyone who listens. A call gets one answer.

`sea/mods/nets/main.luau` offers a function, and it announces what it has set:

```luau
return {
    init = function(ctx)
        ctx.expose("set_preset", function(preset, from)
            ctx.log(from .. " chose " .. preset)
            ctx.emit("preset", { name = preset }, { keep = true })
            return true
        end)
    end,
}
```

`sea/mods/cup/main.luau` calls it and listens:

```luau
return {
    init = function(ctx)
        ctx.on("nets:preset", function(value)
            ctx.log("nets are now " .. value.name)
        end)
        ctx.call("nets", "set_preset", "cup", function(result, problem)
            if problem then
                ctx.log("no nets: " .. problem)
            end
        end)
    end,
}
```

| Call | |
|---|---|
| `ctx.emit(name, value, options)` | sends `value` to whoever listens to `<this mod>:name`. `{ keep = true }`: see below |
| `ctx.on("<mod>:<name>", fn)` | `fn(value)` for each such message. In `init` only |
| `ctx.expose(name, fn)` | lets others call `fn(value, from)`, `from` being the caller's mod id; what it returns is the answer. In `init` only; the same name again replaces the function |
| `ctx.call(mod, name, value, fn)` | calls it. `fn` is optional and gets `result, problem` |

#### Names

A name has 1 to 64 bytes and cannot contain a colon. A mod can listen to and call itself, and its own `plugin.dll`. If a mod's script and plugin both expose a name, the script's function is called.

#### Timing and keeping

**Nothing waits.** A message or an answer arrives a moment later, after the sender's callback has ended. Between two mods, the order is kept. A handler's sends and calls are also delivered later, not inside the handler.

What `init` sends is delivered after all scripts and plugins have loaded, so the order of `mods` does not matter. A mod whose `init` fails has sent nothing.

Without `keep`, a message is an event. Anyone not listening at that moment never gets it. With `keep = true`, Sea holds the last value of that name, and gives it to a script that starts to listen later, or to one that reloads. When the sending script reloads and does not send the value with `keep` again, the value is gone.

#### The weather: `sea:env`

`ctx.on("sea:env", fn)` hears the weather around the pitch from Sea, whichever [weather engine](PLUGINS.md#the-weather-seaenv)
is installed. It needs Sea 0.25.0. The value is a table with the names of the engine's values, such as `temperature` and `rain`.
`rain` and `snow` go from 0 to 1, how much falls now. `grip`, `skid`, `roll`, `bounce`, `bite` and `spin_decay` are factors of the
pitch, 1 in mild dry weather, and `puddles` is standing water from 0 to 1.
A script that listens later, or reloads, gets the last one that the engine kept.

Without an engine no message comes. When the engine stops, one empty table comes. So use your own constant for each name that is
not there: `local temperature = value.temperature or 15`. A script cannot send `sea:env`.

#### Calls

**A call ends exactly once.** `problem` is `nil` when the call worked. Otherwise it is text that says one of these: no such mod or function, the function's error, a full queue, the called mod reloaded, its plugin stopped, or no answer in 10 seconds. A call over the queue limit ends with a full-queue problem. Without `fn`, a problem is logged. When the script that made the call reloads, its callbacks are dropped.

#### Values

A `value` can be `nil`, `true`, `false`, a number (not NaN or infinity), or a string of valid UTF-8. It can also be a table of these, with string keys or with the keys 1, 2, 3 and so on. Anything else is an error. That includes both kinds of key in one table, holes, functions, userdata, buffers, vectors, and a table that contains itself. The receiver gets a copy, without metatables.

A table holds no `nil`: `{ a = nil }` is empty, and `{ 1, nil, 3 }` has a hole, which is an error. A `null` that a plugin sends in a table is a missing entry. An empty table is `{}` in the JSON a plugin gets.

Values come from other mods. Check them as you would check a file.

#### Limits

| Limit | Value |
|---|---|
| JSON size of a value | 64 KiB |
| Levels of tables | at most 16 |
| Messages and calls waiting, all scripts together | 256, and 4 MiB |
| The same for all plugins together | 256, and 4 MiB |
| Calls not yet ended, per mod | 256 |
| Names a mod can listen to | 256 |
| Names a mod can expose | 256 |
| Values a mod can keep | 32 values, 256 KiB in all |

Messages over the limit are dropped. Sea counts and logs them.
