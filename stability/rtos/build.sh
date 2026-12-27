#!/usr/bin/env bash
# マイコン側（FreeRTOS + micro-ROS）と micro-ROS Agent を、この PC で動く形に作る。
#   stability/rtos/build.sh fetch    ソースを取得する（ホストで）
#   stability/rtos/build.sh          全部を作る（コンテナで: tools/dev.sh exec stability/rtos/build.sh）
# FreeRTOS は本物のカーネルの POSIX ポート。micro-ROS のライブラリは micro_ros_setup の generate_lib と同じ手順。
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT=$PWD W=$PWD/target/rtos
GITHUB=https://github.com

if [ "${1:-}" = fetch ]; then
  mkdir -p "$W"/{dev/src,mcu/src,agent/src}
  get() { [ -d "$3" ] || git clone -q --depth 1 -b "$2" "$GITHUB/$1.git" "$3"; }
  get micro-ROS/micro_ros_setup lyrical "$W/micro_ros_setup"
  get FreeRTOS/FreeRTOS-Kernel V11.2.0 "$W/FreeRTOS-Kernel"
  get micro-ROS/micro-ROS-Agent lyrical "$W/agent/src/micro-ROS-Agent"
  get micro-ROS/micro_ros_msgs lyrical "$W/agent/src/micro_ros_msgs"
  get eProsima/Micro-XRCE-DDS-Agent v3.0.2 "$W/agent/Micro-XRCE-DDS-Agent"
  curl -sfL https://raw.githubusercontent.com/ros2/ros2/lyrical/ros2.repos > "$W/ros2.repos"
  setup=$W/micro_ros_setup
  python3 -I - "$W" <<'P' > "$W/list"
import pathlib, re, sys
root = pathlib.Path(sys.argv[1]); config = root / "micro_ros_setup/config"

def repos(path):
    """vcs の .repos。キーと url と version だけの単純な形"""
    return {m[0]: (m[1], m[2]) for m in re.findall(
        r"^  (\S+):\n(?:\s+#.*\n)*    type: git\n    url: https://github.com/(\S+?)(?:\.git)?\n    version: (\S+)", path.read_text(), re.M)}

ros2 = repos(root / "ros2.repos")
for name, keep, extra in (("dev", "generate_lib/dev_ros2_packages.txt", "generate_lib/dev_uros_packages.repos"),
                          ("mcu", "client_ros2_packages.txt", "generate_lib/generic/client_uros_packages.repos")):
    wanted = (config / keep).read_text().split("keep:")[1].split()
    chosen = {key: ros2[key] for key in wanted if key in ros2} | repos(config / extra)
    for key, (url, version) in chosen.items():
        print(name, key.replace("/", "_"), url, version)
P
  while read -r where key url version; do get "$url" "$version" "$W/$where/src/$key" & done < "$W/list"; wait
  # micro_ros_setup と同じ版に固定する（以後の rosidl_runtime_c は C++ に依存する）
  if [ ! -f "$W/mcu/.pinned" ]; then
    rosidl=$W/mcu/src/ros2_rosidl
    git -C "$rosidl" fetch -q --depth 1 origin 5f4ace0288ecf942307ed62b9239ab5986884676
    git -C "$rosidl" checkout -q FETCH_HEAD
    touch "$W/mcu/.pinned"
  fi
  exit
fi

ignore() { for path in "$@"; do [ ! -d "$path" ] || touch "$path/COLCON_IGNORE"; done; }
clean() { env -i HOME="$HOME" PATH=/usr/bin:/bin LANG=C.UTF-8 bash -ec "$1"; }
if [ ! -f "$W/dev/.built" ]; then
  ignore "$W"/dev/src/ros2_ament_cmake_ros/{rmw_test_fixture,rmw_test_fixture_implementation}
  clean "cd $W/dev; colcon build --cmake-args -DBUILD_TESTING=OFF" > "$W/dev.log" 2>&1 \
    || { tail -30 "$W/dev.log"; exit 1; }
  touch "$W/dev/.built"; echo "dev ok"
