#!/usr/bin/env bash
# 公式の rclcpp / rclpy / ros2cli / rosbag2 / RMW と組み合わせて動かす（integration/scenarios.py）。
#   tools/integration.sh                                     全RMW × 全シナリオ
#   RMW="rmw_zenoh_cpp" SCENARIOS="bag action" tools/integration.sh
#   PAIRS="c/c" ...    サーバ側/クライアント側の版。既定は rust/rust, c/rust, rust/c
#   ONLY="librcl.so"   挙げた .so だけRust版にする
set -euo pipefail
cd "$(dirname "$0")/.."
tools/dev.sh exec env RMW="${RMW:-rmw_fastrtps_cpp rmw_cyclonedds_cpp rmw_zenoh_cpp}" \
  SCENARIOS="${SCENARIOS:-}" PAIRS="${PAIRS:-rust/rust c/rust rust/c}" ONLY="${ONLY:-}" \
  JOBS="${JOBS:-4}" SOURCE="/ws/${OVERLAY:-target/overlay}/lib" bash -euc '
  out=/ws/target/integration; rm -rf "$out"; mkdir -p "$out/overlay"
  cp $(cd "$SOURCE"; for so in ${ONLY:-*.so}; do echo "$SOURCE/$so"; done) "$out/overlay/"
  export OVERLAY=$out/overlay out
  isolated=/opt/ros/lyrical/lib/rmw_test_fixture_implementation/run_rmw_isolated
  : "${SCENARIOS:=$(python3 integration/scenarios.py)}"
  one() {
    IFS=" " read -r id rmw scenario pair <<< "$1"
    # DDS では run_rmw_isolated がドメインIDを割り当てるが、zenoh ではルータしか分けない。
    # ros2 daemon のポートはドメインIDで決まるので、ここで分けておく。
    export ROS_DOMAIN_ID=$((1 + id % 100))
    log=$out/$rmw-$scenario-${pair/\//-}.log
    export ROS_LOG_DIR=$out/ros-log RMW_IMPLEMENTATION=$rmw
    if timeout -k 5 150 "$isolated" python3 integration/scenarios.py "$scenario" "${pair%/*}" "${pair#*/}" > "$log" 2>&1
    then echo "ok    $rmw $scenario $pair"; else echo "FAIL  $rmw $scenario $pair   $log"; fi
  }
  export -f one; export isolated
  id=0
  for scenario in $SCENARIOS; do for rmw in $RMW; do for pair in $PAIRS; do
    echo "$((id++)) $rmw $scenario $pair"
  done; done; done | xargs -P "$JOBS" -d "\n" -n 1 bash -c "one \"\$1\"" _ | tee "$out/summary"
  echo "== ok $(grep -c "^ok" "$out/summary") / FAIL $(grep -c "^FAIL" "$out/summary" || true)"
  ! grep -q "^FAIL" "$out/summary"
'
