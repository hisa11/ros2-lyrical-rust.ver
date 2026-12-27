#!/usr/bin/env bash
# 開発コンテナの入口。
#   tools/dev.sh up             イメージとコンテナを用意し、upstream を取得する
#   tools/dev.sh build [crate]  ビルドして target/overlay{,-fi}/lib に置く（省略時は全クレート）
#   tools/dev.sh exec <cmd...>  コンテナ内（ROS環境つき）で実行する
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
NAME=${RLR_CONTAINER:-rlr}
IMAGE=${RLR_IMAGE:-rlr-dev}

in_ros() { docker exec -i -w /ws "$NAME" bash -c '. /opt/ros/lyrical/setup.bash; export PATH=$PATH:/root/.cargo/bin; "$@"' _ "$@"; }

up() {
  docker image inspect "$IMAGE" >/dev/null 2>&1 || docker build --network host -t "$IMAGE" -f docker/Dockerfile.dev docker
  if ! docker inspect "$NAME" >/dev/null 2>&1; then
    # Rust のツールチェーンはホストの rustup を共有する（1.99 以上が必要。Ubuntu 26.04 の apt は 1.97 まで）。
    # Fast DDS は共有メモリを使う。既定の 64MB では、落ちるテストの残骸ですぐ埋まる。
    docker run -d --name "$NAME" --network host --cap-add SYS_PTRACE --shm-size 1g \
      -v "$ROOT:/ws" -v "$HOME/.rustup:/root/.rustup:ro" -v "$HOME/.cargo:/root/.cargo" \
      -w /ws "$IMAGE" sleep infinity >/dev/null
  fi
  docker start "$NAME" >/dev/null
  mkdir -p target/upstream
  local repo tag dir pids=()
  while read -r repo tag; do
    dir=target/upstream/$(basename "$repo")
    [ -d "$dir" ] && continue
    git clone -q --depth 1 -b "$tag" "https://github.com/$repo.git" "$dir" 2>/dev/null & pids+=($!)
  done < <(grep -vE '^\s*(#|$)' tools/upstream.lock)
  for p in "${pids[@]}"; do wait "$p"; done
}

build() {
  # overlay: 配布用。overlay-fi: upstream テスト用（RCUTILS_ENABLE_FAULT_INJECTION 相当を有効化）。
  in_ros bash -euc '
    select=(--workspace); wanted="lib*.so"
    if [ $# -gt 0 ]; then select=(-p "$1"); wanted="lib$1.so"; fi
    place() {  # <cargo出力> <overlay>
      mkdir -p "$2/lib"
      for so in "$1"/release/$wanted; do install -m 644 "$so" "$2/lib/"; done
    }
    # 起動時の版の照合に使う（crates/rcl/src/installed.rs）
    export ROS2_CORE_RUST_BUILT_FOR=$(python3 -I tools/installed_versions.py)
    CARGO_TARGET_DIR=/ws/target/cargo cargo build -q --release "${select[@]}"
    place target/cargo target/overlay
    # 上流のテストは mimick でPLTを差し替えて libc を偽装する。full RELRO だとRustはGOTを直接読むため、
    # テスト用だけ partial にしてPLT経由の呼び出しにする。
    RUSTFLAGS="-C relro-level=partial" CARGO_TARGET_DIR=/ws/target/cargo-fi \
      cargo build -q --release "${select[@]}" --features fault-injection
    place target/cargo-fi target/overlay-fi
  ' _ "$@"
}

case "${1:-}" in
  up) up ;;
  build) shift; build "$@" ;;
  exec) shift; in_ros "$@" ;;
  *) sed -n '2,6p' "$0"; exit 2 ;;
esac
