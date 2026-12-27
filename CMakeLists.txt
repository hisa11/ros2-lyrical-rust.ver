cmake_minimum_required(VERSION 3.22)
project(ros2_core_rust NONE)

find_package(ament_cmake REQUIRED)
find_program(CARGO cargo HINTS "$ENV{HOME}/.cargo/bin" REQUIRED)

# 個別に外して公式版へ戻せる。例: --cmake-args "-DLIBRARIES=rcutils;rcl_yaml_param_parser"
file(GLOB crates RELATIVE "${CMAKE_CURRENT_SOURCE_DIR}/crates" "${CMAKE_CURRENT_SOURCE_DIR}/crates/*")
list(REMOVE_ITEM crates ros2-abi)
set(LIBRARIES "${crates}" CACHE STRING "Rust版に置き換えるライブラリ")

set(target_dir "${CMAKE_CURRENT_BINARY_DIR}/cargo")
foreach(library IN LISTS LIBRARIES)
  install(FILES "${target_dir}/release/lib${library}.so" DESTINATION lib)
endforeach()
# 毎回走らせる。apt で ROS 2 が更新されたあとのビルドで、新しい版に合わせ直して食い違いを調べるため。
add_custom_target(libraries ALL
  COMMAND "${CMAKE_CURRENT_SOURCE_DIR}/tools/build_checked.sh" "${CARGO}" "${target_dir}" ${LIBRARIES}
  USES_TERMINAL VERBATIM)

# colcon を使わずに install した場合も、setup.bash が lib を LD_LIBRARY_PATH に加えるようにする。
ament_environment_hooks("${ament_cmake_package_templates_ENVIRONMENT_HOOK_LIBRARY_PATH}")
ament_environment_hooks("${CMAKE_CURRENT_SOURCE_DIR}/env-hooks/bind_now.sh.in")
ament_environment_hooks("${CMAKE_CURRENT_SOURCE_DIR}/env-hooks/bind_now.dsv.in")
ament_package()
