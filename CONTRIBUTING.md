# Contributing

## Rules

- **Clean room.** Do not copy code or byte patterns from sider or from any mod. Find addresses in the game itself.
  Learning from what a mod does is fine.
- **No game files** in the repo, not even a small one. No music, images or maps of someone else's pack.
- **`unsafe`** is allowed in `crates/sea-core`, for the plugin ABI in `crates/sea-sdk`, and in `plugins/` for the SDK's memory services.
  Every use needs a `SAFETY` comment. Everything else has `#![forbid(unsafe_code)]`.
- Never keep a pointer into the game between calls. Never make a `&T` to its memory. Copy values out instead.
- Configuration is TOML.
- One version for all crates except `sea-sdk`, set in the root `Cargo.toml`. A new feature, or a changed script or plugin API, raises the middle number.
  A fix raises the last number. A version bump also updates `version` in `starter/sea/sea.toml`. A test checks it.
  Write what changed for players and mod authors in `CHANGELOG.md`. The website does not build without it.
- `sea-sdk` is published to crates.io and has its own version, in `crates/sea-sdk/Cargo.toml`, and its own [changelog](crates/sea-sdk/CHANGELOG.md).

## License of what you send

Your code goes under the license of the folder it lands in: MIT in `crates/sea-sdk`, `plugins/match-log`, `starter/` and the examples in `docs/`,
and the GPL with its [exception](LICENSE-EXCEPTION.md) everywhere else. You keep the copyright. By sending a change, you also allow brilyyy
to give it out under other terms.

## Layout

| Folder | |
|---|---|
| `crates/sea-core` | `sea.dll`: the hooks, overlay, input and sound inside the game. Starts in `src/startup.rs`; each folder beside it is one feature |
| `crates/sea-script` | the Luau host and its API |
| `crates/sea-shader` | the CPK reader, shader checks, pack merging and the `sea-shader` tool |
| `crates/sea-ui` | menu layout edits and the `sea-ui list` tool |
| `crates/sea-vfs` | the lookup of loose files |
| `crates/sea-sdk` | what native plugins are written with |
| `crates/sea-patcher` | makes the exe load `sea.dll` |
| `plugins/` | native plugins, one crate each, and `hookkit`, what some of them share |
| `starter/` | the `sea` folder a new user starts with |
| `website/` | the website, built from these documents ([README](website/README.md)) |

## Checks

Tests run on your own system, without the game:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings
cargo test --workspace --exclude match-log
cargo build --release --target x86_64-pc-windows-gnu --workspace
```

Tests marked `ignored` compare the signatures with the original exe. To run them, set `SEA_ORIGINAL` to the absolute path of a clean
`FL_2027.exe`. Then add `-- --include-ignored` to `cargo test`.

`sea.dll` and the plugins must not import `libgcc`, `libstdc++` or `libwinpthread`. Check with `x86_64-w64-mingw32-objdump -p sea.dll`.

Six examples of `sea-core` check parts of the DLL on Windows or Wine, without the game. `just wine-test` runs all but `crash` and needs only
Wine; set `SEA_WINE` if `wine` is not on the `PATH`. It uses a Wine prefix of its own under `target/`.

- `overlay` and `plugin` end with `PASS` in the log next to the exe. The `plugin` example needs `match_log.dll` and `hook_own.dll` beside it.
  `hook_own.dll` is an example plugin of `sea-sdk`.
- `shader` compiles and checks a vertex and pixel shader, checks compiler errors and prints `PASS`.
- `disk_path` prints `PASS`.
- `patch` changes code again and again while threads come and go, and prints `PASS`.
- `crash` leaves a report in `crash.log`.

## Release files

A normal build puts the paths of your computer into the DLLs. That includes your user name. To build files for others, use this:

```sh
map="$HOME=/home"; src="$PWD=/sea"
RUSTFLAGS="--remap-path-prefix=$map --remap-path-prefix=$src" \
CXXFLAGS="-ffile-prefix-map=$map -ffile-prefix-map=$src" CFLAGS="-ffile-prefix-map=$map -ffile-prefix-map=$src" \
CARGO_TARGET_DIR=target/dist cargo build --release --target x86_64-pc-windows-gnu --workspace
strings -a target/dist/x86_64-pc-windows-gnu/release/*.dll | grep -c "$HOME"   # must be 0
```

The DLLs are stripped. A second build does not lay out the code the same way. To keep the symbols for a crash report, build with
`CARGO_PROFILE_RELEASE_STRIP=none`. Keep a copy of that build. Then run `x86_64-w64-mingw32-strip` on the files you give out.

Put `crates/sea-core/assets/cascadia-mono/LICENSE` in the download. The font is inside `sea.dll`.
Put `LICENSE` and `LICENSE-EXCEPTION.md` in the download, and say where the source of that version is. The GPL asks for both.
Add the license texts of all crates that are in the files.
Put `docs/SCRIPTING.md` into the `sea` folder too. `sea/AGENTS.md` sends coding agents there.

## Reporting a crash

Before you start the game again, copy `sea/sea.log` and attach it. Say what was on screen and which mods were on.
The log holds file paths of your computer. Look through it before you post it.
