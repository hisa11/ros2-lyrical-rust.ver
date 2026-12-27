#!/bin/bash
# stability/clock.cpp を C版とRust版で動かす。 使い方: tools/dev.sh exec stability/clock.sh [jump sim]
# uptime は time namespace が要るので、ホストから tools/uptime.sh で動かす。
set -u
here=$(cd "$(dirname "$0")" && pwd)
. "$here/env.sh"
set +u
"$here/build.sh" clock clock_shim
export RCUTILS_LOGGING_USE_STDOUT=0 ROS_LOG_DIR=/tmp/clock_log RMW_IMPLEMENTATION=${RMW_IMPLEMENTATION:-rmw_cyclonedds_cpp}
number=201 pids=()
for mode in ${*:-jump sim}; do
  for which in c rust; do
    export ROS_DOMAIN_ID=$number CLOCK_FILE=/tmp/clock-$mode-$which
    number=$((number + 1))
    head -c 8 /dev/zero > "$CLOCK_FILE"
    (variant $which env LD_PRELOAD="$BIN/clock_shim.so" timeout -s KILL 60 "$BIN/clock" $mode > "$OUT/clock-$mode-$which.txt" 2> "$OUT/clock-$mode-$which.err"
      echo "  終了コード $?" >> "$OUT/clock-$mode-$which.txt") & pids+=($!)
  done
done
wait "${pids[@]}"
for mode in ${*:-jump sim}; do for which in c rust; do echo "== $mode $which"; cat "$OUT/clock-$mode-$which.txt"; done; done
