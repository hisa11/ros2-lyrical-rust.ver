#!/usr/bin/env bash
# C版とRust版の librcl.so を同じプロセスに読み込み、同じ乱数入力の結果を比べる（fuzz/rcl_names.c）。
#   tools/fuzz.sh [種] [倍率]      倍率1で約20秒。差があれば入力を表示する
set -euo pipefail
cd "$(dirname "$0")/.."
tools/dev.sh exec env LIB="/ws/${OVERLAY:-target/overlay/lib}/librcl.so" bash -euc '
  mkdir -p target/fuzz; export KS=$PWD/target/fuzz/keystore; mkdir -p "$KS/enclaves/a/b"
  includes=$(for d in /opt/ros/lyrical/include/*/; do printf -- "-I%s " "$d"; done)
  gcc -O1 -w -o target/fuzz/rcl_names fuzz/rcl_names.c $includes -Itarget/upstream/rcl/rcl/src \
    -L/opt/ros/lyrical/lib -lrcutils -lrcl_yaml_param_parser -ldl -Wl,-rpath-link,/opt/ros/lyrical/lib
  target/fuzz/rcl_names /opt/ros/lyrical/lib/librcl.so "$LIB" "$@"
' _ "$@"
