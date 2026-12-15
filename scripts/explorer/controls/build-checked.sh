#!/bin/sh
# Run from the repository root with a temporary output directory.
set -eu
out=$(cd "$1" && pwd)
shift
base=3264c67c8f1c859157ab389b6848f93906ddaa5b
checked=1b1253bf6a57606846d14ad346de9bb916060a6b
comparison=checked
if [ "${1:-}" = --transfer ]; then
    comparison=transfer
    base=$checked
    shift
fi
root=$PWD
core=crates/moonframe-core/src
ex=crates/moonframe-docs/examples
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$out/target}"
if [ ! -f "$out/$comparison.tar" ]; then
    git archive "$base" > "$out/$comparison.tar"
fi
for build in "$@"; do
    case "$build" in
        baseThird|afterThird)
            src="$out/src-${build%Third}"
            cp "$ex/third.rs" "$src/$ex/"
            cp -R "$ex/third" "$src/$ex/"
            (cd "$src" && cargo build --locked --release -p moonframe-docs --example third)
            cp "$CARGO_TARGET_DIR/release/examples/third" "$out/third-${build%Third}"
            continue
            ;;
    esac
    src="$out/src-$build"
    mkdir "$src"
    tar -xf "$out/$comparison.tar" -C "$src"
    cp "$ex/churn.rs" "$src/$ex/"
    case "$build" in
        base|baseCount)
            cp "$core/tests.rs" "$src/$core/"
            cp "$core/tests/row_memory.rs" "$src/$core/tests/"
            ;;
        after|afterCount)
            if [ "$comparison" = transfer ]; then
                cp -R "$core/." "$src/$core/"
            else
                git archive "$checked" "$core" app/components/conversation-list.luau > "$out/reader-after.tar"
                tar -xf "$out/reader-after.tar" -C "$src"
            fi
            ;;
        *) echo "unknown build: $build" >&2; exit 1 ;;
    esac
    sed '/list_id = "threads",/a\
            reuse_rows = true,
' "$ex/inbox/owner.luau" > "$src/$ex/inbox/owner.luau"
    cd "$src"
    case "$build" in
        *Count)
            cp "$root/scripts/explorer/controls/allocations.rs" "$core/"
            if [ "$build" = afterCount ] || [ "$comparison" = transfer ]; then
                patch -p1 < "$root/scripts/explorer/controls/checked.patch"
            else
                patch -p1 < "$root/scripts/explorer/controls/allocations.patch"
            fi
            cargo build --locked --release -p moonframe-docs --example inbox
            ;;
        *)
            cargo build --locked --release -p moonframe-docs --example inbox --example churn --example explorer
            for name in churn explorer; do
                cp "$CARGO_TARGET_DIR/release/examples/$name" "$out/$name-$build"
            done
            cargo test --locked --release -p moonframe-core --lib tests::row_memory::measure_row_memory \
              -- --ignored --exact --nocapture --test-threads=1 > "$out/$build-memory.log"
            grep '^ROW_MEMORY,' "$out/$build-memory.log" | cut -d, -f2- > "$out/$build-memory.csv"
            ;;
    esac
    cp "$CARGO_TARGET_DIR/release/examples/inbox" "$out/inbox-$build"
    "$out/inbox-$build" capture > "$out/$build.json"
    cd "$root"
done
