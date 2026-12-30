# Native plugins

A plugin is a DLL at `sea/mods/<id>/plugin.dll`. You write it in Rust with `crates/sea-sdk`. Use a plugin only
for what [Luau](SCRIPTING.md) cannot do.

**A plugin is native code with full access to the game and your computer.** Sea cannot sandbox it.
Only turn on plugins you trust.

## Write one

`Cargo.toml`:

```toml
[package]
name = "snow"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
sea-sdk = { path = "../sea-modloader/crates/sea-sdk" }
```

`src/lib.rs`:

```rust,no_run
#![forbid(unsafe_code)]

use sea_sdk::{Event, Host, Plugin, export_plugin};

struct Snow;

impl Plugin for Snow {
    fn event(&mut self, host: &Host, event: Event<'_>) {
        match event {
            Event::MatchInfo(m) => {
                host.log(&format!("{:?} v {:?}", m.home, m.away));
                let text = m.tournament.map(|t| format!("tournament {t}"));
                if let Err(e) = host.overlay(text.as_deref()) {
                    host.log(&e.0);
                }
            }
            Event::Key("F6") => host.log("pressed"),
            _ => {}
        }
    }
}

export_plugin!(|host: &Host| {
    // `None` refuses to load.
    host.bind("F6", true).ok()?;
    Some(Snow)
});
# fn main() {}
```

[`plugins/match-log`](../plugins/match-log/src/lib.rs) is a longer one, and
[`skip-intro`](../plugins/skip-intro/README.md) uses the memory services. Sea's own plugins live in `plugins/`.
Each one is its own crate and a member of the workspace.

## Build and enable

