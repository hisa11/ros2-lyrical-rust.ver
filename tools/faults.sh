#!/usr/bin/env bash
# 一時停止・CPU不足・突然死・枯渇などの外乱を与え、元へ戻るかを C版とRust版で比べる（stability/faults.py）。
#   tools/faults.sh                       全部（約3分）
#   RMW=rmw_fastrtps_cpp tools/faults.sh pause_30s kill_peer
# 小さい tmpfs と広い権限が要るので、開発用とは別のコンテナ rlr-lab を使う。
set -euo pipefail
cd "$(dirname "$0")/.."
if ! docker inspect rlr-lab >/dev/null 2>&1; then
  docker run -d --name rlr-lab --network none --cap-add SYS_ADMIN --cap-add SYS_NICE \
    --security-opt seccomp=unconfined --shm-size 256m \
    --tmpfs /small:size=256k -v "$PWD:/ws" -w /ws "${RLR_IMAGE:-rlr-dev}" sleep infinity >/dev/null
fi
docker start rlr-lab >/dev/null
tools/dev.sh exec stability/build.sh soak
docker exec -w /ws -e RMW="${RMW:-rmw_fastrtps_cpp rmw_cyclonedds_cpp rmw_zenoh_cpp}" -e JOBS="${JOBS:-8}" \
  -e RCUTILS_COLORIZED_OUTPUT=0 rlr-lab bash -c '. /opt/ros/lyrical/setup.bash; rm -rf /small/*; python3 stability/faults.py "$@"' _ "$@"
