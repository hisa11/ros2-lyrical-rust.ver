# ros2-lyrical-rust.ver

ROS 2 Lyrical（Ubuntu 26.04）のCコア層を、同じ SONAME・同じC ABI の Rust 実装に差し替えるオーバーレイ。

rclcpp / rclpy / ros2cli / rosbag2 / RMW は apt の公式バイナリのまま動く。ノードの再ビルドも要らない。

## 置き換えるもの

| ライブラリ | 役割 |
|---|---|
| `librcutils.so` | ログ、文字列、ハッシュ表、時刻、エラー |
| `librosidl_runtime_c.so` | メッセージの文字列・列、型記述 |
| `librmw.so` | RMWの共通型と検査 |
| `librmw_implementation.so` | RMWの選択と読み込み |
| `librcl_yaml_param_parser.so` | パラメータファイルの解析 |
| `librcl_logging_interface.so` | ログの保存先 |
| `librcl.so` | ノード、pub/sub、サービス、タイマー、wait set、引数、グラフ |
| `librcl_action.so` | アクション |
| `librcl_lifecycle.so` | ライフサイクルノード |

置き換えないもの：rclcpp と rclpy、RMW の各実装（Fast DDS / Cyclone DDS / Zenoh）、`rcl_logging_spdlog`、メッセージの型サポート。通信そのものは今までと同じ公式のコードが行う。

## 使い方

Rust 1.99 以上が要る（Ubuntu 26.04 の apt より新しいので rustup で入れる）。

```bash
mkdir -p ~/ros2_rust_ws/src && cd ~/ros2_rust_ws/src
git clone https://github.com/hisa11/ros2-lyrical-rust.ver.git
cd .. && source /opt/ros/lyrical/setup.bash
colcon build --packages-select ros2_core_rust
source install/setup.bash        # この端末から起動するノードだけがRust版を使う
```

読み込まれているかは `grep librcl.so /proc/<pid>/maps` で分かる。`install/ros2_core_rust/lib/librcl.so` と出ればRust版。

戻すときは `install/setup.bash` を読み込まない端末で起動する。`/opt/ros/lyrical` には何も書かない。

`apt upgrade` で ROS 2 のコア層の版が変わったら、ビルドし直すまで `rcl_init` が失敗する（どのパッケージが何から何に変わったかを書いて止まる）。構造体の配置が変わっていれば、ビルドのほうが失敗する。食い違ったまま動いて使用中に壊れるのを防ぐため。

一部だけ使うこともできる。

```bash
colcon build --packages-select ros2_core_rust --cmake-args "-DLIBRARIES=rcutils;rcl_yaml_param_parser"
```

## 上流との違い

戻り値・エラー文・環境変数・ログの書式は上流に合わせている。意図して変えた箇所は [docs/DEVIATIONS.md](docs/DEVIATIONS.md) に全て書いてあり、そこに無い違いはバグとして扱う。

変えたのは主に、データ競合・二重解放・範囲外参照・確保失敗時の後始末。直すと利用者から見える結果が変わる不具合は、上流のまま残して同じ文書に挙げた。

## 安定性

長時間の運転、メモリ不足、相手の突然死、CPU不足、時刻の飛び、micro-ROS（FreeRTOS）との組み合わせを、C版と並べて試した。結果と、確かめていないこと、公式側に残る限界は [docs/STABILITY.md](docs/STABILITY.md)。

実機で初めて使うときは、公式版へすぐ戻せる状態で、使う構成のまま長く動かしてから本番に入れること。

## 検証

C版（apt の公式バイナリ）を正解とし、同じテストバイナリを `LD_LIBRARY_PATH` だけ替えて両方で走らせる。9ライブラリ自身のテストだけは、メモリ確保の失敗をわざと起こす設定が要る。そこで、同じ版のソースをその設定でビルドしたC版と比べる。

| 検査 | C版 | Rust版 |
|---|---|---|
| 公開シンボル・SONAME・依存（`tools/abi_check.sh`） | — | 9ライブラリとも一致（意図して外した11個は DEVIATIONS.md） |
| 構造体の大きさと配置（`tools/layout_check.sh`） | — | 155構造体・569フィールドが一致 |
| 9ライブラリ自身の上流テスト（`tools/conformance.sh`） | 2496 通過 | 2496 通過 |
| rclcpp・rclcpp_action の上流テスト | 1579 通過 | 1577 通過、2 失敗（1つのテストで、下の競合） |
| rclpy の上流テスト（`tools/pytest_upstream.sh`） | 710 通過、2 失敗 | 710 通過、2 失敗（C版と同じ `test_destruction_order`） |
| ros2cli の上流テスト（12パッケージ） | 187 通過、2 失敗 | 187 通過、2 失敗（C版と同じ。テストが pytest 自身の引数を読むため） |
| 不具合の再現（`tools/regress.sh`） | 60項目中 52項目が失敗 | 60項目とも正常 |
| 混在した通信（`tools/integration.sh`。3 RMW × 11シナリオ × Rust同士・C→Rust・Rust→C） | — | 99通りとも正常 |
| 乱数入力でC版と比較（`tools/fuzz.sh`。YAML 約300万件とトピック名） | — | 差は意図した修正だけ。異常終了0 |

