#!/usr/bin/env bash
# ros2-abi の #[repr(C)] 構造体を、apt のヘッダでコンパイルしたCの sizeof / offsetof と突き合わせる。
#   tools/layout_check.sh            全モジュール
#   tools/layout_check.sh rcutils    1モジュールだけ
# 使うヘッダは各モジュール先頭の `//! c-headers: a/b.h c/d.h` に書く。
# インストールされないヘッダは `//! c-include: <リポジトリからの相対パス>` で探す場所を足す。
set -euo pipefail
cd "$(dirname "$0")/.."
python3 -I tools/layout_check.py "$@"
cp Cargo.lock target/layout/Cargo.lock
tools/dev.sh exec bash -euc '
  cd /ws/target/layout
  CARGO_TARGET_DIR=/ws/target/layout/build cargo run -q --offline > check.c
  includes=$(find /opt/ros/lyrical/include -mindepth 1 -maxdepth 1 -type d -printf "-I%p ")
  gcc -std=c11 -D_GNU_SOURCE -fsyntax-only $includes $(cat include-dirs) check.c
  echo "layout ok: $(grep -c "\"sizeof" check.c) structs, $(grep -c "offsetof" check.c) fields"
'
