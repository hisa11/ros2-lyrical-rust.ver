#!/usr/bin/env bash
# upstream のテストを C版 → Rust版 の順に、同じテストバイナリで走らせて差分を出す。
#   tools/conformance.sh rcutils            両方
#   VARIANTS=rust tools/conformance.sh rcl  Rust版だけ（Cの結果は前回分を使う）
#   ONLY="librcutils.so" ...                Rust版をこのライブラリだけに限定（混在の確認）
#   OVERLAY=<dir> ...                       Rust版として使う .so の置き場所（既定 target/overlay-fi/lib）
set -euo pipefail
cd "$(dirname "$0")/.."
PKG=${1:?package name}
VARIANTS=${VARIANTS:-"c rust"}
SRC=$(cd target/upstream && find . -name package.xml -not -path '*/test/*' -exec grep -l "<name>$PKG</name>" {} + | head -1 | xargs dirname)
[ -n "$SRC" ] || { echo "no such package: $PKG" >&2; exit 2; }
OVERLAY=${OVERLAY:-target/overlay-fi/lib}
mkdir -p target/conformance
exec 9> "target/conformance/.$PKG.lock"  # 結果の置き場所を共有するので、同じパッケージは1つずつ走らせる
flock 9
tools/dev.sh exec env PKG="$PKG" SRC="/ws/target/upstream/$SRC" VARIANTS="$VARIANTS" ONLY="${ONLY:-}" OVERLAY="/ws/$OVERLAY" CTEST_ARGS="${CTEST_ARGS:-}" bash -euc '
  B=/ws/target/conformance/$PKG
  mkdir -p "$B"
  if [ ! -f "$B/build.ninja" ]; then
    cmake -S "$SRC" -B "$B" -GNinja -DCMAKE_BUILD_TYPE=RelWithDebInfo -DBUILD_TESTING=ON > "$B/configure.log" 2>&1 || { tail -30 "$B/configure.log"; exit 1; }
  fi
  ninja -C "$B" > "$B/build.log" 2>&1 || { grep -E "error|FAILED" "$B/build.log" | head -30; exit 1; }
  for v in $VARIANTS; do
    rm -rf "$B/test_results"
    # C版は、フォルトインジェクションを有効にしてその場でビルドした .so を使う（aptの .so は無効）。
    pre=$B
    if [ "$v" = rust ]; then
      pre=$OVERLAY
      if [ -n "$ONLY" ]; then
        pre=$B/only; rm -rf "$pre"; mkdir -p "$pre"
        for l in $ONLY; do cp "$OVERLAY/$l" "$pre/"; done
      fi
    fi
    (cd "$B" && LD_LIBRARY_PATH=${pre:+$pre:}$LD_LIBRARY_PATH ctest -j4 -LE "linter|performance" $CTEST_ARGS > "$B/ctest-$v.log" 2>&1) || true
    rm -rf "$B/results-$v"; cp -r "$B/test_results" "$B/results-$v" 2>/dev/null || mkdir -p "$B/results-$v"
    grep -E "tests passed|No tests" "$B/ctest-$v.log" | sed "s/^/[$v] /"
  done
'
python3 tools/diff_results.py "target/conformance/$PKG" "$PKG"
