#!/bin/sh
# Reuse the archived two-inbox observation and add the current core key policy.
set -eu
d=${1:?empty scratch directory}
p=$PWD/scripts/explorer/identity
probe=$PWD/scripts/explorer/rune-bounds
core=crates/moonframe-core/src
render=crates/moonframe-rune/src/render
case ${2:?prepare, stock or narrow} in
    prepare)
        sh "$probe/build.sh" "$d" prepare
        (cd "$d/src" && patch -p1 < "$probe/paint.patch")
        ;;
    stock)
        cp "$core/node.rs" "$d/src/$core/"
        cp "$core/node/transition.rs" "$d/src/$core/node/"
        cp "$probe/rows.rs" "$d/src/$render/identity.rs"
        (cd "$d/src" && patch -p1 < "$p/host.patch" && patch -p1 < "$p/rows.patch")
        ;;
    narrow)
        test -x "$d/stock"
        (cd "$d/upstream" && patch -p1 < "$probe/window.patch")
        ;;
    *) exit 2 ;;
esac
if [ "$2" != prepare ]; then
    # Both adapter paths are in one executable. Leave the upstream source
    # untouched for stock, then change only the two overscan constants.
    sh "$probe/build.sh" "$d" eager
    mv "$d/eager" "$d/$2"
fi
