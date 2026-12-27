#!/usr/bin/env bash
# 上流のテストを、検査を埋め込んだ版（tools/checked_build.sh address|thread）で走らせて、報告を集める。
#   tools/sanitized_tests.sh address rcl rcl_action ...    範囲外・解放後の使用・解放し忘れ。解放し忘れはC版と比べる
#   tools/sanitized_tests.sh thread rcutils ...            データ競合
# 先に tools/conformance.sh <pkg> でテストをビルドしておく。同じ置き場所を使うので、同じパッケージは1つずつ走る。
set -euo pipefail
cd "$(dirname "$0")/.."
KIND=${1:?address か thread}; shift
for PKG in "$@"; do
  exec 9> "target/conformance/.$PKG.lock"
  flock 9
  tools/dev.sh exec env PKG="$PKG" KIND="$KIND" JOBS="${JOBS:-2}" bash -euc '
    B=/ws/target/conformance/$PKG
    [ -f "$B/build.ninja" ] || { echo "先に tools/conformance.sh $PKG"; exit 2; }
    variants="c rust" library=libasan.so.8
    own=$(grep -h "LD_PRELOAD=" "$B"/CTestTestfile.cmake "$B"/test/CTestTestfile.cmake 2>/dev/null \
      | sed -n "s/^add_test(\[=*\[\([^]]*\)\]=*\].*/\1/p" | sort -u | paste -sd "|" || true)
    if [ "$KIND" = thread ]; then variants=rust library=libtsan.so.2; fi
    for v in $variants; do
      out=/ws/target/sanitized/$KIND/$PKG-$v
      rm -rf "$out" "$B/test_results"; mkdir -p "$out"
      # C版は、上流のテスト用の機能を有効にしてビルドしたもの（tools/conformance.sh が作る）。
      # Rust版と条件を揃えるため、調べるパッケージ以外の8つもその版を使う。
      path=$B:$(printf "/ws/target/conformance/%s:" rcutils rmw rosidl_runtime_c rcl_yaml_param_parser rmw_implementation rcl rcl_action rcl_lifecycle rcl_logging_interface)
      [ "$v" = rust ] && path=/ws/target/overlay-$KIND/lib
      common="log_path=$out/report:log_exe_name=1"
      (cd "$B" && env LD_LIBRARY_PATH="$path:$LD_LIBRARY_PATH" LD_PRELOAD=$library LSAN_OPTIONS=exitcode=0 \
        ASAN_OPTIONS="$common:detect_leaks=1:allocator_may_return_null=1:new_delete_type_mismatch=0:halt_on_error=1" \
        TSAN_OPTIONS="$common:exitcode=0:halt_on_error=0" \
        ctest -j"$JOBS" --timeout 200 -LE "linter|performance" ${own:+-E "^($own)\$"} > "$out/ctest.log" 2>&1) || true
      # 自前の LD_PRELOAD を使うテストは、検査用のライブラリが外れてしまうので、実行ファイルを直接起動する。
      for name in ${own//|/ }; do
        binary=$(find "$B" -maxdepth 2 -name "${name%%__rmw_*}" -type f -perm -u+x | head -n 1)
        case $name in *__rmw_*) export RMW_IMPLEMENTATION=${name##*__} ;; *) unset RMW_IMPLEMENTATION ;; esac
        [ -n "$binary" ] || { echo "  9999 - $name (直接起動できない)" >> "$out/ctest.log"; continue; }
        (cd "$(dirname "$binary")" && env LD_LIBRARY_PATH="$path:$LD_LIBRARY_PATH" LD_PRELOAD=$library LSAN_OPTIONS=exitcode=0 \
          ASAN_OPTIONS="$common:detect_leaks=1:allocator_may_return_null=1:new_delete_type_mismatch=0" \
          TSAN_OPTIONS="$common:exitcode=0" timeout -s KILL 60 "$binary" > "$out/$name.log" 2>&1) \
          || echo "  9999 - $name (直接起動して失敗)" >> "$out/ctest.log"
      done
      unset RMW_IMPLEMENTATION
    done
  '
  python3 tools/sanitizer_report.py "$KIND" "$PKG"
done
