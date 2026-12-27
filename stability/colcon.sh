#!/usr/bin/env bash
# README の手順どおり colcon でビルドし、環境フックと、食い違いがあるときにビルドで止まることを確かめる。
#   tools/dev.sh exec stability/colcon.sh
cd "$(dirname "$0")/.."; . stability/env.sh; set +u
workspace=/ws/target/colcon; mkdir -p $workspace/src; ln -sfn /ws $workspace/src/ros2_core_rust; cd $workspace
failed=0
build() { colcon --log-base "$workspace/log" build --packages-select ros2_core_rust --event-handlers console_direct+ "$@" > build.out 2>&1; }
check() { if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "FAIL  $1: '$2' != '$3'"; failed=1; fi; }

build; check "ビルド" $? 0
grep -E "building for|layout:|warning: .* is installed" build.out
check "置いた .so の数" "$(ls install/ros2_core_rust/lib | wc -l)" 9
check "環境フック LD_BIND_NOW" "$(env -u LD_BIND_NOW bash -c '. install/setup.bash; echo $LD_BIND_NOW')" 1
check "公式の環境には残らない" "$(env -u LD_BIND_NOW bash -c '. /opt/ros/lyrical/setup.bash; echo $LD_BIND_NOW')" ""
used=$(bash -c '. install/setup.bash; export ROS_DOMAIN_ID=94; /opt/ros/lyrical/lib/demo_nodes_cpp/talker > /dev/null 2>&1 & sleep 2
  grep -oE "/[^ ]*/lib(rcutils|rcl|rmw|rcl_action|rosidl_runtime_c|rmw_implementation|rcl_yaml_param_parser|rcl_logging_interface).so" /proc/$!/maps | sort -u | grep -c "^/opt"; kill $!')
check "talker が使う公式版のコア層の数" "$used" 0

# apt の更新で、公開している構造体にメンバーが増えた場合
fake=$workspace/fake; rm -rf "$fake"; mkdir -p "$fake/share" "$fake/lib"
cp -r /opt/ros/lyrical/include "$fake/include"
for package in rcl; do cp -r /opt/ros/lyrical/share/$package "$fake/share/"; done
for so in /ws/target/overlay/lib/*.so; do ln -s "/opt/ros/lyrical/lib/$(basename "$so")" "$fake/lib/"; done
sed -i '0,/^typedef struct rcl_node_options_s$/! {0,/^{$/ s/^{$/{\n  int new_member;/}' "$fake/include/rcl/rcl/node_options.h"
grep -q "new_member" "$fake/include/rcl/rcl/node_options.h"; check "（模擬の準備）" $? 0
AMENT_PREFIX_PATH=$fake:$AMENT_PREFIX_PATH bash "$workspace/src/ros2_core_rust/tools/build_checked.sh" cargo \
  "$workspace/build/ros2_core_rust/cargo" rcl > fake.out 2>&1
check "構造体が変わっていたらビルドで止まる" "$? $(grep -c 'does not match the installed ROS 2 (structure layout)' fake.out)" "1 1"
exit $failed