数は、テストケースと、テストの実行ファイルが最後まで正常に終わったかの両方を1件ずつ数えたもの。

次の不安定さは上流にもあり、C版でも同じくらいの率で起きる。

- rclcpp の `test_time_source` と `test_time` がまれに終わらない。`TimeSource::destroy_clock_sub()` の `cancel()` が、別スレッドの `spin()` より先に呼ばれると取り消しが失われる。`test_time_source` は C版 10/30、Rust版 12/30（他の試験と同時に動かしたとき）、`test_time` の該当項目は C版 6/240、Rust版 9/240。
- rclcpp の `test_executors_busy_waiting` がまれに失敗する。条件なしの `cv.wait_for` が、先に来た通知を逃す。繰り返すと C版 54/240、Rust版 52/240。
- Cyclone DDS で、同じ型のパブリッシャを複数のスレッドから作り壊しすると落ちることがある。

## 性能

C版と交互に測った中央値。x86_64（4コアの仮想マシン）、`tools/bench.sh`。

**通信の遅延と起動時間は変わらない。** publish から受信までのうちコア層が占めるのは、1KBで12〜15%、1MBでは1%。残りは RMW と rclcpp で、ここは同じ公式のコードを使っている（[内訳と、通信を速くする設定](docs/STABILITY.md#7-コア層を速くすれば-ros-が速くなるか)）。速くなるのは、エンティティの多い executor、ログ、パラメータファイル、多数のゴールを持つアクションサーバ。

| 項目 | C | Rust | 比 |
|---|---:|---:|---:|
| 5000パラメータのYAMLを読む | 36.4 ms | 3.6 ms | 10.2 |
| 2万要素の実数配列のYAMLを読む | 62.8 ms | 4.2 ms | 15.0 |
| 20パラメータのYAMLを読む | 20.5 µs | 17.5 µs | 1.2 |
| `rcl_wait`（タイマー20個） | 1097 ns | 299 ns | 3.7 |
| `rcl_wait`（購読20個とタイマー20個） | 1620 ns | 868 ns | 1.9 |
| `rcl_wait`（購読1個） | 140 ns | 107 ns | 1.3 |
| ログ出力（1行の書式化と出力） | 463 ns | 327 ns | 1.4 |
| 無効なレベルのログの判定 | 5.4 ns | 1.6 ns | 3.4 |
| ゴール1000個の全取り消し | 10.8 µs | 3.6 µs | 3.0 |
| ゴール1000個の受け付けから期限切れまで | 2.7 ms | 1.5 ms | 1.8 |
| publish（受信者なし） | 438 ns | 416 ns | 同等 |
| 時刻の取得 | 25.5 ns | 24.9 ns | 同等 |
| rclcpp の publish から受信まで（最小値） | 3.1 µs | 3.1 µs | 同等 |
| rclcpp のサービス呼び出し（最小値） | 7.6 µs | 7.8 µs | 同等 |
| rclcpp ノードの起動から終了まで | 130.1 ms | 130.3 ms | 同等 |
| `rcl_lifecycle_get_state` | — | 約4 ns遅い | 0.5 |

rclcpp を通した値は揺れが大きいので最小値で比べた。メモリは1プロセスあたり約1 MB増える（27.7 → 28.7 MB）。

## 制限

- 実行して確かめたのは x86_64 だけ。aarch64 は型検査（`cargo check`）が通ることまで。
- LTTng によるトレース、PREEMPT_RT カーネル、数日以上の連続運転は未検証。
- `.so` は1つ約2MB（公式は15〜300KB）。Rust の標準ライブラリをそれぞれが含むため。
- rclcpp 32.0.7 などの版（[tools/upstream.lock](tools/upstream.lock)）に合わせている。版が違えば起動時に止まる。

## 開発

Docker が要る。コマンドの一覧は [CLAUDE.md](CLAUDE.md)。

```bash
tools/dev.sh up && tools/dev.sh build
tools/abi_check.sh && tools/layout_check.sh
tools/conformance.sh rcl
tools/integration.sh
```

## ライセンス

Apache-2.0（[LICENSE](LICENSE)）。Apache-2.0 の ROS 2 のコードを移植したもので、元のリポジトリと著作権者は [NOTICE](NOTICE) にある。
