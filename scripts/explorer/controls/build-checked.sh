#!/bin/sh
# Run from the repository root with a temporary output directory.
set -eu
out=$(cd "$1" && pwd)
shift
base=3264c67c8f1c859157ab389b6848f93906ddaa5b
root=$PWD
core=crates/moonframe-core/src
ex=crates/moonframe-docs/examples
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$out/target}"
if [ ! -f "$out/checked.tar" ]; then
    git archive "$base" > "$out/checked.tar"
fi
for build in "$@"; do
    src="$out/src-$build"
    mkdir "$src"
    tar -xf "$out/checked.tar" -C "$src"
    cp "$ex/churn.rs" "$src/$ex/"
    case "$build" in
        base|baseCount)
            cp "$core/tests.rs" "$src/$core/"
            cp "$core/tests/row_memory.rs" "$src/$core/tests/"
            ;;
        after|afterCount)
            cp -R "$core/." "$src/$core/"
            cp app/components/conversation-list.luau "$src/app/components/"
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
            if [ "$build" = afterCount ]; then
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
