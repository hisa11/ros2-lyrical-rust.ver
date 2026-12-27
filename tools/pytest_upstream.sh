#!/usr/bin/env bash
# 上流の rclpy / ros2cli のテストを、apt の rclpy / ros2cli のまま C版 → Rust版 で走らせて差分を出す。
#   tools/pytest_upstream.sh rclpy
#   tools/pytest_upstream.sh ros2topic
#   VARIANTS=rust FILES="test_node test_timer" tools/pytest_upstream.sh rclpy
#   DOMAIN_BASE=61 ...   別のパッケージと同時に走らせるとき、ドメインIDをずらす
#   LIMIT=600 ...        1ファイルの制限時間（秒、既定170）。ros2topic の test_cli と test_bw_delay_hz は170秒では終わらない
#   ONLY / OVERLAY は tools/conformance.sh と同じ。既定は配布用の target/overlay/lib
set -euo pipefail
cd "$(dirname "$0")/.."
PKG=${1:?package name}
SRC=$(ls -d target/upstream/{rclpy,ros2cli}/"$PKG"/test 2>/dev/null | head -1 || true)
[ -n "$SRC" ] || { echo "no such package: $PKG" >&2; exit 2; }
tools/dev.sh exec env PKG="$PKG" SRC="$SRC" VARIANTS="${VARIANTS:-c rust}" ONLY="${ONLY:-}" FILES="${FILES:-}" \
  OVERLAY="/ws/${OVERLAY:-target/overlay/lib}" JOBS="${JOBS:-4}" DOMAIN_BASE="${DOMAIN_BASE:-1}" LIMIT="${LIMIT:-170}" bash -euc '
  base=/ws/target/conformance/$PKG-py; mkdir -p "$base"
  # ros2cli のテストが使うノードとインターフェース
  fixtures=/ws/target/fixtures
  if [ "$PKG" != rclpy ]; then
    [ -d $fixtures/install ] || (mkdir -p $fixtures; cd $fixtures; colcon --log-base log build \
      --base-paths ../upstream/ros2cli --packages-select ros2cli_test_interfaces ros2lifecycle_test_fixtures)
    set +u; . $fixtures/install/local_setup.bash; set -u
  fi
  # 上流のツリーで走らせると、.so の無いソースの rclpy が先に import される。
  rm -rf "$base/test"; cp -r "$SRC" "$base/test"
  # rclpy の __init__.py はビルド木の拡張モジュールを読ませるためのもの。ここでは apt の実物を試す。
  rm -f "$base/test/__init__.py"
  one() {
    IFS=" " read -r id file <<< "$1"
    export ROS_DOMAIN_ID=$((DOMAIN_BASE + id % 60)) ROS_LOG_DIR=$base/ros-log
    timeout -k 5 "$LIMIT" python3 -m pytest -q -p no:cacheprovider --junitxml="$out/$file.xml" "test/$file.py" \
      > "$out/$file.log" 2>&1
    code=$?
    # 5 は対象のテストが0件
    if [ $code = 0 ] || [ $code = 5 ]; then result="   Passed"; else result="***Failed $code"; fi
    echo "Test #$id: $file ..... $result 0.00 sec" >> "$base/ctest-$v.log"
    ros2 daemon stop > /dev/null 2>&1 || true
  }
  export -f one; export base
  cd "$base"
  for v in $VARIANTS; do
    export v out=$base/results-$v; rm -rf "$out" "$base/ctest-$v.log"; mkdir -p "$out"
    pre=
    if [ $v = rust ]; then
      pre=$OVERLAY
      if [ -n "$ONLY" ]; then
        pre=$base/only; rm -rf "$pre"; mkdir -p "$pre"; for l in $ONLY; do cp "$OVERLAY/$l" "$pre/"; done
      fi
      # 意図した .so が読み込まれることを先に確かめる
      LD_LIBRARY_PATH=$pre:$LD_LIBRARY_PATH python3 -c "
import os, sys, rclpy
rclpy.init()
used = {l.split()[-1] for l in open(\"/proc/self/maps\")}
missing = [so for so in os.listdir(sys.argv[1]) if so.endswith(\".so\") and so not in sys.argv[2] and f\"{sys.argv[1]}/{so}\" not in used]
sys.exit(f\"not loaded: {missing}\" if missing else 0)" "$pre" "librcl_lifecycle.so librcl_action.so"
    fi
    names=${FILES:-$(cd test; ls test_*.py | sed "s/\.py$//" | grep -vE "^test_(copyright|flake8|pep257|xmllint|mypy)$")}
    LD_LIBRARY_PATH=${pre:+$pre:}$LD_LIBRARY_PATH
    printf "%s\n" $names | cat -n | tr -s "\t " " " | sed "s/^ //" | xargs -P "$JOBS" -d "\n" -n 1 bash -c "one \"\$1\"" _
    echo "[$v] $(grep -c "Passed" "$base/ctest-$v.log") files passed, $(grep -c "Failed" "$base/ctest-$v.log" || true) failed"
  done
'
python3 tools/diff_results.py "target/conformance/$PKG-py" "$PKG"
