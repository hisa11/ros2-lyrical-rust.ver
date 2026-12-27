#!/bin/bash
# 起動直後・動作中のでたらめな時点で止めることを繰り返し、異常終了・固まり・後始末の残りが無いかを C版とRust版で比べる。
#   tools/dev.sh exec stability/restart.sh [回数=60]
# 最後に、標準出力と標準エラーを閉じた状態でも動くかを見る（systemd や nohup の設定しだいで起きる）。
set -u
here=$(cd "$(dirname "$0")" && pwd)
. "$here/env.sh"
set +u
"$here/build.sh" soak
export RCUTILS_LOGGING_USE_STDOUT=0 REPORT=1 RATE=100 CHURN=5
logs=$(mktemp -d)
one() {  # <c|rust> <rmw> <番号>
  local which=$1 rmw=$2 number=$3 signal=INT code pid
  [ $((number % 3)) = 0 ] && signal=TERM
  export RMW_IMPLEMENTATION=$rmw ROS_DOMAIN_ID=$((1 + number % 100)) ROS_LOG_DIR=$logs/ros
  if [ "$which" = rust ]; then export LD_BIND_NOW=1 LD_LIBRARY_PATH="$OVERLAY:$LD_LIBRARY_PATH"; fi
  # bash は背景のプロセスの SIGINT を無視にするので、Python で元に戻してから起動する。
  python3 -c '
import random, signal, subprocess, sys, time
name, number = sys.argv[1], int(sys.argv[2])
random.seed(number)
process = subprocess.Popen(sys.argv[3:], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
                           preexec_fn=lambda: signal.signal(signal.SIGINT, signal.SIG_DFL))
time.sleep(random.choice([random.uniform(0, 0.08), random.uniform(0.08, 0.4), random.uniform(0.4, 1.5)]))
process.send_signal(getattr(signal, name))
try:
    errors = process.communicate(timeout=8)[1]
    print(process.returncode)
    if process.returncode not in (0, -2, -15):
        print(errors.decode(errors="replace")[-400:], file=sys.stderr)
except subprocess.TimeoutExpired:
    process.kill()
    print("固まった")
' SIG$signal "$number" "$BIN/soak" robot 30 >> "$logs/$which-$rmw" 2>> "$logs/$which-$rmw.err"
}
export -f one; export BIN OVERLAY LD_LIBRARY_PATH logs
count=${1:-60}
for rmw in ${RMW:-rmw_fastrtps_cpp rmw_cyclonedds_cpp}; do
  for which in c rust; do for i in $(seq "$count"); do echo $which $rmw $i; done; done
done | xargs -P 4 -L 1 bash -c 'one $0 $1 $2'
echo "終了コードごとの回数（0: 後始末をして終了、-2/-15: rclcpp が受け取る前のシグナルで終了）"
for file in "$logs"/*rmw_*_cpp; do printf '  %-26s %s\n' "$(basename "$file")" "$(sort "$file" | uniq -c | awk '{printf "%s: %s回  ", $2, $1}')"; done
cat "$logs"/*.err | grep -v "^$" | sort | uniq -c | sort -rn | head -n 5
echo "標準出力と標準エラーを閉じて5秒"
number=151
for rmw in ${RMW:-rmw_fastrtps_cpp rmw_cyclonedds_cpp}; do for which in c rust; do
  (export RMW_IMPLEMENTATION=$rmw ROS_DOMAIN_ID=$number ROS_LOG_DIR=$logs/ros-$number
    variant $which timeout -s KILL 20 "$BIN/soak" robot 5 >&- 2>&-; echo $? > "$logs/closed-$which-$rmw") &
  number=$((number + 1))
done; done; wait
for file in "$logs"/closed-*; do printf '  %-26s 終了コード %s\n' "$(basename "$file" | cut -c8-)" "$(cat "$file")"; done
rm -rf "$logs"
