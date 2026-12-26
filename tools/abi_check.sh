#!/usr/bin/env bash
# Rust版 .so の外形を apt の実物と突き合わせる。
#   - SONAME が同じ
#   - apt版が公開するシンボルを全て、同じ種別で公開している（データはサイズも）
#   - 余分なシンボルを公開していない
#   - 新しい依存ライブラリを持ち込んでいない（libgcc_s, ld-linux は Rust のランタイムが使う）
# 意図的に公開しないシンボルは tools/abi_allow_missing.txt に理由つきで書く。
set -euo pipefail
cd "$(dirname "$0")/.."
tools/dev.sh exec python3 -I /ws/tools/abi_check.py "$@"
