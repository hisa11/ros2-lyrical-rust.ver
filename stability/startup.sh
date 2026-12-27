#!/usr/bin/env bash
# 組み合わせてはいけない物を組み合わせたとき、使用中ではなく起動時に、理由の分かる文で止まるかを確かめる。
#   tools/dev.sh exec stability/startup.sh
cd "$(dirname "$0")/.."; . stability/env.sh; set +u
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
export ROS_DOMAIN_ID=93 ROS_LOG_DIR=$work/log
talker=/opt/ros/lyrical/lib/demo_nodes_cpp/talker
failed=0
expect() {  # <題名> <期待する終わり方 ok|refuse> <出力に含まれるべき文> <command...>
  local title=$1 want=$2 text=$3; shift 3
  "$@" > "$work/out" 2>&1; local code=$?
  local got=refuse; { [ $code = 124 ] || [ $code = 0 ]; } && got=ok
  if [ $got = "$want" ] && grep -q -- "$text" "$work/out"; then echo "ok    $title"
  else echo "FAIL  $title: exit $code"; head -5 "$work/out"; failed=1; fi
}
with_version() {  # <package> <version>: その版が入っているように見せる prefix を作る
  mkdir -p "$work/$1/share/$1"
  sed "s|<version>[^<]*</version>|<version>$2</version>|" "/opt/ros/lyrical/share/$1/package.xml" > "$work/$1/share/$1/package.xml"
  echo "$work/$1"
}

expect "正しい組み合わせ" ok "Publishing: 'Hello World: 2'" variant rust timeout 3 $talker
for package in rcl:10.4.7 rcutils:7.1.6 rmw:7.11.0 rosidl_runtime_c:5.2.4; do
  prefix=$(with_version "${package%:*}" "${package#*:}")
  expect "${package%:*} だけ ${package#*:} に更新" refuse "was built for ${package%:*} .*, but ${package#*:} is installed" \
    variant rust timeout 3 env AMENT_PREFIX_PATH="$prefix:$AMENT_PREFIX_PATH" $talker
  expect "  承知の上で動かす" ok "Publishing: 'Hello World: 2'" \
    variant rust timeout 3 env ROS2_CORE_RUST_SKIP_VERSION_CHECK=1 AMENT_PREFIX_PATH="$prefix:$AMENT_PREFIX_PATH" $talker
done
expect "rclpy でも起動時に分かる" refuse "was built for rcl " \
  variant rust timeout 3 env AMENT_PREFIX_PATH="$work/rcl:$AMENT_PREFIX_PATH" python3 -c 'import rclpy; rclpy.init()'
expect "置き換えていないパッケージの更新では止めない" ok "Publishing: 'Hello World: 2'" \
  variant rust timeout 3 env AMENT_PREFIX_PATH="$(with_version rclcpp 32.0.8):$AMENT_PREFIX_PATH" $talker

# 関数が1つ足りない librcl.so（新しい rclcpp が、古い librcl に無い関数を呼ぶ状況）
mkdir "$work/lib"; cp "$OVERLAY"/*.so "$work/lib/"
python3 -I - "$work/lib/librcl.so" <<'P'
import sys
data = open(sys.argv[1], "rb").read()
name = b"\0rcl_publisher_get_subscription_count\0"
assert name in data
open(sys.argv[1], "wb").write(data.replace(name, name.replace(b"count", b"cOunt")))
P
OVERLAY=$work/lib expect "関数が足りない（環境フックの LD_BIND_NOW=1 あり）" refuse \
  "symbol lookup error.*rcl_publisher_get_subscription_count" variant rust timeout 3 $talker
LD_LIBRARY_PATH=$work/lib:$LD_LIBRARY_PATH timeout 3 $talker > "$work/out" 2>&1
echo "参考  LD_BIND_NOW なしだと、足りないまま動き続ける: $(grep -c Publishing "$work/out") 回 publish（その関数を呼んだときに落ちる）"

RMW_IMPLEMENTATION=rmw_not_installed expect "RMW が無い" refuse "rmw_not_installed" variant rust timeout 3 $talker
expect "パラメータファイルが無い" refuse "Error opening YAML file\|failed to parse\|Couldn't parse" \
  variant rust timeout 3 $talker --ros-args --params-file "$work/none.yaml"
printf 'talker:\n  ros__parameters:\n    a: [1, "x"]\n' > "$work/bad.yaml"
expect "パラメータファイルの型が混ざっている" refuse "Sequence should be of same type" \
  variant rust timeout 3 $talker --ros-args --params-file "$work/bad.yaml"
exit $failed
