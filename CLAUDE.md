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
tools/regress.sh <pkg>        # regress/<pkg>.c。上流の不具合の再現をC版とRust版で並べる
tools/fuzz.sh <names|yaml>    # C版とRust版に同じ乱数入力を与えて比べる
tools/integration.sh          # 公式の rclcpp / rclpy / ros2cli / rosbag2 と 3 RMW で動かす
tools/pytest_upstream.sh <pkg># 公式の rclpy / ros2xxx のまま、上流の pytest をC版とRust版で比べる
tools/checked_build.sh <種類> # overflow（溢れで止まる）/ thread（TSan）/ address（ASan）の版を作る
tools/sanitized_tests.sh <thread|address> <pkg..> # その版で上流テストを走らせ、報告を自分のコードとそれ以外に分ける
tools/dev.sh exec stability/<名前>.sh # startup / exception / race / wrap / clock / restart / exhaust / rtos/run
tools/faults.sh [外乱..]      # 一時停止・CPU不足・突然死・枯渇から戻るかをC版とRust版で比べる
RLR_CONTAINER=rlr-soak tools/soak.sh # 長時間の運転。ネットワークを切った専用のコンテナで
tools/bench.sh <名前>         # bench/<名前>.c(pp)。C版とRust版を交互に測る（他の作業を止めてから）
```

- Rust は 1.99 以上（可変長引数の関数定義を使う）。
- 上流との違いは全て `docs/DEVIATIONS.md` に書く。安定性の試験の一覧と結果は `docs/STABILITY.md`。
- C++ の例外（RMW のメモリ不足など）がRustの関数を通り抜ける。境界は `extern "C-unwind"`、外の関数を呼ぶ間に持つロックや印は `Drop` で返す。
- 試験を同時に走らせるときは `ROS_DOMAIN_ID` か、コンテナ（`RLR_CONTAINER`）を分ける。混線すると結果が意味を失う。
- ログのマクロ（`log!` `debug!` `log_named!`）の最初の引数は、上流でそのログを出すCの関数名。
- 上流に無いロックを足したら `at_fork!` で子プロセスに残らないようにする。
- `target/` は生成物。上流ソースは `target/upstream/`（版は `tools/upstream.lock`）。