fi
if [ ! -f "$W/lib/libmicroros.a" ]; then
  cd "$W/mcu/src"
  ignore ros2_rcl_logging/rcl_logging_{spdlog,implementation} ros2_rcl ros2_rosidl/rosidl_typesupport_introspection_cpp \
    ros2_rcpputils ros2_ros2_tracing/{test_tracetools,lttngpy} uros_rcl/rcl_yaml_param_parser uros_rclc/rclc_examples \
    ros2_rosidl/rosidl_buffer{,_backend,_backend_registry} ros2_rmw/rmw_security_common
  cp "$ROOT/stability/rtos/colcon.meta" "$W/mcu/colcon.meta"
  clean "cd $W/mcu; . $W/dev/install/setup.bash; colcon build --merge-install --packages-ignore-regex='.*_cpp' --metas colcon.meta \
    --cmake-args --no-warn-unused-cli -DTHIRDPARTY=ON -DBUILD_SHARED_LIBS=OFF -DBUILD_TESTING=OFF -DCMAKE_BUILD_TYPE=Release" \
    > "$W/mcu.log" 2>&1 || { grep -E "error|Error|Failed" "$W/mcu.log" | head -30; exit 1; }
  rm -rf "$W/lib"; mkdir -p "$W/lib/objects"; cd "$W/lib/objects"
  for archive in "$W"/mcu/install/lib/*.a; do
    name=$(basename "$archive" .a); mkdir "$name"; (cd "$name"; ar x "$archive")
    for object in "$name"/*; do mv "$object" "$name-$(basename "$object")"; done; rmdir "$name"
  done
  ar rcs ../libmicroros.a -- *.o*; cd "$W"; rm -r "$W/lib/objects"
  echo "libmicroros ok: $(stat -c %s "$W/lib/libmicroros.a") bytes"
fi
if [ ! -x "$W/agent/install/lib/micro_ros_agent/micro_ros_agent" ]; then
  cd "$W/agent"; ignore Micro-XRCE-DDS-Agent  # ここで作って入れるので、colcon には見せない
  cmake -S Micro-XRCE-DDS-Agent -B build-xrce -DCMAKE_INSTALL_PREFIX="$W/agent/install" -DCMAKE_BUILD_TYPE=Release \
    -DUAGENT_SUPERBUILD=OFF -DUAGENT_USE_SYSTEM_FASTDDS=ON -DUAGENT_USE_SYSTEM_FASTCDR=ON -DUAGENT_LOGGER_PROFILE=OFF -DUAGENT_CED_PROFILE=OFF \
    -DUAGENT_P2P_PROFILE=OFF -DUAGENT_BUILD_EXECUTABLE=OFF -DUAGENT_ISOLATED_INSTALL=OFF > "$W/xrce.log" 2>&1 \
    && cmake --build build-xrce -j3 --target install >> "$W/xrce.log" 2>&1 || { grep -iE "error" "$W/xrce.log" | head -20; exit 1; }
  CMAKE_PREFIX_PATH=$W/agent/install:${CMAKE_PREFIX_PATH:-} colcon build --merge-install \
    --cmake-args -DCMAKE_BUILD_TYPE=Release -DBUILD_TESTING=OFF -DMICROROSAGENT_SUPERBUILD=OFF > "$W/agent.log" 2>&1 \
    || { grep -E "error|Error" "$W/agent.log" | head -20; exit 1; }
  echo "agent ok"
fi
kernel=$W/FreeRTOS-Kernel port=$W/FreeRTOS-Kernel/portable/ThirdParty/GCC/Posix here=$ROOT/stability/rtos
if [ ! -x "$W/mcu.elf" ] || [ "$here/mcu.c" -nt "$W/mcu.elf" ] || [ "$here/FreeRTOSConfig.h" -nt "$W/mcu.elf" ]; then
  gcc -std=gnu11 -O2 -Wall -o "$W/mcu.elf" "$here/mcu.c" "$kernel"/{tasks,queue,list}.c "$kernel/portable/MemMang/heap_4.c" \
    "$port/port.c" "$port/utils/wait_for_event.c" -I"$here" -I"$kernel/include" -I"$port" -I"$port/utils" \
    -I"$W/mcu/install/include" $(for d in "$W"/mcu/install/include/*/; do printf -- '-I%s ' "$d"; done) "$W/lib/libmicroros.a" -lpthread -lm
  echo "mcu ok"
fi
