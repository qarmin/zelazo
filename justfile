set export := true

default:
    @just --list

# data_storer is $DATA_STORER (host:port); without it the tools try 127.0.0.1:8787, then the docker gateway
base_branch := "master"
# On Windows `python3` is the Microsoft Store stub, the interpreter is `python`.
python := if os_family() == "windows" { "python" } else { "python3" }
visual := "{{python}} -I tools/visual/compare_visuals.py tools/visual/screens.json"

alias screens := compare_screens_upload

## data_storer

# screens of ref against ref2 (default: the working tree), a report in tmp/visual/compare/, nothing sent
[group('data_storer')]
compare_screens ref ref2="" *args:
    -GIT_TERMINAL_PROMPT=0 timeout 30 git fetch --quiet --tags origin
    {{visual}} {{ref}} {{ref2}} {{args}}

# the same, sent to data_storer, which compares the snapshots it does not have yet; `just screens` is the working tree against the base branch
[group('data_storer')]
compare_screens_upload ref=base_branch ref2="" *args:
    -GIT_TERMINAL_PROMPT=0 timeout 30 git fetch --quiet --tags origin
    {{visual}} {{ref}} {{ref2}} --upload {{args}}

# the release before tag against tag, sent (for CI on a tag)
[group('data_storer')]
compare_screens_release tag *args:
    -GIT_TERMINAL_PROMPT=0 timeout 30 git fetch --quiet --tags origin
    {{visual}} --previous-version {{tag}} --upload {{args}}

# sends an existing report again (a run directory name in tmp/visual/compare/ or a path)
[group('data_storer')]
compare_screens_send run *args:
    {{visual}} --report {{run}} --upload {{args}}

# the films `--film` made (tmp/films/<script>/*.mp4), sent to data_storer as plain videos to play one by one; not a comparison
[group('data_storer')]
films_upload *args:
    {{python}} -I tools/films/upload_films.py {{args}}

# made-up screens without building anything, to check the tool and a server
[group('data_storer')]
compare_screens_test project="zelazo-screens-test" *args:
    {{visual}} --fake --upload --project {{project}} {{args}}

# deletes exported revisions, their builds and cached screenshots; reports stay
[group('data_storer')]
compare_screens_clean:
    {{visual}} --clean

# local data_storer on 127.0.0.1:8787 (tools/data_storer), data in tools/data_storer/data
[group('data_storer')]
data_storer_run:
    cd tools/data_storer && cargo run --release -- --data-dir data --listen 127.0.0.1:8787

## fix

# fmt + clippy --fix + fmt (before a commit)
[group('fix')]
fix:
    tools/timed.sh fmt cargo +nightly fmt
    tools/timed.sh clippy-fix cargo clippy --fix --allow-dirty --allow-staged --all-features --all-targets
    tools/timed.sh fmt cargo +nightly fmt
    cargo fmt 2>/dev/null
    just fix-python

# clippy --fix without formatting, for the edit loop
[group('fix')]
fix-noformat:
    tools/timed.sh clippy-fix cargo clippy --fix --allow-dirty --allow-staged --all-features --all-targets

# before a commit: formatting, automatic fixes and clippy with warnings as errors, no tests
lint: fix
    tools/timed.sh clippy cargo clippy --all-features --all-targets -- -D warnings

# after every change in the edit loop: automatic fixes and clippy with warnings as errors, no formatting, no tests
lint-noformat: fix-noformat
    tools/timed.sh clippy cargo clippy --all-features --all-targets -- -D warnings

