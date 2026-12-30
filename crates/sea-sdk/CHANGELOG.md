# SDK changelog

What changed in each version of `sea-sdk`, newest first. Its version is not the version of Sea.

## 0.5.0 (2026-12-31)

The plugin ABI stays 1.5.

- `env`: the names and places of the shared weather `sea:env`. It needs Sea 0.25.0.
- `env`: the pitch for mods that move the ball (`grip`, `skid`, `roll`, `bounce`, `bite`, `spin_decay`, `puddles`) and `env::puddle_depth`.
- `SharedBlock::clear`, for Sea. `Publisher::set` also writes a block that was cleared.

## 0.4.0 (2026-12-29)

The plugin ABI stays 1.5, so a plugin built with it needs Sea 0.23.0 or newer.

- `Host::patch_call`: sends one `call` of the game to your code.
- `code`: the bytes of jumps and calls for `patch` and `near`.
- `memory`: checked reads and writes for detours and threads of your own, where `Host` cannot be used.
- `menu`: an overlay page of settings with the help of each row, and a safe save of `config.toml`.
- An `Error` turns into a `String` with `?`.

## 0.3.0 (2026-12-29)

Plugin ABI 1.5: a plugin built with it needs Sea 0.23.0 or newer.

- `Host::patch`: replaces code that `Host::hook` cannot, with the other threads suspended.
- `Host::near`: puts code in an executable page that a `rel32` reaches.
- Sea takes back the hooks and patches of a plugin that refuses to load.

## 0.2.0 (2026-12-29)

Plugin ABI 1.4: a plugin built with it needs Sea 0.22.0 or newer.

- `Host::publish` and `Host::shared`: numbers one plugin publishes and others read, also from a detour.
- `Nav`, `Host::bind_nav` and `Host::typing`: the standard keys of an overlay page, and a page that takes keys as they are.
- `MatchInfo::grass` and `MatchInfo::pitch`. A `MatchInfo` written out field by field needs them too.

## 0.1.0 (2026-12-28)

The first version with its own number. It has plugin ABI 1.3, so a plugin built with it needs Sea 0.20.0 or newer.
