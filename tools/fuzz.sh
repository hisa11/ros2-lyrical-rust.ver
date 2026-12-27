#!/usr/bin/env bash
# C版とRust版に同じ乱数入力を与えて結果を比べる。差があれば入力を表示し、0以外で終わる。
#   tools/fuzz.sh names [種] [倍率]    librcl.so の名前・引数の解析（fuzz/rcl_names.c）。倍率1で約20秒
#   tools/fuzz.sh yaml [種] [件数]     librcl_yaml_param_parser.so（fuzz/yaml.c）。30万件で約20秒
set -euo pipefail
cd "$(dirname "$0")/.."
KIND=${1:?names か yaml}; shift
tools/dev.sh exec env KIND="$KIND" RUST="/ws/${OVERLAY:-target/overlay/lib}" bash -euc '
  C=/opt/ros/lyrical/lib
  mkdir -p target/fuzz
  includes=$(for d in /opt/ros/lyrical/include/*/; do printf -- "-I%s " "$d"; done)
  build() { gcc -O1 -w -o "target/fuzz/$1" "fuzz/$1.c" $includes -Itarget/upstream/rcl/rcl/src -L$C "${@:2}" -lrcutils -ldl -Wl,-rpath-link,$C; }
  case $KIND in
    names)
      export KS=$PWD/target/fuzz/keystore; mkdir -p "$KS/enclaves/a/b"
      build rcl_names -lrcl_yaml_param_parser
      target/fuzz/rcl_names $C/librcl.so "$RUST/librcl.so" "$@" ;;
    yaml)
      build yaml
      target/fuzz/yaml $C/librcl_yaml_param_parser.so "$RUST/librcl_yaml_param_parser.so" "$@" ;;
  esac
' _ "$@"
