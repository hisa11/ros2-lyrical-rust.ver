#!/usr/bin/env bash
# 起動から長くたったPCの単調時刻で、タイマーと送受信が普通に動くかを C版とRust版で見る（stability/clock.cpp の uptime）。
#   tools/uptime.sh        （root で。unshare と nsenter を使う）
# time namespace で単調時刻だけを進める。ミリ秒を32bitで数えていると壊れる境目（24.9日、49.7日）は、動いている最中にまたぐ。
set -euo pipefail
cd "$(dirname "$0")/.."
tools/dev.sh exec stability/build.sh clock
pid=$(docker inspect -f '{{.State.Pid}}' "${RLR_CONTAINER:-rlr}")
up=$(cut -d. -f1 /proc/uptime)
number=211 pids=()
logs=$(mktemp -d)
run() {  # <説明> <起動からの秒数>
  local which
  echo "$1" > "$logs/$number-0"
  for which in c rust; do
    number=$((number + 1))  # C版とRust版が互いの分を受け取らないように、ドメインを分ける
    (unshare --fork --time --monotonic $(($2 - up)) --boottime $(($2 - up)) nsenter -t "$pid" -m -n bash -c '
      . /ws/stability/env.sh; set +u
      export ROS_DOMAIN_ID='$number' RCUTILS_LOGGING_USE_STDOUT=0 ROS_LOG_DIR=/tmp/uptime_log RMW_IMPLEMENTATION=rmw_cyclonedds_cpp
      variant '$which' timeout -s KILL 30 $BIN/clock uptime 2>&1 | grep -v INFO' > "$logs/$number-$which" || echo "  失敗" >> "$logs/$number-$which") & pids+=($!)
  done
  number=$((number + 1))
}
run "1年" $((365 * 86400))
run "24.9日（2^31 ms）をまたぐ" $((2147483 - 2))
run "49.7日（2^32 ms）をまたぐ" $((4294967 - 2))
run "20年" $((20 * 365 * 86400))
wait "${pids[@]}"
for file in "$logs"/*; do
  case $file in *-0) printf '%s\n' "$(cat "$file")" ;; *) printf '  %-5s' "${file##*-}"; cat "$file" ;; esac
done
rm -rf "$logs"
