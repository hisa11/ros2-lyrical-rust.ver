#!/usr/bin/env bash
# 遅延の内訳と、送り方による違いを測る（約1分）。 使い方: tools/dev.sh exec bench/transport/run.sh
#   tools/dev.sh exec env ONLY="layers same other" RMW=rmw_fastrtps_cpp WHICH=c bench/transport/run.sh で絞れる
#   WHICH は same と other で使う版（既定 rust）
set -eu
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../../stability/env.sh"
set +u
W=/ws/target/transport
mkdir -p "$W"
colcon --log-base "$W/log" build --paths "$here" --build-base "$W/build" --install-base "$W/install" \
  --cmake-args -DCMAKE_BUILD_TYPE=Release > "$W/build.txt" 2>&1 || { tail -n 30 "$W/build.txt"; exit 1; }
. "$W/install/setup.bash"
P=$W/install/transport_bench/lib/transport_bench
export RCUTILS_LOGGING_USE_STDOUT=0 ROS_LOG_DIR=/tmp/transport_log ROS_AUTOMATIC_DISCOVERY_RANGE=LOCALHOST
RMWS=${RMW:-"rmw_fastrtps_cpp rmw_cyclonedds_cpp"} WHICH=${WHICH:-rust}
number=171
for what in ${ONLY:-layers same other}; do
  for rmw in $RMWS; do
    export RMW_IMPLEMENTATION=$rmw
    case $what in
      layers)
        for which in c rust; do
          export ROS_DOMAIN_ID=$((number++))
          echo "== 内訳 $rmw $which"
          variant $which env LD_PRELOAD="$P/liblayers.so" "$P/transport" layers 2>/dev/null
        done ;;
      same)
        export ROS_DOMAIN_ID=$((number++))
        echo "== 同じプロセス $rmw（$WHICH）"
        for how in copy move; do variant $WHICH "$P/transport" same $how 2>/dev/null; done ;;
      other)
        echo "== 別プロセス $rmw（$WHICH）"
        for how in copy loan; do
          export ROS_DOMAIN_ID=$((number++)) ROS_DISABLE_LOANED_MESSAGES=$([ $how = copy ] && echo 1 || echo 0)
          echo " $how"
          (if [ $WHICH = rust ]; then export LD_BIND_NOW=1 LD_LIBRARY_PATH="$OVERLAY:$LD_LIBRARY_PATH"; fi
            exec timeout -s KILL 40 "$P/transport" receive 2>/dev/null) & receiver=$!
          variant $WHICH timeout -s KILL 30 "$P/transport" send $how 2>/dev/null || true
          pkill -TERM -P $receiver -x transport || true; wait $receiver || true
        done ;;
    esac
  done
done
