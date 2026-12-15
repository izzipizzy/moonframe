#!/bin/sh
# Each binary loads its own component sources via CARGO_MANIFEST_DIR.
# Keep the temporary directory until all comparisons are complete.
set -eu
out=$(cd "$1" && pwd)
base=c0ad46e7f1e9084c4d41bcc4e7bd5b0ad4c8c6b2
after=3264c67c8f1c859157ab389b6848f93906ddaa5b
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$out/target}"
core=crates/moonframe-core/src
ex=crates/moonframe-docs/examples
root=$PWD
git archive "$base" > "$out/reader.tar"
shift
for label in "$@"; do
    src="$out/src-$label"
    mkdir "$src"
    tar -xf "$out/reader.tar" -C "$src"
    case "$label" in
        base|baseCount) ;;
        reader|readerCount|reuse|reuseCount)
            cp "$core/read.rs" "$src/$core/"
            cp "$core/read/"*.rs "$src/$core/read/"
            git show "$after:app/components/conversation-list.luau" > "$src/app/components/conversation-list.luau"
            ;;
        *) echo "unknown label: $label" >&2; exit 1 ;;
    esac
    case "$label" in
        reuse*)
            sed '/list_id = "threads",/a\
            reuse_rows = true,
' "$ex/inbox/owner.luau" > "$src/$ex/inbox/owner.luau"
            ;;
    esac
    case "$label" in
        *Count)
            cp scripts/explorer/controls/allocations.rs "$src/$core/"
            (cd "$src" && patch -p1 < "$root/scripts/explorer/controls/allocations.patch")
            ;;
    esac
    (cd "$src" && cargo build --release --locked -p moonframe-docs --example inbox --example explorer)
    for bin in inbox explorer; do
        cp "$CARGO_TARGET_DIR/release/examples/$bin" "$out/$bin-$label"
    done
    "$out/inbox-$label" capture > "$out/$label.json"
done
