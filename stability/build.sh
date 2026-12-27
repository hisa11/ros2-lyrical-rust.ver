#!/usr/bin/env bash
# stability/<名前>.cpp / .c を target/stability/ に作る。コンテナの中で、ROS の環境を読み込んで使う。
#   stability/build.sh soak clock_shim ...
# `// libs:` の行があれば実行ファイル、`// shared:` の行があれば LD_PRELOAD 用の .so にする。
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target/stability
includes=$(for d in /opt/ros/lyrical/include/*/; do printf -- "-I%s " "$d"; done)
for name in "$@"; do
  source=$(ls stability/"$name".c*)
  compiler=(gcc -std=gnu11); [ "${source##*.}" = c ] || compiler=(g++ -std=c++20)
  libraries=$(sed -nE 's,^// (libs|shared):,,p' "$source")
  output=target/stability/$name flags=()
  if grep -q '^// shared:' "$source"; then output+=.so; flags=(-shared -fPIC); fi
  [ "$output" -nt "$source" ] && continue
  "${compiler[@]}" -O2 -Wall -Wno-deprecated-declarations "${flags[@]}" -o "$output" "$source" $includes \
    -L/opt/ros/lyrical/lib $libraries -Wl,-rpath-link,/opt/ros/lyrical/lib
done
