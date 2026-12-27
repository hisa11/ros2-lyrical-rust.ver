#!/usr/bin/env bash
# bench/<名前>.c（または .cpp）を C版とRust版で交互に走らせ、項目ごとの中央値と最小値を比べる。
#   tools/bench.sh rcl                                  全項目
#   RUNS=9 OVERLAY=target/overlay/lib BENCH_ONLY=wait tools/bench.sh rcl
set -euo pipefail
cd "$(dirname "$0")/.."
NAME=${1:?bench name}
tools/dev.sh exec env NAME="$NAME" RUNS="${RUNS:-5}" OVERLAY="/ws/${OVERLAY:-target/overlay/lib}" \
  ONLY="${ONLY:-}" BENCH_ONLY="${BENCH_ONLY:-}" bash -ec '
  source /opt/ros/lyrical/setup.bash
  out=target/bench/$NAME; mkdir -p "$out"; rm -f "$out"/*.txt
  [ -n "$BENCH_ONLY" ] || unset BENCH_ONLY
  source=$(ls bench/"$NAME".c*); compiler=gcc; [ "${source##*.}" = c ] || compiler=g++
  if [ "$source" -nt "$out/bench" ] || [ bench/common.h -nt "$out/bench" ]; then
    includes=$(for d in /opt/ros/lyrical/include/*/; do printf -- "-I%s " "$d"; done)
    libraries=$(sed -n "s|^// libs: ||p" "$source")
    $compiler -O2 -Wno-deprecated-declarations -o "$out/bench" "$source" $includes -L/opt/ros/lyrical/lib $libraries \
      -Wl,-rpath-link,/opt/ros/lyrical/lib
  fi
  overlay=$OVERLAY
  if [ -n "$ONLY" ]; then  # 挙げた .so だけRust版にする
    overlay=$PWD/$out/overlay; rm -rf "$overlay"; mkdir -p "$overlay"
    for library in $ONLY; do cp "$OVERLAY/$library" "$overlay/"; done
  fi
  for run in $(seq "$RUNS"); do
    "$out/bench" >> "$out/c.txt"
    LD_LIBRARY_PATH=$overlay:$LD_LIBRARY_PATH "$out/bench" >> "$out/rust.txt"
  done
'
python3 - "target/bench/$NAME" <<'PY'
import collections, statistics, sys
def load(path):
    values = collections.OrderedDict()
    for line in open(path):
        name, value = line.split()
        values.setdefault(name, []).append(float(value))
    return values
c, rust = (load(f"{sys.argv[1]}/{v}.txt") for v in ("c", "rust"))
print(f"{'':32}{'C (ns)':>12}{'Rust (ns)':>12}{'C/Rust':>8}{'最小値で':>9}")
for name in c:
    a, b = statistics.median(c[name]), statistics.median(rust[name])
    print(f"{name:32}{a:12.1f}{b:12.1f}{a / b:8.2f}{min(c[name]) / min(rust[name]):10.2f}")
PY