# everything at once, only when asked: fix, clippy with warnings as errors, all tests, every example run once
[group('fix')]
check: fix
    tools/timed.sh clippy cargo clippy --all-features --all-targets -- -D warnings
    tools/timed.sh test cargo nextest run --all-features --all-targets --no-fail-fast
    tools/timed.sh test-doc cargo test --all-features --doc
    for manifest in examples/*/Cargo.toml; do just examples/smoke "$(basename "$(dirname "$manifest")")"; done

## test

[group('test')]
test:
    tools/timed.sh test cargo nextest run --all-features --all-targets --no-fail-fast
    tools/timed.sh test-doc cargo test --all-features --doc

# the API documentation, private items included, without a warning (broken or ambiguous links)
[group('test')]
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace --all-features --document-private-items

# a saved scene (`--png FILE --scene FILE`, the protocol's `screenshot` with `scene`, `Harness::save_scene`) drawn by every renderer without its application: info, render, compare, shrink, bench; without arguments the usage
[group('test')]
replay *args:
    cargo run --quiet -p zelazo-gpu --example replay -- {{args}}

# every feature alone (pairs for zelazo-shell) and every combination of the other crates with features build without warnings (cargo-hack)
[group('test')]
features:
    #!/usr/bin/env bash
    set -euo pipefail
    # Not RUSTFLAGS=-D warnings: changed flags would rebuild every dependency, here and in the next ordinary build.
    log="$(mktemp)"
    cargo hack check --feature-powerset --depth 2 --at-least-one-of wgpu,glow,cpu --at-least-one-of x11,wayland --no-dev-deps -p zelazo-shell 2>&1 | tee "$log"
    # Without a renderer of its own zelazo-gpu leaves dependencies unused, which cargo warns of.
    cargo hack check --feature-powerset --at-least-one-of wgpu,glow --no-dev-deps -p zelazo-gpu 2>&1 | tee -a "$log"
    cargo hack check --feature-powerset --no-dev-deps -p zelazo-protocol -p zelazo-text 2>&1 | tee -a "$log"
    if grep -q "^warning" "$log"; then rm "$log"; echo "warnings above"; exit 1; fi
    rm "$log"

# a real window on a private X server (Xvfb): input through X, the screen equal to the reference frame, idle = 0 frames
[group('test')]
test-window:
    tools/timed.sh test-window tools/test_window_xvfb.sh

# a real window on the Windows desktop with every renderer: Win32 input (SendInput: Unicode, AltGr on the Polish layout, the clipboard with CRLF, quarter wheel notches), resize, a dragged border, minimize, maximize, the screen equal to the reference frame, idle = 0 frames; then the icon in the tray with its menu, the file chooser opened, saved, a folder picked and cancelled, answered by window messages, and hot reload (a touched source restarts settings on its page); takes the mouse and keyboard for about two minutes
[group('test')]
test-window-windows:
    cargo build -p zelazo-example-editor -p zelazo-example-background_job
    cargo build -p zelazo-app --example file_dialog_probe
    tools/timed.sh test-window-windows {{python}} -I tools/windows_e2e.py target/debug/editor.exe tmp/windows-e2e
    tools/timed.sh test-tray-windows {{python}} -I tools/windows_tray_e2e.py target/debug/background_job.exe tmp/windows-tray
    tools/timed.sh test-dialog-windows {{python}} -I tools/windows_dialog_e2e.py target/debug/examples/file_dialog_probe.exe tmp/windows-dialog
    tools/timed.sh test-hot-restart-windows {{python}} -I tools/hot_restart_e2e.py

# windows under a private headless GNOME mutter: the monitor's scale changed under the gallery (Wayland), a minimized camera wall (X11)
[group('test')]
test-mutter:
    tools/timed.sh test-mutter tools/test_window_mutter.sh

# the buttons of winit's title bar on a private headless GNOME mutter, pressed by a pointer of the compositor: only a press and a release on close close the window
[group('test')]
test-title-bar:
    tools/timed.sh test-title-bar tools/test_title_bar_mutter.sh

# the gallery in a Wayland window on a headless weston (no monitor): every renderer presents, matches the reference, resizes, closes
[group('test')]
test-weston:
    tools/timed.sh test-weston tools/test_window_weston.sh

## build time budget
# end-to-end scenarios (tools/e2e/scenarios), each its own application in --stdio mode, N at a time: just e2e -j 8
[group('test')]
e2e *args:
    tools/timed.sh e2e {{python}} -I tools/e2e/run.py {{args}}

# After a one line edit, a crate and its tests must rebuild fast: the edit-test loop is the product's main promise.

# edit-rebuild time of every crate against the budget (BUDGET_SECONDS, default 3)
[group('test')]
build-times:
    tools/timed.sh build-times tools/build_times.sh

## benchmark

# A-B-A benchmark of a base commit against the working tree (builds cached per commit, report in tmp/benchmark/); only warns
[group('test')]
stable_benchmark ref *args:
    tools/stable_benchmark.sh {{ref}} {{args}}

## cross
# The core must build for every desktop target without extra configuration (pure Rust, no C toolchain needed).

# check the workspace for aarch64 Linux, Windows and macOS
[group('cross')]
cross:
    tools/timed.sh cross-aarch64 cargo zigbuild --target aarch64-unknown-linux-gnu.2.28 --workspace
    tools/timed.sh cross-windows cargo check --target x86_64-pc-windows-gnu --workspace --all-targets
    tools/timed.sh cross-macos cargo check --target aarch64-apple-darwin --workspace --all-targets

# the core and the shell's CPU renderer for the browser (`wasm32-unknown-unknown`); the shell needs `--no-default-features` there
[group('cross')]
cross-wasm:
    tools/timed.sh cross-wasm cargo check --target wasm32-unknown-unknown -p zelazo-widgets -p zelazo-gpu
    tools/timed.sh cross-wasm-shell cargo check --target wasm32-unknown-unknown -p zelazo-shell --no-default-features --features cpu,wgpu

# the gallery as an APK on the connected Android device, or in the headless emulator when none is connected (`just android --emulator`); screenshot in tmp/screens/android.png
[group('cross')]
android *args:
    tools/timed.sh android tools/android_run.sh {{args}}

# the same, but starts the app and returns (screenshot in tmp/screens/android.png)
[group('cross')]
androidd *args:
    tools/timed.sh androidd tools/android_run.sh --detach {{args}}

# the gallery for the browser into tmp/web (index.html, wasm module and script); `web-build --release` for the optimised module, `web-build --deploy` adds fat LTO (slow, for a deploy only)
[group('cross')]
web-build *args:
    tools/timed.sh web-build tools/web_build.sh {{args}}

# serves tmp/web on http://localhost:8000 and opens it in the browser (build it first with `just web-build`; `--no-open` keeps the browser closed)
[group('cross')]
web-serve *args:
    python3 -I tools/web_serve.py {{args}}

# builds an application for the browser (gallery or eguirs) and opens it: `just web eguirs`
[group('cross')]
web app="gallery" *args:
    WEB_APP={{app}} tools/timed.sh web-build tools/web_build.sh {{args}}
    python3 -I tools/web_serve.py

# builds the gallery for the browser, loads it in headless Chromium (the CPU renderer, then wgpu on WebGL 2 and WebGPU), takes screenshots into tmp/screens/web_*.png and checks them
[group('test')]
web-test: web-build
    tools/timed.sh web-test python3 -I tools/web_test.py tmp/web tmp/screens
    tools/timed.sh web-test-gpu python3 -I tools/web_test_gpu.py tmp/web tmp/screens

# builds eguirs for the browser and checks that the page starts, draws, answers the protocol and does not panic
[group('test')]
web-test-eguirs:
    WEB_APP=eguirs tools/timed.sh web-build tools/web_build.sh
    tools/timed.sh web-test-eguirs python3 -I tools/web_test_eguirs.py tmp/web tmp/screens

# every test on aarch64 under qemu-user: golden screenshots and pinned values must be identical on both architectures
[group('cross')]
test-aarch64:
    tools/timed.sh test-aarch64 tools/test_qemu_aarch64.sh

## install

# Bumps only incompatible (major) version requirements in Cargo.toml, compatible ones are left to `cargo update` (needs cargo-edit, see `doctor`)
[group('install')]
upgrade:
    cargo upgrade --compatible ignore --incompatible allow
    cargo update

## setup
# doctor = read-only check that what the rest of this justfile needs is actually installed;
# exits non-zero if something required is missing. Add project-specific checks directly in
# this recipe when needed - e.g. a pinned nightly date, a minimum tool version, a system
# library the project links against (pkg-config --exists foo). Never call sudo here: print
# the one-line install command instead and let the human decide whether to run it.
#
# setup = installs whatever `doctor` flags as missing, but only Rust-toolchain-level and
# cargo-installable things, plus (Debian/Ubuntu, via sudo) the system packages of the benchmarks and window tests.
#
# sync = non-Rust dependency sync only (npm ci, a Python venv, a frontend asset build, ...).
# Most pure-Rust projects don't need this at all - leave the body empty or delete the recipe.

# read-only health check
[group('setup')]
doctor:
    #!/usr/bin/env bash
    set +e
    fail=0
    # Shows versions (the first line of the command's stdout+stderr), not just OK/MISSING - otherwise
    # "present" can mean too old for anything to work.
    check() {
        local name="$1"; shift
        local out
        if out="$("$@" 2>&1)"; then
            printf "  [OK]   %-32s %s\n" "$name" "$(head -n1 <<<"$out")"
        else
            printf "  [MISSING] %s\n" "$name"
            fail=$((fail + 1))
        fi
    }
    info() {
        local name="$1"; shift
        local out
        if out="$("$@" 2>&1)"; then
            printf "  [OK]   %-32s %s\n" "$name" "$(head -n1 <<<"$out")"
        else
            printf "  [-]    %s (optional)\n" "$name"
        fi
    }

    echo "Toolchain Rust:"
    check "rustc"              rustc --version
    check "cargo"              cargo --version
    check "toolchain nightly"  rustup run nightly rustc --version
    check "rustfmt (nightly)"  rustup run nightly cargo fmt --version
    check "clippy"             cargo clippy --version
    check "cargo-edit (cargo upgrade)" cargo upgrade --version

    echo ""
    echo "Optional tools (needed only by specific recipes):"
    info "cargo-hack (do 'just features')" cargo hack --version
    info "samply"                          samply --version
    info "heaptrack"                       heaptrack --version
    info "perf"                            perf --version
    info "llvm-symbolizer (do 'just runs')" bash -c "command -v llvm-symbolizer"
    info "nightly: rust-src (do 'just runs')" bash -c "rustup component list --toolchain nightly --installed | grep -q rust-src"
    info "nightly: llvm-tools-preview (do 'just runs')" bash -c "rustup component list --toolchain nightly --installed | grep -q llvm-tools"

    echo ""
    echo "Cross-compilation (for 'just cross'):"
    info "cargo-zigbuild"                       cargo zigbuild --version
    info "zig"                                  zig version
    info "target x86_64-unknown-linux-gnu"      bash -c "rustup target list --installed | grep -q x86_64-unknown-linux-gnu"
    info "target x86_64-pc-windows-gnu"         bash -c "rustup target list --installed | grep -q x86_64-pc-windows-gnu"
    info "target aarch64-unknown-linux-gnu"     bash -c "rustup target list --installed | grep -q aarch64-unknown-linux-gnu"
    info "target aarch64-apple-darwin"          bash -c "rustup target list --installed | grep -q aarch64-apple-darwin"
    info "mingw-w64 (x86_64-w64-mingw32-gcc)"   bash -c "command -v x86_64-w64-mingw32-gcc"

    echo ""
    echo "Window and GPU (for 'just test-window' and the zelazo-gpu tests):"
    info "adapter Vulkan (vulkaninfo)"          bash -c "vulkaninfo --summary | grep -m1 deviceName"
    info "Xvfb (xvfb-run)"                      bash -c "command -v xvfb-run"
    info "xdotool"                              bash -c "command -v xdotool"
    info "ImageMagick (import, convert)"        bash -c "command -v import && command -v convert"

    echo ""
    if [ "$fail" -eq 0 ]; then
        echo "All OK."
    else
        echo "$fail required tools missing - run 'just setup' to install them."
        exit 1
    fi

# installs whatever `doctor` flagged as missing
[group('setup')]
setup:
    #!/usr/bin/env bash
    set -e
    rustup run nightly rustc --version >/dev/null 2>&1 || rustup toolchain install nightly
    rustup component add rustfmt --toolchain nightly
    rustup component add clippy
    rustup component add rust-src --toolchain nightly
    rustup component add llvm-tools-preview --toolchain nightly
    command -v cargo-upgrade >/dev/null 2>&1 || cargo install cargo-edit --locked

    rustup target add x86_64-unknown-linux-gnu
    rustup target add x86_64-pc-windows-gnu
    rustup target add aarch64-apple-darwin
    rustup target add aarch64-unknown-linux-gnu
    command -v cargo-zigbuild >/dev/null 2>&1 || cargo install cargo-zigbuild --locked
    command -v cargo-hack >/dev/null 2>&1 || cargo install cargo-hack --locked

    # No sudo needed: unpacks straight into ~/.cargo, which is already on PATH. Pinned to
    # x86_64-linux - bump the version or adjust the tarball name for other platforms.
    if ! command -v zig >/dev/null 2>&1; then
        zig_version="0.16.0"
        zig_home="$HOME/.cargo/zig-x86_64-linux-${zig_version}"
        mkdir -p "$HOME/.cargo/bin"
        if [ ! -x "$zig_home/zig" ]; then
            curl -fsSL "https://ziglang.org/download/${zig_version}/zig-x86_64-linux-${zig_version}.tar.xz" \
                | tar -C "$HOME/.cargo" -xJf -
        fi
        ln -sf "$zig_home/zig" "$HOME/.cargo/bin/zig"
    fi

    if ! command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
        echo "mingw-w64 not found - install: sudo apt install gcc-mingw-w64-x86-64"
    fi

    # Benchmarks and window tests: Xvfb (also on Wayland, runs apart from your session), lavapipe (software
    # Vulkan), headers gpui links against (xkbcommon-x11). Debian/Ubuntu only; sudo asks for the password.
    if command -v apt-get >/dev/null 2>&1; then
        packages="xvfb xdotool imagemagick mesa-vulkan-drivers libvulkan1 vulkan-tools libxkbcommon-dev libxkbcommon-x11-dev libxcb-xkb-dev libwayland-dev libx11-dev libfontconfig-dev mold"
        missing=""
        for package in $packages; do
            dpkg -s "$package" >/dev/null 2>&1 || missing="$missing $package"
        done
        if [ -n "$missing" ]; then
            echo "Installing system packages:$missing"
            sudo apt-get install -y $missing
        fi
    else
        echo "No apt-get - install manually: Xvfb, xdotool, lavapipe (mesa vulkan), xkbcommon-x11, wayland and fontconfig headers"
    fi

    echo "Done - run 'just doctor' to verify."

# non-Rust dependency sync (npm/python/...), mostly empty for a pure-Rust project
[group('setup')]
sync:
    # cd frontend && npm ci && npm run build
    uv sync --locked

## benchmarks (all frontends, one local CSV per machine in benchmarks/results/ (not committed), see tools/benchmark and docs/results/DIFFERENCES_PERFORMANCE.md)

# quick pass: every frontend on cpu and the real GPU (vulkan, gl; zelazo also on its glow renderer: glow-es3, glow-es2) when DISPLAY is set, else on the software ones (lavapipe, gl-software, glow-es3-software, glow-es2-software), 2 s a run; a scenario that timed out is not repeated
[group('benchmark')]
benchmark *args:
    {{python}} -I tools/benchmark/run.py {{args}}
    {{python}} -I tools/benchmark/report.py

# for reports: 4 s a run, 2 repeats, the extra zelazo scenarios (hours; `--backend X` narrows it)
[group('benchmark')]
benchmark_full *args:
    {{python}} -I tools/benchmark/run.py --seconds 4 --repeat 2 --extra {{args}}
    {{python}} -I tools/benchmark/report.py

# one frontend, optionally on named backends: `just benchmark_one egui`, `just benchmark_one zelazo cpu lavapipe`
[group('benchmark')]
benchmark_one frontend *backends:
    {{python}} -I tools/benchmark/run.py --frontend {{frontend}} $(for b in {{backends}}; do printf -- '--backend %s ' "$b"; done)
    {{python}} -I tools/benchmark/report.py

# resident memory over a minute per scenario, a steady growth is a leak: `just benchmark_leaks --frontend zelazo --scenario text_wall`
[group('benchmark')]
benchmark_leaks *args:
    {{python}} -I tools/benchmark/leak_check.py {{args}}

# the newest run against the one before it in benchmarks/results/*.csv: cells that moved by more than 15%, exit 1 on a slowdown
[group('benchmark')]
benchmark_compare *args:
    {{python}} -I tools/benchmark/compare.py {{args}}

# every scenario of one frontend under perf, a profile per scenario in benchmarks/perf/: `just bench_perf zelazo`, `just bench_perf zelazo --backend vulkan --scenario text_wall`; needs kernel.perf_event_paranoid <= 2 (`sudo sysctl kernel.perf_event_paranoid=1`)
[group('benchmark')]
bench_perf frontend *args:
    {{python}} -I tools/benchmark/perf_run.py {{frontend}} {{args}}

# a picture of every frontend on the same scenario and a contact sheet in benchmarks/shots/, to see that they show the same thing: `just benchmark_shots --scenario card_spot_500`
[group('benchmark')]
benchmark_shots *args:
    {{python}} -I tools/benchmark/shots.py {{args}}

# screenshots of every frontend x backend x scenario grouped per scenario in tmp/benchmarks_screens/ (taken 0.5 s and 2 s after the start, contact sheet per scenario, failed jobs in index.md), to see that each scenario shows what it measures: `just benchmark_screens`, `just benchmark_screens --frontend egui --scenario cost_slider --at 1`
[group('benchmark')]
benchmark_screens *args:
    {{python}} -I tools/benchmark/screens.py {{args}}

# build times and binary sizes (clean and after an edit, dev and release) of every frontend into spikes/results/compile.tsv; run on a quiet machine, takes a long time: `just benchmark_build slint`
[group('benchmark')]
benchmark_build *args:
    {{python}} -I tools/benchmark/build_times.py $(for f in {{args}}; do printf -- '--frontend %s ' "$f"; done)
    {{python}} -I tools/benchmark/report.py

# docs/results/DIFFERENCES_PERFORMANCE.md from the results already in benchmarks/results/
[group('benchmark')]
benchmark_report:
    {{python}} -I tools/benchmark/report.py

[group('fix')]
fix-python:
    uv run ruff format
    uv run ruff check --fix
    uv run pyrefly check

[group('fix')]
lint-python:
    uv run ruff format --check
    uv run ruff check
    uv run pyrefly check
