#!/bin/bash
# stability/race.c を、ふつうの版・ThreadSanitizer・AddressSanitizer で動かす。 使い方: tools/dev.sh exec stability/race.sh
# 先に tools/checked_build.sh thread と address が要る。
set -eu
here=$(cd "$(dirname "$0")" && pwd)
. "$here/env.sh"
set +u
"$here/build.sh" race
status=0
check() {  # <名前> <overlay> <LD_PRELOAD>
  echo "== $1"
  LD_LIBRARY_PATH=/ws/target/$2/lib:$LD_LIBRARY_PATH LD_PRELOAD=$3 TSAN_OPTIONS="halt_on_error=0 exitcode=66" \
    ASAN_OPTIONS="detect_leaks=1" "$BIN/race" 5 2> >(grep -vE "message 1$" > "$OUT/race-$1.err") || { echo "終了コード $?"; status=1; }
  grep -hE "^(WARNING|ERROR|SUMMARY|==[0-9]+==ERROR)" "$OUT/race-$1.err" | sort | uniq -c | head -5
}
check release overlay ""
check thread overlay-thread libtsan.so.2
check address overlay-address libasan.so.8
exit $status
