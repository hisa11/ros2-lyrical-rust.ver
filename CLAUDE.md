# ros2-lyrical-rust.ver

ROS 2 Lyrical（Ubuntu 26.04）のCコア層を、同じSONAME・同じC ABIのRust cdylibへ1ライブラリずつ差し替える。
rclcpp / rclpy / ros2cli / rosbag2 / RMW は無改造の公式バイナリのまま動かす。

## 優先順位
1. 既存バイナリとの互換性（ABI、戻り値、エラー文、環境変数、ログの書式）
2. 安定性（データ競合、二重解放、範囲外参照を無くす）
3. 速度。計測で示せたものだけを入れる

## 役割とモデル（`.claude/agents/`）
| 役割 | エージェント | モデル |
|---|---|---|
| ネット検索・上流の調査 | `web-researcher` | sonnet |
| 移植の実装 | `rust-porter` | opus |
| 適合テストの実行と切り分け | `conformance-runner` | sonnet |
| FFI境界のレビュー（読み取り専用） | `ffi-reviewer` | opus |

ネット検索は自分で行わず `web-researcher` に任せる。

## 作業手順
書く前に `.claude/skills/rust-abi-port`、検証は `conformance-test`、速度は `perf-bench` のSkillに従う。

```bash
tools/dev.sh up               # ros:lyrical ベースのコンテナと上流ソースを用意
tools/dev.sh build [crate]    # target/overlay（配布用）と target/overlay-fi（テスト用）
tools/abi_check.sh [lib.so]   # 公開シンボル・SONAME・依存をaptの実物と比較
tools/layout_check.sh [mod]   # ros2-abi の構造体を実物のヘッダと比較
tools/conformance.sh <pkg>    # 上流テストをC版とRust版で実行して差分を出す
tools/hybrid.sh <pkg> <mod..> # 挙げたモジュールだけRust、残りはCの .so を作ってテスト（移植の途中で使う）
```

- Rust は 1.99 以上（可変長引数の関数定義を使う）。
- 上流との違いは全て `docs/DEVIATIONS.md` に書く。
- `target/` は生成物。上流ソースは `target/upstream/`（版は `tools/upstream.lock`）。
