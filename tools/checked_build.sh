#!/usr/bin/env bash
# 検査を埋め込んだ版を target/overlay-<種類>/lib に作る。上流のテスト用の機能（フォルトインジェクション）も有効。
#   tools/checked_build.sh overflow   整数の溢れと debug_assert! で止まる版
#   tools/checked_build.sh thread     ThreadSanitizer   （使うときは LD_PRELOAD=libtsan.so.2）
#   tools/checked_build.sh address    AddressSanitizer  （使うときは LD_PRELOAD=libasan.so.8）
# 上流のテストは OVERLAY=target/overlay-overflow/lib tools/conformance.sh <pkg> のように走らせる。
set -euo pipefail
cd "$(dirname "$0")/.."
KIND=${1:?overflow か thread か address}
tools/dev.sh exec env KIND="$KIND" bash -euc '
  export CARGO_TARGET_DIR=/ws/target/cargo-$KIND
  export ROS2_CORE_RUST_BUILT_FOR=$(python3 -I tools/installed_versions.py)
  export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
  options=(--release --workspace --features fault-injection)
  output=$CARGO_TARGET_DIR/release
  if [ "$KIND" = overflow ]; then
    export RUSTFLAGS="-C relro-level=partial -C overflow-checks=on -C debug-assertions=on"
  else
    # sanitizer は標準ライブラリごと計装する。安定版の rustc で -Z を使うための変数。
    export RUSTC_BOOTSTRAP=1 RUSTFLAGS="-C relro-level=partial -C force-frame-pointers=yes -Z sanitizer=$KIND"
    target=x86_64-unknown-linux-gnu
    options+=(-Z build-std=std,panic_unwind --target $target)
    output=$CARGO_TARGET_DIR/$target/release
  fi
  cargo build -q "${options[@]}"
  mkdir -p "target/overlay-$KIND/lib"
  install -m 644 "$output"/lib*.so "target/overlay-$KIND/lib/"
'
