#!/usr/bin/env bash
# colcon から呼ばれる。いま入っている ROS 2 に合わせてビルドし、食い違いがあればここで止める。
#   tools/build_checked.sh <cargo> <ビルド先> <ライブラリ...>
# 使う前に /opt/ros/lyrical/setup.bash を読み込んでおく。
set -euo pipefail
CARGO=$1 OUT=$2; shift 2
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR=$OUT

ROS2_CORE_RUST_BUILT_FOR=$(python3 -I tools/installed_versions.py)
export ROS2_CORE_RUST_BUILT_FOR
echo "building for: $ROS2_CORE_RUST_BUILT_FOR"

select=() names=()
for library in "$@"; do select+=(-p "$library"); names+=("lib$library.so"); done
"$CARGO" build --release --locked "${select[@]}"

mismatch() {
  echo "ros2_core_rust does not match the installed ROS 2 ($1)." >&2
  echo "The interface changed after the versions in tools/upstream.lock. Do not use this overlay until it is ported." >&2
  exit 1
}
prefix=
IFS=: read -ra prefixes <<< "${AMENT_PREFIX_PATH:-}"
for candidate in "${prefixes[@]}"; do
  if [ -f "$candidate/share/rcl/package.xml" ]; then prefix=$candidate; break; fi
done
[ -n "$prefix" ] || { echo "rcl not found in AMENT_PREFIX_PATH" >&2; exit 1; }

python3 -I tools/abi_check.py --official "$prefix/lib" --ours "$OUT/release" "${names[@]}" || mismatch "exported symbols"

layout=$OUT/layout
python3 -I tools/layout_check.py --installed "$layout"
cp Cargo.lock "$layout/Cargo.lock"
(cd "$layout" && CARGO_TARGET_DIR=$layout/build "$CARGO" run -q --offline > check.c)
mapfile -t includes < <(find "$prefix/include" -mindepth 1 -maxdepth 1 -type d -printf '-I%p\n')
"${CC:-cc}" -std=c11 -D_GNU_SOURCE -fsyntax-only "${includes[@]}" "$layout/check.c" || mismatch "structure layout"
echo "layout: $(grep -c '"sizeof' "$layout/check.c") structures ok"
