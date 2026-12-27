---
name: conformance-test
description: Rust版ライブラリが本物の ROS 2 Lyrical と同じ挙動かを確かめる手順。crates/ を変更した後、または「テスト」「検証」「互換性」と言われたら使う。
---
# 適合テスト

原則：**オラクルは本物のC版**。テストは自作より先に upstream の gtest をそのまま使い、同じテストバイナリを C版 / Rust版 の `.so` に差し替えて2回走らせる。

1. `tools/dev.sh build` — コンテナ内で全クレートをビルドし `target/overlay/lib` に並べる。
2. `tools/abi_check.sh`（公開シンボルの過不足、SONAME、依存）と `tools/layout_check.sh`（構造体レイアウト）。
3. `tools/conformance.sh <package>` — upstream テスト。C版のベースラインとRust版を続けて走らせ、差分を出す。
4. `tools/regress.sh <package>` と `tools/fuzz.sh <names|yaml>` — 直した不具合の再現と、C版との差分ファズ。
5. `tools/integration.sh` — rclcpp / rclpy / ros2cli / rosbag2 を各RMWで動かす。
6. `tools/pytest_upstream.sh <rclpy|ros2xxx>` と `tools/conformance.sh <rclcpp|rclcpp_action>` — 上位の公式テスト。

7. 並行性・後始末・ロック・確保に触ったら、`docs/STABILITY.md` の試験のうち関わるものを走らせる。最低限は次の5つ。
   - `python3 tools/panic_sites.py --check`（使用中に止まりうる箇所が増えていないか）
   - `tools/checked_build.sh thread` と `address` のあと、`tools/dev.sh exec stability/race.sh` と `tools/sanitized_tests.sh <thread|address> <package>`
   - `tools/dev.sh exec stability/exception.sh`（C++の例外が通り抜けたあとに固まらないか）
   - `tools/dev.sh exec python3 stability/nomem.py first`（起動直後の最初の1回で確保に失敗しても落ちないか。`core` は慣らしたあとを見る）
   - `tools/faults.sh memory_exhausted kill_peer`（枯渇と突然死からの復帰）

移植の途中は `tools/hybrid.sh <package> <モジュール...>` を使う。挙げたモジュールだけRust、残りは上流のCのままの `.so` を組み立てて同じテストにかける。1ファイル移すたびに全テストを回せるので、壊したファイルがすぐ分かる。並行に作業するときは `HYBRID=<名前>` で置き場所を分ける。

試験どうしを同時に走らせるときは `ROS_DOMAIN_ID` を分ける。長時間の運転は `RLR_CONTAINER=rlr-soak` のように、ネットワークを切った専用のコンテナで行う（混線すると、抜けの数やメモリの傾きが意味を失う）。

判定：
- 合格 = 「C版で通るテストが全てRust版でも通る」。C版でも落ちるものは環境要因として分ける。
- 落ちたテストを飛ばす・緩める・消すことで緑にしない。upstream がC内部実装（PLT差し替えのモック等）に依存していて原理的に成立しないものだけ、理由つきで `tools/known_differences.txt` に書く。
- 「1回だけ落ちた」で決めない。落ちたテストだけを、C版とRust版で同じ回数・同じ負荷で繰り返して率を比べる。下の競合はC版でも同じ率で起きる。
  - rclcpp `test_time_source` / `test_time`：`TimeSource::destroy_clock_sub()` が、スレッドの `spin()` より先に `cancel()` を呼ぶと戻らない。
  - rclcpp `test_executors_busy_waiting`：条件なしの `cv.wait_for` が、先に来た通知を逃して10秒待つ。
- 終わらないテストは `gdb -p` でスタックを見る。コンテナの外からは `set sysroot /proc/<pid>/root` が要る。
- 新しく見つけたバグは、直す前に落ちるテストを書いて落ちることを確認する。
