#!/bin/sh
# Extra diagnostics in a fresh pair of binaries, outside timing.
set -eu
here=$PWD/scripts/explorer/rune-bounds
dest=${1:?new directory}
sh "$here/build.sh" "$dest" prepare
(cd "$dest/src" && patch -p1 < "$here/paint.patch")
for v in eager indexed; do
    sh "$here/build.sh" "$dest" "$v"
    RUNE_VALIDATE=1 "$dest/$v" tests::inbox::two_inboxes --nocapture > "$dest/$v.txt" 2>&1
done
