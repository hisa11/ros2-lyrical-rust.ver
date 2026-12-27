#!/bin/bash
# stability/rtos/run.py を C版とRust版で同時に動かす（約40秒）。 使い方: tools/dev.sh exec stability/rtos/run.sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../env.sh"
set +u
export RMW_IMPLEMENTATION=${RMW_IMPLEMENTATION:-rmw_fastrtps_cpp} ROS_LOG_DIR=/tmp/rtos_log
domain=41 pids=()
for version in c rust; do
  export ROS_DOMAIN_ID=$domain; domain=$((domain + 1))
  variant $version python3 "$here/run.py" $version > "$OUT/rtos-$version.txt" 2>&1 & pids+=($!)
done
status=0
for pid in "${pids[@]}"; do wait "$pid" || status=1; done
for version in c rust; do echo "== $version"; cat "$OUT/rtos-$version.txt"; done
exit $status
