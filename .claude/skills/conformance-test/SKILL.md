---
name: conformance-test
description: Rust版ライブラリが本物の ROS 2 Lyrical と同じ挙動かを確かめる手順。crates/ を変更した後、または「テスト」「検証」「互換性」と言われたら使う。
---
# 適合テスト

原則：**オラクルは本物のC版**。テストは自作より先に upstream の gtest をそのまま使い、同じテストバイナリを C版 / Rust版 の `.so` に差し替えて2回走らせる。

1. `tools/dev.sh build` — コンテナ内で全クレートをビルドし `target/overlay/lib` に並べる。
2. `tools/abi_check.sh`（公開シンボルの過不足、SONAME、依存）と `tools/layout_check.sh`（構造体レイアウト）。
3. `tools/conformance.sh <package>` — upstream テスト。C版のベースラインとRust版を続けて走らせ、差分を出す。
4. `tools/integration.sh` — rclcpp / rclpy / ros2cli / rosbag2 を各RMWで動かす。

移植の途中は `tools/hybrid.sh <package> <モジュール...>` を使う。挙げたモジュールだけRust、残りは上流のCのままの `.so` を組み立てて同じテストにかける。1ファイル移すたびに全テストを回せるので、壊したファイルがすぐ分かる。並行に作業するときは `HYBRID=<名前>` で置き場所を分ける。

判定：
- 合格 = 「C版で通るテストが全てRust版でも通る」。C版でも落ちるものは環境要因として分ける。
- 落ちたテストを飛ばす・緩める・消すことで緑にしない。upstream がC内部実装（PLT差し替えのモック等）に依存していて原理的に成立しないものだけ、理由つきで `tools/known_differences.txt` に書く。
- 新しく見つけたバグは、直す前に落ちるテストを書いて落ちることを確認する。
