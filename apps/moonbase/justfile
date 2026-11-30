default:
    @just --list

# Open Moonbase; edits to app/ show live.
run *args:
    cargo run --release -- {{args}}

# Load the app headlessly: every mod, component and provider, without a window.
check:
    cargo run --locked -- --check --no-user

# Type-check the app's Luau against types/moonframe.d.luau in strict mode.
types:
    #!/usr/bin/env bash
    set -euo pipefail
    lsp=$(scripts/setup-luau-lsp.sh)
    files=$(find app -name '*.luau' -not -name '*.d.luau' | sort)
    output=$("$lsp" analyze --flag:LuauSolverV2=true --platform=standard --definitions=@moonframe=types/moonframe.d.luau $files 2>&1 | grep -v '^\[INFO\]' || true)
    if [ -n "$output" ]; then
        echo "$output"
        exit 1
    fi
    echo "ok: types in app"

# Format Rust and TOML.
format:
    cargo fmt --all
    taplo fmt

# Check Rust and TOML formatting without writing.
format-check:
    cargo fmt --all -- --check
    taplo fmt --check

lint:
    cargo clippy --locked --all-targets -- -D warnings

test:
    cargo test --locked

check-file-size:
    bash scripts/check-file-size.sh

check-sorted:
    python3 scripts/test_check_sorted.py
    python3 scripts/check-sorted.py

# Sort every keep-sorted region in place.
sort:
    python3 scripts/check-sorted.py --fix

# What CI runs.
ci: format-check check-file-size check-sorted lint test check types

# Move Cargo.lock to the latest commit on Moonframe's main, then run `just ci`.
moonframe:
    cargo update -p moonframe
    @git diff --stat Cargo.lock

# Build a standalone app for this machine: target/bundle/Moonbase.app on macOS.
bundle:
    cargo run --release -- bundle
