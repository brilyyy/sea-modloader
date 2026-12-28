# Recipes for the checks and tools of CONTRIBUTING.md and website/README.md. `just` lists them.
import? 'private/justfile'

win := "x86_64-pc-windows-gnu"
dlls := "target/dist" / win / "release"
wine_examples := "disk_path shader plugin overlay patch"

# list the recipes
default:
    @just --list

# --- Rust ---

# format the code
fmt:
    cargo fmt --all

# check the formatting
fmt-check:
    cargo fmt --all --check

# clippy for Windows, warnings are errors
clippy:
    cargo clippy --workspace --all-targets --target {{win}} -- -D warnings

# tests on this system, without the game
test *args:
    cargo test --workspace --exclude match-log {{args}}

# with the signature tests, needs SEA_ORIGINAL (a clean FL_2027.exe)
test-exe:
    test -n "$SEA_ORIGINAL"
    cargo test --workspace --exclude match-log -- --include-ignored

# release build of the DLLs and the patcher for Windows
build:
    cargo build --release --target {{win}} --workspace

# build the sea-core examples (run them on Windows or Wine)
examples:
    cargo build --release --target {{win}} -p sea-core --examples

# run the examples in Wine without the game: SEA_WINE is the `wine` to use
wine-test: examples
    #!/usr/bin/env bash
    set -uo pipefail
    cargo build --release --target {{win}} -p match-log || exit 1
    cargo build --release --target {{win}} -p sea-sdk --examples || exit 1
    built="${CARGO_TARGET_DIR:-target}/{{win}}/release"
    wine="${SEA_WINE:-wine}"
    # A prefix of its own, never the one of a game.
    export WINEPREFIX="$PWD/target/wine-test/prefix" WINEDEBUG=-all
    run="$PWD/target/wine-test/run"
    rm -rf "$run" && mkdir -p "$run" "$WINEPREFIX" || exit 1
    cp "$built"/examples/*.exe "$built"/examples/*.dll "$built/match_log.dll" "$run/" || exit 1
    cd "$run"
    failed=0
    for name in {{wine_examples}}; do
        # Into a file: Wine's background programs keep a pipe open.
        perl -e 'alarm 90; exec @ARGV' "$wine" "./$name.exe" > "$name.out" 2>&1 < /dev/null
        if grep -q '^PASS' "$name.out"; then echo "PASS $name"; else
            echo "FAIL $name, see $run/$name.out"; tail -5 "$name.out"; failed=1
        fi
    done
    "$(dirname "$(command -v "$wine")")/wineserver" -k 2> /dev/null
    exit $failed

# everything CONTRIBUTING.md asks for, plus the website
check: fmt-check clippy test build web-check

# release files without the paths of this computer
dist:
    RUSTFLAGS="--remap-path-prefix=$HOME=/home --remap-path-prefix=$PWD=/sea" \
    CXXFLAGS="-ffile-prefix-map=$HOME=/home -ffile-prefix-map=$PWD=/sea" \
    CFLAGS="-ffile-prefix-map=$HOME=/home -ffile-prefix-map=$PWD=/sea" \
    CARGO_TARGET_DIR=target/dist cargo build --release --target {{win}} --workspace
    just dist-check

# the DLLs name no home folder and import no MinGW runtime
dist-check:
    ! strings -a {{dlls}}/*.dll | grep -F "$HOME"
    for f in {{dlls}}/*.dll; do ! x86_64-w64-mingw32-objdump -p "$f" | grep -E "DLL Name: lib(gcc|stdc\+\+|winpthread)" || exit 1; done

# run sea-patcher
patch *args:
    cargo run -p sea-patcher -- {{args}}

# run the menu layout tool, for example `just ui list`
ui *args:
    cargo run -p sea-ui -- {{args}}

clean:
    cargo clean

# --- Website ---

# install the website's packages
[working-directory: 'website']
web-install:
    vp install

# development server on http://localhost:5173
[working-directory: 'website']
dev *args:
    vp run dev {{args}}

# build the site to website/dist/client
[working-directory: 'website']
web-build:
    vp run build

# serve the built site on http://localhost:4173
[working-directory: 'website']
serve: web-build
    vp run serve

[working-directory: 'website']
web-test:
    vp run test

# type check, lint, tests, build
[working-directory: 'website']
web-check:
    vp run check
