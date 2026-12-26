#!/usr/bin/env bash
# 上流の不具合を再現するプログラム（regress/<ライブラリ>.c）を、C版とRust版の両方で走らせて並べる。
#   tools/regress.sh rcl [Rust版の置き場。既定は target/overlay/lib]
set -euo pipefail
cd "$(dirname "$0")/.."
NAME=${1:?library name}; OVERLAY=${2:-target/overlay/lib}
tools/dev.sh exec env NAME="$NAME" OVERLAY="/ws/$OVERLAY" bash -ec '
  source /opt/ros/lyrical/setup.bash
  set -u
  mkdir -p target/regress
  includes=$(for d in /opt/ros/lyrical/include/*/; do printf -- "-I%s " "$d"; done)
  libraries=$(sed -n "s|^// libs: ||p" "regress/$NAME.c")
  gcc -O2 -Wall -Wextra -Wno-unused-parameter -o "target/regress/$NAME" "regress/$NAME.c" $includes -L/opt/ros/lyrical/lib \
    $libraries -Wl,-rpath-link,/opt/ros/lyrical/lib -lpthread
  set +e
  ulimit -v 8000000  # 終わらずにメモリを食い続ける項目があるため
  status=0
  printf "%-32s %-52s %s\n" "" C Rust
  for test in $("target/regress/$NAME"); do
    for variant in c rust; do
      path=$LD_LIBRARY_PATH
      [ $variant = rust ] && path=$OVERLAY:$path
      result=$(LD_LIBRARY_PATH=$path timeout 20 "target/regress/$NAME" "$test" 2>/dev/null)
      code=$?
      [ $code -gt 2 ] && result="crash: exit $code"
      [ $code = 124 ] && result="hang"
      eval "$variant=\$result"
    done
    printf "%-32s %-52s %s\n" "$test" "$c" "$rust"
    [ "$rust" = ok ] || status=1
  done
  exit $status
' 2>&1 | grep -v "Aborted\|Segmentation"
exit "${PIPESTATUS[0]}"
