#!/bin/bash
# stability/wrap.c をRust版で動かす。 使い方: tools/dev.sh exec stability/wrap.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
. "$here/env.sh"
"$here/build.sh" wrap
position=$(nm -C "$OVERLAY/librcl.so" | awk '/rcl_wait::WAITS$/ {print $1}')
[ -n "$position" ] || { echo "番号の位置が分からない"; exit 1; }
variant rust "$BIN/wrap" "$position"
