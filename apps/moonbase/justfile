default:
    @just --list

# Open Moonbase; edits to crates/moonbase-app/app/ show live.
run *args:
    cargo run --release -p moonbase-app -- {{args}}

# Run the headless vault CLI (`just cli --vault ~/Moonbase search spaced`).
cli *args:
    cargo run --locked -p moonbase --no-default-features --bin moonbase-cli -- {{args}}

# Load the app headlessly: every mod, component and provider, without a window.
check:
    cargo run --locked -p moonbase-app -- --check --no-user

# Type-check both the standalone app and the embedded entry in strict mode.
types:
    #!/usr/bin/env bash
    set -euo pipefail
    lsp=$(scripts/setup-luau-lsp.sh)
    files=$(find crates/moonbase-app/app crates/moonbase/embed -name '*.luau' -not -name '*.d.luau' | sort)
    output=$("$lsp" analyze --flag:LuauSolverV2=true --platform=standard --definitions=@moonframe=types/moonframe.d.luau $files 2>&1 | grep -v '^\[INFO\]' || true)
    if [ -n "$output" ]; then
        echo "$output"
        exit 1
    fi
    echo "ok: types in crates/moonbase-app/app and crates/moonbase/embed"

# Format Rust and TOML.
format:
    cargo fmt --all
    taplo fmt

# Check Rust and TOML formatting without writing.
format-check:
    cargo fmt --all -- --check
    taplo fmt --check

lint:
    cargo clippy --locked --workspace --all-targets -- -D warnings
    cargo clippy --locked -p moonbase --no-default-features --all-targets -- -D warnings

test:
    cargo test --locked --workspace
    cargo test --locked -p moonbase --no-default-features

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
    cargo update -p moonframe -p moonframe-notes
    @git diff --stat Cargo.lock

# Build a standalone app for this machine: target/bundle/Moonbase.app on macOS.
bundle:
    cargo run --release -p moonbase-app -- bundle

# Package this Mac's release build as the Package workflow does (one architecture).
[macos]
package out="target/dist":
    cargo build --locked --release -p moonbase-app
    scripts/release/package-macos.sh {{out}} target/release/moonbase

# Static checks of the release scripts and workflows; publishes nothing.
release-check:
    for script in scripts/*.sh scripts/release/*.sh; do bash -n "$script" || exit; done
    actionlint
    zizmor .github/

# Publish main's HEAD as v<Cargo.toml's version> via release.yml; see docs/releasing.md.
release:
    #!/usr/bin/env bash
    set -euo pipefail
    git fetch --quiet origin main
    sha=$(git rev-parse origin/main)
    version=$(scripts/release/version.sh)
    test "$(git rev-parse HEAD)" = "$sha" || { echo "check out origin/main ($sha) first" >&2; exit 1; }
    test -z "$(git status --porcelain)" || { echo "the working tree is not clean" >&2; exit 1; }
    echo "Releasing v$version from $sha"
    gh workflow run release.yml --ref main -f expected_sha="$sha"

# Capture the real GPUI frame with the demo vault in an isolated folder.
# A process id as the view captures that running window instead.
screenshot output="target/screenshots/moonbase.png" view="library":
    #!/usr/bin/env bash
    set -euo pipefail
    if [[ {{quote(view)}} =~ ^[0-9]+$ ]]; then
        exec scripts/window.sh {{quote(output)}} {{quote(view)}}
    fi
    cargo build --locked -p moonbase-app --features capture
    python3 scripts/capture.py {{quote(output)}} {{quote(view)}}

# Retake the README's screenshots against the demo vault. Needs ImageMagick.
screenshots:
    #!/usr/bin/env bash
    set -euo pipefail
    if ioreg -n Root -d1 -a | grep -A1 CGSSessionScreenIsLocked | grep -q true; then
        echo "The screen is locked: GPUI draws only its first frame." >&2
        exit 1
    fi
    cargo build --locked -p moonbase-app --features capture
    for view in library journal workspace chat dark; do
        python3 scripts/capture.py "docs/screenshots/$view.png" "$view"
    done
    magick mogrify -resize 1800x -colors 256 docs/screenshots/*.png
