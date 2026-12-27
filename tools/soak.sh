#!/usr/bin/env bash
# 模擬ロボット（stability/soak.cpp）を C版とRust版で並べて動かし続け、増え続けるものが無いかを比べる。
#   MINUTES=120 tools/soak.sh             3 RMW × C/Rust を同時に
#   RMW=rmw_fastrtps_cpp RATE=1000 CHURN=50 MINUTES=10 tools/soak.sh
#   tools/soak.sh report [結果の場所]      途中経過、または終わった結果をまとめ直す
# 結果は target/stability/soak-<開始時刻>/。使う .so は開始時に写しを取るので、途中でビルドしてもよい。
set -euo pipefail
cd "$(dirname "$0")/.."
if [ "${1:-}" = report ]; then
  exec python3 stability/soak_report.py "${2:-$(ls -dt target/stability/soak-* | head -1)}"
fi
name=soak-$(date +%m%d-%H%M%S)
mkdir -p "target/stability/$name/overlay"
cp "${OVERLAY:-target/overlay/lib}"/*.so "target/stability/$name/overlay/"
git rev-parse --short HEAD > "target/stability/$name/commit"
tools/dev.sh exec stability/build.sh soak
docker exec -w /ws "${RLR_CONTAINER:-rlr}" env RMW="${RMW:-rmw_fastrtps_cpp rmw_cyclonedds_cpp rmw_zenoh_cpp}" \
  SECONDS_TOTAL=$((${MINUTES:-60} * 60)) RATE="${RATE:-300}" CHURN="${CHURN:-4}" REPORT="${REPORT:-20}" \
  OVERLAY="/ws/target/stability/$name/overlay" OUT="/ws/target/stability/$name" bash -euc '
  . stability/env.sh
  domain=101
  for rmw in $RMW; do for which in c rust; do
    export RMW_IMPLEMENTATION=$rmw ROS_LOG_DIR=$OUT/log-$which-$rmw ROS_DOMAIN_ID=$((domain++)) tag=$which-$rmw
    variant $which $ISOLATED bash -c "
      $BIN/soak peer $((SECONDS_TOTAL + 5)) > $OUT/$tag-peer.txt 2> $OUT/$tag-peer.err & peer=\$!
      $BIN/soak robot $SECONDS_TOTAL 2> >(tail -c 20000 > $OUT/$tag-robot.err) > >(grep --line-buffered -v INFO > $OUT/$tag-robot.txt)
      echo \"exit robot \$?\" >> $OUT/$tag-exit; wait \$peer; echo \"exit peer \$?\" >> $OUT/$tag-exit" &
  done; done
  wait
'
python3 stability/soak_report.py "target/stability/$name"
