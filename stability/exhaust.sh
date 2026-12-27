#!/bin/bash
# 模擬ロボットの仮想メモリに上限をかけ、6秒間新しいメモリを取れなくしてから外す。C版とRust版で <回数> ずつ。
#   tools/dev.sh exec stability/exhaust.sh [回数=8]    RMW_IMPLEMENTATION で RMW を選ぶ
# 異常終了したときは、止まった場所のライブラリを内側から順に出す。「失敗」は確保に失敗して例外になった回数。0 なら試験になっていない。
set -u
here=$(cd "$(dirname "$0")" && pwd)
. "$here/env.sh"
set +u
"$here/build.sh" soak abort_trace
export RCUTILS_LOGGING_USE_STDOUT=0 REPORT=1 RATE=100 CHURN=8 RMW_IMPLEMENTATION=${RMW_IMPLEMENTATION:-rmw_fastrtps_cpp}
logs=$(mktemp -d)
one() {
  local which=$1 number=$2 pid size code log=$logs/$1-$2
  export ROS_DOMAIN_ID=$number ROS_LOG_DIR=$log-ros
  if [ "$which" = rust ]; then export LD_BIND_NOW=1 LD_LIBRARY_PATH="$OVERLAY:$LD_LIBRARY_PATH"; fi
  LD_PRELOAD="$BIN/abort_trace.so" "$BIN/soak" robot 16 > "$log.txt" 2> "$log.err" & pid=$!
  sleep 4
  size=$(awk '/VmSize/ {print $2 * 1024}' "/proc/$pid/status")
  prlimit --pid=$pid --as="$size:unlimited" || echo "上限をかけられない"
  sleep 6
  prlimit --pid=$pid --as=unlimited:unlimited 2> /dev/null
  wait $pid; code=$?
  printf '%-5s 終了コード %-4s 失敗 %-6s 復帰後の送信 %s/s  %s\n' "$which" $code "$(grep -ac bad_alloc "$log.err")" \
    "$(grep -a 'robot t=' "$log.txt" | tail -n 4 | head -n 3 | grep -oE 'sent=[0-9]+' | cut -d= -f2 | awk 'NR==1 {a=$1} {b=$1} END {print (b - a) / (NR - 1)}')" \
    "$(sed -n '/^== trace/,$p' "$log.err" | grep -aoE 'lib[a-z_+]+\.so' | grep -vE '^lib(c|gcc_s)\.so' | uniq | head -n 4 | tr '\n' ' ')"
}
number=20
for ((i = 0; i < ${1:-8}; i += 4)); do
  for which in c rust c rust c rust c rust; do
    one $which $number &
    number=$((number + 1))
  done
  wait
done 2> /dev/null | sort
rm -rf "$logs"
