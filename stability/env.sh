# 試験のスクリプトが読み込む。コンテナの中で使う。
#   variant c|rust <command...>   C版（公式の .so）かRust版の上で動かす
set +u; . /opt/ros/lyrical/setup.bash; set -u
OVERLAY=${OVERLAY:-/ws/target/overlay/lib}
BIN=/ws/target/stability
OUT=${OUT:-/ws/target/stability/out}
ISOLATED=/opt/ros/lyrical/lib/rmw_test_fixture_implementation/run_rmw_isolated
mkdir -p "$OUT"
export RCUTILS_COLORIZED_OUTPUT=0
variant() {
  local which=$1; shift
  if [ "$which" = rust ]; then
    env LD_BIND_NOW=1 LD_LIBRARY_PATH="$OVERLAY:$LD_LIBRARY_PATH" "$@"
  else
    env "$@"
  fi
}