Your plugin can have [any license](GUIDE.md#credits-and-license). When you give it out, add the MIT license text of `sea-sdk`.
Please also [say that it was made with the Sea SDK](GUIDE.md#say-that-it-was-made-with-sea).

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

Copy `target/x86_64-pc-windows-gnu/release/snow.dll` to `sea/mods/snow/plugin.dll`. Keep the default
`panic = "unwind"`. In `sea/sea.toml`, list the mod with the `native:` prefix:

```toml
[sea]
mods = ["native:snow"]   # the mod is active here, and its plugin.dll may run
```

If a mod is listed without `native:`, its `plugin.dll` is logged and not loaded. Changes need a game
restart. A plugin is never reloaded or unloaded. `sea/sea.log` says `[snow] plugin loaded`. If a plugin is refused, the log
says `plugin refused:` and the reason. The reasons are: another ABI major version, no entry point, or the constructor
returned `None` or panicked. The game continues either way. The bar at the start of the game and the last page of the overlay name the
plugins that were refused or stopped.

## Events

Events arrive one at a time, on one thread that all plugins share. That is why `&mut self` is safe.
A plugin that blocks delays the other plugins. It does not delay the game or the scripts.

| Event | When |
|---|---|
| `MatchInfo` | as [`match_info`](SCRIPTING.md#match-information), also when only a kit changes; the latest state is never lost |
| `Score` | as [`score`](SCRIPTING.md#score-and-clock); only the latest state is kept |
| `FileLoaded { path, len, replaced }` | every file the game loads; dropped when 256 events are waiting |
| `Key(name)` | a key bound with `host.bind`; lost when the queue is full |
| `Timer` | every period set with `host.timer`; missed ticks are not made up |
| `Message { from, name, value }` | a message asked for with `host.listen`; `value` is JSON text |
| `Call { id, from, name, value }` | another mod calls a function of `host.expose`; answer with `host.reply` |
| `Reply { id, result }` | the end of your `host.call`: JSON text, or the problem |

The game never waits for a plugin. If `event` panics, Sea logs it. That plugin gets no more events.
What it had already set stays.

## Services

The safe services are the same as in Luau, with the same checks and limits. Changes take effect when the constructor or
`event` returns. A sound starts at once. When a plugin is refused, its changes are dropped and its sounds stop.
Hooks and memory writes are not dropped.

| `Host` | As |
|---|---|
| `log(text)` | `ctx.log`: 100 lines per process |
| `config() -> &str` | the text of `config.toml` as it was at load, parse it yourself (ours use the `toml` crate) |
| `folder() -> &Path` | the mod's folder |
| `rewrite(path, Some("content/file"))` | `ctx.rewrite` |
| `mount("content/dir", on)` | `ctx.mount` |
| `overlay(Some(text))` | `ctx.overlay.text` |
| `bind("F6", on)` | `ctx.key` |
| `page_open()` | `ctx.overlay.is_open` |
| `bind_nav(on)` | binds the standard keys, one for each `Nav` |
| `typing(on)` | none: plugins only |
| `image("content/a.png", Some(Image { .. }))` | `ctx.overlay.image`, `None` removes; `Image::enable = false` hides without removing |
| `timer(Some(period))` | one repeating timer per plugin, 0.1 s to a day |
| `emit(name, json, keep)` | `ctx.emit` |
| `listen("mod:name", on)` | `ctx.on`, at any time; [`Event::Message`](#messages-and-calls) |
| `expose(name, on)` | `ctx.expose`, at any time; `Event::Call` |
| `call(mod, name, json) -> CallId` | `ctx.call`; `Event::Reply` with that id |
| `reply(id, Ok(json) or Err(text))` | the answer of an `Event::Call` |
| `sound("content/a.wav", volume) -> SoundId` | `ctx.sound`; one of the 8 voices, ignored and logged when all play |
| `stop_sound(id, fade)` | the function `ctx.sound` returns; a fade of 0 to 60 s |
| `store_get(key) -> Option<String>`, `store_set(key, json)` | `ctx.store`, values as JSON strings, numbers or booleans; `"null"` removes |
| `game_rule(json)` | [`ctx.game.rule`](SCRIPTING.md#game-rules): `{"when": {..}, "set": {..}}`, without `set` the rule goes |
| `camera(json)`, `uniform(json)` | [`ctx.game.camera`](SCRIPTING.md#camera), [`ctx.game.uniform`](SCRIPTING.md#sleeve-badges-and-the-armband): the table, or `null` |
| `video(json)` | [`ctx.game.video`](SCRIPTING.md#competition-videos): `{"when": {..}, "path": "movie/a.usm"}`, without `path` the rule goes |
| `publish(name)`, `shared("mod:name")` | [shared values](#shared-values), plugins only. `sea:env` is [the weather](#the-weather-seaenv) |

In an object, `null` means the same as a missing key. A plugin keeps its saved values in `sea/data/plugin/<id>.toml`.
A script of the same mod keeps its own values in `sea/data/<id>.toml`. The two run on two threads, so they never write the same file.
The 64 KiB limit applies to each file.

```rust,no_run
use sea_sdk::{Error, Host};

fn evening(host: &Host) -> Result<(), Error> {
    host.game_rule(r#"{"when": {"home": 101}, "set": {"time": "night", "minutes": 15}}"#)?;
    host.camera(r#"{"distance": 1.3}"#)?;
    let shown = host.store_get("shown").and_then(|n| n.parse().ok()).unwrap_or(0);
    host.store_set("shown", &(shown + 1).to_string())?;
    host.sound("content/whistle.wav", 0.5)?;
    Ok(())
}
# fn main() {}
```

`served(path) -> Option<PathBuf>` is like [`ctx.served`](SCRIPTING.md#reading-what-is-served), but it returns where the file is, not its bytes. It is the file that Sea would give the game for `path` at this moment,
if this mod were not there. So it leaves out this mod's rules, mounts and `replace_cpk/` folder. `None` means the game's own file.
This is the same lookup the game uses. A plugin can build its file from another mod's file (a stadium pack, for example),
and then `rewrite` the path to it. Another mod may change the answer a moment after the same event. If that matters, ask again on a timer.

To move on your page, bind the standard keys with `host.bind_nav(true)` and read them with `Nav::from_key(name)`: `Up`, `Down`, `Left`, `Right`, `PageUp`, `PageDown`, `Off` and `On`. Which physical key gives each is the player's choice ([keys of an open page](SCRIPTING.md#keys-of-an-open-page)); by default I, K, J, L, Y, H, N and M. Keys of your own are bound with `host.bind`. For a box the player types in, call `host.typing(true)`: while your page is open, every key then arrives as it is pressed. Turn it off when the box closes. `Nav` and `typing` came with `sea-sdk` 0.2.0.

`page_open`, `image`, `served`, and the `stage`, `season`, `time` and `weather` fields of `MatchInfo` came with ABI 1.1 (Sea 0.17.0).
A plugin built with ABI 1.1 is refused by an older Sea.

`Score`, the `leg` and kits of `MatchInfo`, `sound`, `stop_sound`, the store and the `ctx.game` calls came with ABI 1.2 (Sea 0.18.0).
The messages below came with it too.

`Image::enable` came with ABI 1.3 (Sea 0.20.0): a hidden image keeps its place and texture in the mod's list and is not drawn. Older plugins leave the flag off, so their images stay on.

### Messages and calls

They work as in [Luau](SCRIPTING.md#messages-and-calls), with the same rules and limits. They reach scripts and other plugins.
They came with ABI 1.2 (Sea 0.18.0). A plugin built with ABI 1.2 is refused by an older Sea. Values are JSON text.
Make and read the JSON with a crate of your choice.

Unlike a script, a plugin may answer later. Keep the `id` of `Event::Call`. Call `host.reply` within 10 seconds.
After that, it is an error. Like other services, what a plugin sends goes out when the constructor or `event` returns.
A refused plugin sends nothing. A plugin that panicked gets no more calls. The calls it had not answered end.

```rust,no_run
use sea_sdk::{Event, Host, Plugin};

struct Nets;

impl Plugin for Nets {
    fn event(&mut self, host: &Host, event: Event<'_>) {
        if let Event::Call { id, name: "set_preset", value, .. } = event {
            let done = host
                .emit("preset", value, true)
                .and_then(|()| host.reply(id, Ok("true")));
            if let Err(e) = done {
                host.log(&e.0);
            }
        }
    }
}
// In `export_plugin!`: `host.expose("set_preset", true).ok()?;`
# fn main() {}
```

**Script and plugin in the same mod: the script comes first.** For the same path, its rewrite rule or mount beats the
plugin's. Its overlay text hides the plugin's. Its game rule, video, camera factor or uniform key wins over the plugin's.
Both still get their keys. Between mods, the order of `mods` decides, as before. All rules still come before all mounts.

## Shared values

Messages run on the plugin thread. A detour runs on a game thread and cannot use them. For that, a plugin publishes a block of up to
31 numbers (`f32`), and any plugin reads it, also from a detour, without a lock. They came with ABI 1.4 (Sea 0.22.0).

```rust,no_run
use sea_sdk::{Error, Host, Publisher, Shared};

fn blocks(host: &Host) -> Result<(), Error> {
    // In the mod that knows: the block `<this mod>:env`, one writer.
    let mut out: Publisher = host.publish("env")?;
    out.set(&[2.5, f32::NAN]); // `NaN`: not set

    // In any mod: the publisher may load later, or not at all.
    let air: Shared = host.shared("sea:env")?;
    // What is not published is your own mod's setting.
    let [wind_x, wind_z] = air.get_or([0.0, 0.0]);
    Ok(())
}
# fn main() {}
```

- One `set` is seen whole or not at all. `get` gives `None` before the first one. `sea:env` is also emptied when its engine stops.
- A block stays for as long as the game runs, also with its last values when the publisher stops. `version()` shows whether it still changes.
- `set` takes effect at once, also in a plugin that is refused afterwards.
- A name is published once. There are at most 256 blocks.
- What each place means is the publisher's promise; new places go only at the end.

### The weather: `sea:env`

Sea owns the name `sea:env` and what its places and message mean. A weather engine, such as
[`weather-engine`](../plugins/weather-engine/README.md), fills them. It needs Sea 0.25.0 and `sea-sdk` with the module `env`.

- **Without an active engine the block is empty.** So read it with `get_or` and your own constants, as above.
- The names and places are `sea_sdk::env::NAMES` and the constants beside it, such as `env::WIND_X`.
- `rain` and `snow` are 0 to 1, how much falls now.
- For a mod that moves the ball: `grip`, `skid`, `roll`, `bounce`, `bite` and `spin_decay` are factors, 1 on a dry pitch in mild weather,
  so `get_or([1.0])` is right without an engine. `puddles` is standing water, 0 to 1, and `env::puddle_depth` says where it stands.
- A plugin becomes the engine with `host.publish(env::TOPIC)`. The first one wins; a second one gets an error that names the first.
  Only the engine sends the message, with `host.emit(env::TOPIC, json, keep)`.
- Listeners get the message from `sea`, whichever mod the engine is: `host.listen(env::TOPIC, true)`, or
  [`ctx.on("sea:env", fn)`](SCRIPTING.md#the-weather-seaenv).
- When the engine is refused, panics or gets no more events, the block is empty again, the message becomes `{}`, and another
  plugin may publish it. Values that a detour or thread of the old engine still sets are seen.
- No mod can have the id `sea`.

## Memory services (`unsafe`)

| `Host` | |
|---|---|
| `build() -> &str` | the name of the game build, a SHA-256, the same for every exe Sea accepts. It is in [`docs/INTERNALS.md`](INTERNALS.md) in the repository. Refuse the builds you do not know |
| `find("48 8b ?? 05")` | the one place in the game's image that matches; none or two is an error |
| `read(address, &mut buf)` | copy; an unreadable address is an error |
| `write(address, &bytes)` | also read-only and code pages; protection is restored |
| `hook(address, pattern, detour, &ORIGINAL)` | permanent inline hook, other threads suspended |
| `patch(address, pattern, &bytes)` | replaces code, such as one `call`, if `pattern` still matches there; other threads suspended |
| `patch_call(address, &code, &ORIGINAL)` | sends the `call` at `address` to `code`, which it puts in such a page, and gives the function that was called |
| `near(address, &code)` | puts at most 4,096 bytes of code in a new executable page that a `rel32` at `address` reaches, and gives its address |

`crates/sea-sdk/examples/hook_own.rs` uses all of them. `patch` and `near` came with ABI 1.5 (Sea 0.23.0). For `patch`, `pattern` and
`bytes` have the same length. A hook needs:

- a pattern of at least 14 bytes that matches at `address`, all inside one 4 KiB page
- no jump, call or return in the first instructions (the ones that cover those 14 bytes)

A hook cannot be removed while the plugin runs. If the plugin is refused, Sea takes back its hooks and patches, the last first. It leaves a
place that something else has changed since, and says so in the log. What `write` changed stays.

`sea_sdk::code` makes the bytes of jumps and calls. A detour or a thread of your own cannot use `Host`; there `sea_sdk::memory` reads and
writes, and says when an address is wrong. Both came with `sea-sdk` 0.4.0.

## A page of settings

`sea_sdk::menu` makes the overlay page of a plugin with many settings: rows that scroll, the help of the selected row, off and on, and a
safe save of `config.toml`. [`organic-aero`](../plugins/organic-aero/README.md) and [`loose-ball`](../plugins/loose-ball/README.md) use it.
It came with `sea-sdk` 0.4.0.

## What a plugin can break

Everything. In particular:

- A crash (bad pointer, stack overflow, `abort`) ends the game. Sea only catches panics in the constructor and in `event`.
- A detour runs on game threads. A panic in it ends the game. A slow detour stalls the game.
  It must have exactly the ABI of the function it replaces. It cannot use `Host`.
- `write` does not stop the game. Bytes that are running or being read can be seen half changed.
- Two plugins that change the same place conflict. The later `find` or `hook` usually fails.
- The plugin is responsible for the threads it starts itself. `Host` works only on the plugin thread.
- If a plugin changes data that the game saves, the change can end up in the save and stay there.

## ABI

`sea_sdk::abi` is the whole contract. It holds `repr(C)` records that start with their size. New fields come only
at the end. A plugin has one export, `sea_plugin`. The version is 1.5. A plugin built with `sea-sdk` 0.3.0 or 0.4.0 has ABI 1.5, and an older Sea refuses it. A plugin keeps working with a newer Sea of the
same major version. There is no C header yet.
