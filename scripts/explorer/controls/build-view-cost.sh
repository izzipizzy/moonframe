#!/bin/sh
# From the repository root, pass an empty temporary directory. Keep the
# archive around until the measurements finish (CARGO_MANIFEST_DIR).
set -eu
out=$(cd "$1" && pwd)
src="$out/src"
mkdir "$src"
base=590f0222677b06de14e4b72fe3de575c8586c4ec
after=c0ad46e7f1e9084c4d41bcc4e7bd5b0ad4c8c6b2
core=crates/moonframe-core/src
ex=crates/moonframe-docs/examples
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$out/target}"
git archive "$base" > "$out/base.tar"
tar -xf "$out/base.tar" -C "$src"
cp "$ex/inbox.rs" "$ex/explorer.rs" "$src/$ex/"
cp "$ex/explorer/view_bench.rs" "$src/$ex/explorer/"
root=$PWD
build() {
    label=$1
    shift
    tar -xf "$out/base.tar" -C "$src" "$core" "$ex/inbox/stages.rs"
    for part in "$@"; do
        case "$part" in
            fields)
                git show "$after:$core/read.rs" > "$src/$core/read.rs"
                git show "$after:$core/read/fields.rs" > "$src/$core/read/fields.rs"
                ;;
            nodes)
                git archive "$after" "$core/node/read.rs" "$core/node/read" > "$out/nodes.tar"
                tar -xf "$out/nodes.tar" -C "$src"
                touch "$src/$core/node/read.rs"
                ;;
            prelude)
                cp "$core/prelude.luau" "$core/vm.rs" "$src/$core/"
                ;;
            probe)
                (cd "$src" && patch -p1 < "$root/scripts/explorer/controls/view-cost.patch")
                ;;
        esac
    done
    # Restoring an older source date must invalidate the previous build.
    touch "$src/$core/module.rs" "$src/$ex/inbox/stages.rs"
    (cd "$src" && cargo build --release --locked -p moonframe-docs --example inbox --example explorer)
    for bin in inbox explorer; do
        cp "$CARGO_TARGET_DIR/release/examples/$bin" "$out/$bin-$label"
    done
}
build before
build after fields nodes prelude
build beforeProbe probe
build fieldsProbe fields probe
build treeProbe fields nodes probe
build afterProbe fields nodes prelude probe
