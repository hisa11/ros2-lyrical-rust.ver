#!/usr/bin/env bash
# 移植の途中で使う。指定したモジュールだけRust、残りは上流のCのままの .so を作り、上流のテストにかける。
#   tools/hybrid.sh rcl lexer lexer_lookahead          組み立ててテスト
#   CTEST_ARGS="-R test_lexer" tools/hybrid.sh rcl lexer
#   HYBRID=<名前> ...                                   置き場所を分けて並行に作業する
# クレートの build.rs は PORT_ONLY に挙がったモジュールだけをコンパイルする。
set -euo pipefail
cd "$(dirname "$0")/.."
PKG=${1:?package name}; shift
OUT=target/hybrid/$PKG-${HYBRID:-main}
mkdir -p "$OUT/lib"
[ -f "target/conformance/$PKG/build.ninja" ] || VARIANTS=c tools/conformance.sh "$PKG"
tools/dev.sh exec env PKG="$PKG" OUT="/ws/$OUT" PORT_ONLY="$*" bash -euc '
  # overlay-fi と同じ理由で partial RELRO。
  RUSTFLAGS="-C relro-level=partial" CARGO_TARGET_DIR="$OUT/cargo" \
    cargo rustc -q --release -p "$PKG" --lib --features fault-injection --crate-type staticlib
  objects=()
  for object in /ws/target/conformance/$PKG/CMakeFiles/$PKG.dir/src/$PKG/*.c.o; do
    module=$(basename "$object" .c.o)
    case " $PORT_ONLY " in *" $module "*) ;; *) objects+=("$object") ;; esac
  done
  needed=$(readelf -d "/opt/ros/lyrical/lib/lib$PKG.so" | sed -n "s/.*NEEDED.*\[\(.*\)\]/-l:\1/p")
  gcc -shared -o "$OUT/lib/lib$PKG.so" -Wl,-soname,"lib$PKG.so" -Wl,-z,relro -Wl,--gc-sections -Wl,-z,defs \
    "${objects[@]}" -Wl,--whole-archive "$OUT/cargo/release/lib$PKG.a" -Wl,--no-whole-archive \
    -L/opt/ros/lyrical/lib $needed -lgcc_s -lm
  echo "hybrid: ${#objects[@]} C objects + Rust [$PORT_ONLY]"
'
OVERLAY=$OUT/lib VARIANTS=rust tools/conformance.sh "$PKG"
