# Design

This explains why Sea is built the way it is. To learn how to use it, read [SCRIPTING](SCRIPTING.md) and [PLUGINS](PLUGINS.md).

## Principles

1. **The game never waits for a script.** Scripts publish data: rules, mounts and text. The hooks read immutable snapshots of that data.
2. **Declare, do not intercept.** No callback returns an answer to the game. Sometimes the answer depends on something that a script
   knows too late. Then the condition itself is data: `ctx.game.rule({ tournament = 86 }, { weather = "snow" })` is checked inside the hook.
3. **A script sees only its own folder**, and never an address.
4. **Undo is automatic.** What a script sets disappears when it is reloaded or turned off.
5. **The same rules everywhere:** `nil` removes a value or means unknown. The first mod in `mods` wins. Wrong arguments are an error in the script.
6. **What cannot be shown to be safe is not offered.**

Not planned: raw memory, FFI, `io`, network, a callback per frame, one mod reading another mod's tables, or running sider's Lua modules.

## Loading

`sea-patcher` adds a small stub to the exe. The stub loads `sea\sea.dll` before the game makes its window. The patcher keeps the
original exe. It refuses an exe it does not know. At run time, Sea checks the signature of every place it hooks. If one signature is
missing or not unique, Sea installs nothing.

## Files

- One mod is one folder. `mods` in `sea.toml` is both the list of active mods and their order.
- For one path, Sea looks in this order: the rules of all mods, then the mounts of all mods, then the `replace_cpk` folders, then the game's CPK.
  A file that cannot be used falls back to the next one.
- Sea resolves a replacement once for each load. It stays the same for all reads in that load. So saving a file during a load is harmless.
  The game often asks for a file's size before it loads the file. What Sea opens to answer that question stays open for up to two seconds, for that load.
- Sea does not scan the `replace_cpk` folders at start. A full scan of 300,000 files took 17 s. A folder is read when the game first asks
  for a file in it. That read happens on the game's loading thread, and Sea remembers the result. A folder is looked for only in the roots
  that hold its parent. Only a folder with a wanted file is listed.
- Sea checks the known folders again about every two seconds. So an added, removed or renamed file is seen after a few seconds.
  Sea checks folders, it does not watch them: Wine misses writes made from macOS.
- A mounted folder is one more such root of its own. It is not scanned. It is checked again while it is on.
- A broken `sea.toml` or mod is logged and turned off. It never stops the game.

## Scripts

- Luau, not LuaJIT. Luau is sandboxed, has limits for time and memory, and has no FFI.
- Each script has its own VM. All scripts run on one thread of Sea.
- Path rewrites are a table of exact paths, not a function. This follows from principle 1.
- `match_info` is one event with the latest known state. The game has no single place that marks the start or the end of a match.
- Camera, kits, weather and the rest are settings with a condition. The reason is the same.

## Native plugins

- A plugin is for what a script cannot do. A plugin has full access to the game. So it needs a second opt-in: a `native:` prefix
  before its id in `mods` in `sea.toml`.
- Records are C structures that start with their size. New fields go last. So an old plugin keeps working with a newer Sea.
- Events carry values, never pointers. Memory access is a separate, `unsafe` service.
- A plugin is never unloaded, because its code may be running. A change needs a restart.
- Other threads are suspended while a hook is written. A hook cannot be removed.
- Sea owns the name `sea:env` for the weather, and a plugin, the weather engine, owns the values (Sea 0.25.0). Readers depend
  on Sea and not on one engine, so another engine can take its place. Without an engine the block is empty and each mod
  keeps its own constants: Sea makes no values up.
