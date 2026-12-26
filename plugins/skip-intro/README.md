# skip-intro

Starts the game without the logos, licence screens and opening movie. It also goes past the title screen by itself.
This is a native plugin ([what that means](../../docs/PLUGINS.md)). It works only with the one game build Sea knows.
Another build is refused.

## Install

The download of Sea has it in `sea/mods/skip-intro`. If you build it yourself (see [PLUGINS](../../docs/PLUGINS.md#build-and-enable)),
copy `skip_intro.dll` to `sea/mods/skip-intro/plugin.dll`. Then add `"native:skip-intro"` to `mods` in `sea/sea.toml`:

```toml
[sea]
mods = ["native:skip-intro"]
```

## Setting

`config.toml` is optional. To change the setting, copy [`config.toml`](config.toml) to `sea/mods/skip-intro/config.toml`.
Set `title = false` to keep the title screen. You then press the button yourself.
When you update the mod, keep your own `config.toml`. Do not copy the shipped one over it.

## What it changes

The plugin changes two bytes of the game's code. The change is in memory only. No file on disk is changed.
Without the plugin, the next start is as before. `sea/sea.log` has a line for each of them.

The game does not wait for plugins. If this plugin loads too late, the logos and movie play as usual. Late loading can come from
a slow disk, a virus scanner, or a slow plugin before it. The log then says `intro: too late`. The title screen is still skipped.
