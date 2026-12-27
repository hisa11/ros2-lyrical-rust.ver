# 安定性の検証

「長く動かしても落ちない。落ちるなら起動時に落ちる」を、どこまで確かめたかの記録。

判定の基準は、公式のC版。同じプログラムを同じ条件でC版とRust版の両方で動かし、悪くなっていないことを見る。「何時間動けば合格」という公式の基準は見つからなかったので、長時間の運転も絶対値ではなくC版との傾きの差で判断する。

環境は x86_64、4コアの仮想マシン、Ubuntu 26.04 のコンテナ。

## 結論

- 9ライブラリの中に、使用中に自分から止まる（panic / abort する）箇所は残っていない。残る9か所は全て起動時のメモリ確保の失敗。
- 版の食い違い、関数の不足、設定の誤りは、起動時に理由つきで止まる。
- メモリ不足・相手の突然死・CPU不足・ディスク満杯などの外乱11種では、C版と同じかそれより良い結果になった。落ちるのは RMW の中（Zenoh と Cyclone DDS のメモリ不足）で、C版でも同じ所で落ちる。
- この検証で、Rust版だけの不具合を3件見つけて直した（[下](#この検証で見つけて直したもの)）。
- 実機、PREEMPT_RT カーネル、aarch64、数日以上の連続運転は確かめていない（[下](#確かめていないこと)）。

## この検証で見つけて直したもの

| 不具合 | 起きること | 直し方 |
|---|---|---|
| RMW が投げた C++ の例外が、Rustの関数を後片付けなしで通り抜ける | メモリ不足のとき Fast DDS は `std::bad_alloc` を投げる。ログ用のロックと「使用中」の印が残り、あとで `rclcpp::shutdown` やノードの破棄が戻らなくなる。C版では起きない | 境界を `extern "C-unwind"` にし、通り抜けるときに必ず後片付けをする |
| ログのレベルの判定が、レベルを変えているスレッドを待つ | 優先度の低いスレッドがロックを持ったまま押しのけられ、1ms周期の実時間スレッドが最悪 8.2ms 遅れる（1ms超えが8秒間に357回） | 読む側は何も待たない構造にした。1ms超えは0回 |
| 終了・初期化と同時にロガーのレベルを変えると、別のアロケータで解放する | 独自アロケータを使うときのメモリ破壊か漏れ | 確保の間に切り替わったら、やり直す |

## 1. 落ちるなら起動時に落ちる

`tools/dev.sh exec stability/startup.sh`（15項目）、`stability/colcon.sh`（7項目）。

| 状況 | 結果 |
|---|---|
| `apt upgrade` で ROS 2 の版が変わった（`rcl` `rcutils` `rmw` `rosidl_runtime_c`） | `rcl_init` が、どのパッケージが何から何に変わったかを書いて失敗する。rclcpp でも rclpy でも起動しない |
| 変わったことを承知で動かす | `ROS2_CORE_RUST_SKIP_VERSION_CHECK=1` |
| 公式側が必要とする関数が `.so` に無い | 起動時に動的リンカが止める。環境フックが設定する `LD_BIND_NOW=1` の効果で、これが無いと、その関数を呼んだ瞬間に落ちる |
| 構造体の配置が変わった | `colcon build` が失敗する（155構造体・569フィールドを、入っているヘッダと比べる） |
| RMW が無い、パラメータファイルが無い・壊れている | 起動時に失敗する（C版と同じ） |

`LD_BIND_NOW=1` で延びる起動時間は、Fast DDS で差なし（約135ms）、Cyclone DDS で約4ms。

`.deb` を手で差し替えるなどして、`package.xml` の版を変えずに中身だけ変えた場合は気付けない。

## 2. 使用中に自分から止まらない

| 検査 | 方法 | 結果 |
|---|---|---|
| panic の入口 | `tools/panic_sites.py --check`。出来上がった `.so` の機械語から数える | 使用中の経路に0。起動時の確保失敗が9か所 |
| 整数の溢れ、`debug_assert!` | 溢れたら止まる版（`tools/checked_build.sh overflow`）で上流のテスト | 2163件通過、溢れ0 |
| データ競合 | ThreadSanitizer 版で上流のテスト、模擬ロボット、ログの集中試験 | 9ライブラリのコードでは0（RMW の中では約80件） |
| 範囲外、解放後の使用 | AddressSanitizer 版で同じもの | 0 |
| 解放し忘れ | 同上。C版と個数を比べる | 全パッケージでC版と同じか少ない |
| C++ の例外が通り抜ける | `stability/exception.sh`。送信・ログの途中で1000回ずつ投げる | 固まらない。8項目ともC版と同じ |

検査そのものが効いていることも確かめた。わざと公開の順序を弱めた版と、読み手がいても解放する版を作ると、それぞれ ThreadSanitizer と AddressSanitizer が検出する。

上流のテスト専用の関数（`crates/rmw_implementation/src/test_hooks.rs`）だけは、呼ぶたびに漏れる。配布する `.so` には入らない。

## 3. 長時間の運転

`tools/soak.sh`。制御側と相手側の2プロセスで、300Hzの指令の往復、サービス50回/s、アクション10回/s、ログ100行/s、パラメータの変更を続ける。`CHURN=4` では、ノードと端点一式の生成と破棄も毎秒4回くり返す。

<<SOAK>>

時間でしか出ない不具合は、時間を進めて確かめた。

| 試験 | 何の代わりか | 結果 |
|---|---|---|
| `stability/wrap.sh` | `rcl_wait` の32ビットの通し番号が一周する（1kHzで約50日） | 一周の前後で、待ち損ね・誤検出とも0 |
| `tools/uptime.sh` | 起動から24.9日（2^31 ms）と49.7日（2^32 ms）をまたぐ、1年、20年 | タイマーと送受信の回数がC版と同じ |
| `stability/clock.sh jump` | NTPやRTC電池切れで、時刻が1時間・10年進む、1970年に戻る | 経過時間のタイマー（`create_wall_timer`）は影響なし。C版と同じ |
| `stability/clock.sh sim` | `use_sim_time` で時刻が止まる、ループ再生で戻る、20倍速 | C版と同じ |
| `stability/restart.sh` | 起動直後や動作中のでたらめな時点で止める。C版200回、Rust版200回 | 異常終了0、固まり0 |

**時刻が戻ると、システム時刻・ROS時刻のタイマーは、元の時刻に追いつくまで止まる。** C版も同じ。時刻が1時間戻れば1時間止まる。周期処理には `create_wall_timer`（steady clock）を使うこと。

## 4. メモリ不足

ふつうの Linux では `malloc` はめったに失敗せず、先に OOM killer がプロセスを殺す。それは次の節の「相手が突然死する」にあたる。`malloc` が失敗するのは、`ulimit -v`、オーバーコミットの禁止（`vm.overcommit_memory=2`）、アドレス空間の狭い32ビット機など。

| 試験 | C版 | Rust版 |
|---|---|---|
| 9ライブラリ自身の確保を、1回ずつ順に失敗させる（C版 5626通り、Rust版 5426通り、`stability/nomem.py core`） | 異常終了2 | 異常終了0 |
| rclcpp・RMW を含む全部の確保を失敗させる（約220通り、`nomem.py any`） | 異常終了3 | 異常終了1 |
| 動作中に6秒間、新しいメモリを一切取れなくする（`stability/exhaust.sh`）：Fast DDS | 8回中8回、復帰して続行 | 8回中8回、復帰して続行 |
| 同：Cyclone DDS | 64回中21回、`libddsc` の中で abort | 64回中31回、同じ `libddsc` の中で abort |
| 同：Zenoh | 8回中8回、Zenoh の中で abort | 8回中8回、同じ |

- 送信・受信・タイマー・サービス・アクション・ログ・パラメータの読み出しでは、コア層はメモリを確保しない。定常動作の周期処理が、コア層の確保失敗で止まることは無い。
- Rust版に残る異常終了1件は、rclcpp_action が初期化に失敗したゴールハンドルを片付けようとする公式側の不具合。C版でも同じ番号で落ちる。
- Cyclone DDS の 21/64 と 31/64 は、差があるともないとも言い切れない（Fisherの正確確率で p = 0.10）。止まるのは必ず `libddsc` の中で、Rust のコードは止まらない。Rust版はコア層の確保の回数が少ないので、枯渇して最初に失敗する確保が `libddsc` のものになりやすい、という説明はできる（推測）。
- メモリ不足でも続けたいなら Fast DDS を選ぶ。どの RMW でも、起動時にノードと端点を作りきり、動作中に作らないこと。

## 5. 一時的な性能低下と外乱

`tools/faults.sh`。3つの RMW で、外乱が去ってから指令・サービス・アクションの全部が元の8割の速さに戻るまでの秒数。

| 外乱 | C版 | Rust版 |
|---|---|---|
| 相手が3秒止まる | 0.5〜1.0 | 0.5〜1.0 |
| 相手が30秒止まる（生存確認の期限を超える） | 0.5〜1.5 | 0.5〜1.5 |
| 制御側が5秒止まる | 0.0 | 0.0 |
| 8秒間、CPUを約15%しか使えない | 0.8〜1.3 | 0.8〜1.3 |
| 相手が突然死して起動し直す、を5回 | 0.0〜1.5 | 0.0〜0.5 |
| `/dev/shm` が満杯 | 0.0 | 0.0 |
| fd の上限 | 0.0 | 0.0 |
| ログの保存先が満杯 | 0.0 | 0.0 |
| 画面出力の読み手が6秒止まる | 0.0 | 0.0 |

- 止まっていた側が戻っても、タイマーは溜まった回数を連発しない。過ぎた周期は飛ばす。
- **画面出力が詰まると、ログを出すノードの制御ループも止まる。** パイプの読み手が止まっている間、100Hzのループが8Hzに落ちた。C版も同じで、ROS 2 のログが標準エラーへ同期して書くため。実機では出力をファイルか journald に流し、周期処理の中では `RCLCPP_*_THROTTLE` を使う。
- 標準出力と標準エラーを閉じて起動しても動く（Fast DDS と Cyclone DDS）。

## 6. RTOS との組み合わせ

マイコン側は FreeRTOS と micro-ROS、PC側は micro-ROS Agent と Rust版のノード、という構成を見た（`stability/rtos/run.sh`）。マイコンは FreeRTOS の POSIX ポートで動かし、シリアル線の代わりに擬似端末をつないで、雑音と断線を中継で作る。micro-ROS Agent は `librcutils` と `librmw` をリンクするので、Agent もRust版の上で動く。

| 状況 | C版 | Rust版 |
|---|---|---|
| 平常時の往復（中央） | 5.8〜9.4 ms | 6.1〜7.8 ms |
| Agent が突然死して起動し直す | 0.3〜1.2 秒で復帰 | 0.3〜1.1 秒 |
| Agent が3秒止まる | 0.8〜3.0 秒 | 0.2 秒 |
| マイコンのリセット | 0.2 秒 | 0.2〜0.8 秒 |
| ケーブルが3秒抜ける | 0.3〜0.5 秒 | 0.2〜2.6 秒 |
| 1000バイトに1つ化ける間の、マイコンの状態の受信（平常は約70〜86 回/s） | 59〜83 回/s | 58〜76 回/s |
| Agent の再起動を5回 | 最悪 3.0〜3.3 秒 | 最悪 4.2〜4.8 秒 |
| マイコンの1kHz制御タスクの最大の遅れ | 3 ms | 2〜3 ms |

2回ずつの値。差は再接続の試行の間隔（1秒前後）による揺れと見ている。どちらの版も落ちず、マイコンのヒープも増えなかった。制御タスクの遅れは、FreeRTOS を Linux のプロセスとして動かしているための値で、本物のマイコンの性能ではない。

マイコン側には「指令が200ms途切れたら止める」監視を入れてある。通信が切れている間、これがモータを止める唯一の仕組みになる。PC側の復帰の速さを当てにしないこと。

PC側の実時間スレッド（`SCHED_FIFO`、1ms周期）からログのレベルの判定だけを行うのは安全（最悪 2〜44µs、C版は 14〜25µs。どちらも1msを超えたことは無い）。**出力までするのは安全でない。** rclcpp のログは全体で1つの mutex を通り、標準エラーへ書くため。C版も同じ。

## 7. 「コア層を速くすれば ROS が速くなる」か

ならない。`bench/transport/run.sh` で、1スレッドで送ってから受けるまでの時間を層ごとに分けた。

| 大きさ | RMW | 全体 | rclcpp | コア層 | RMW の中 |
|---|---|---:|---:|---:|---:|
| 1KB | Fast DDS | 4.3 µs | 1.2 | 0.5（12%） | 2.6（60%） |
| 64KB | Fast DDS | 7.0 µs | 1.7 | 0.5（7%） | 4.8（69%） |
| 1MB | Fast DDS | 196 µs | 52 | 2.8（1%） | 141（72%） |
| 1KB | Cyclone DDS | 2.9 µs | 1.1 | 0.4（15%） | 1.4（48%） |
| 1MB | Cyclone DDS | 765 µs | 390 | 4.4（1%） | 370（48%） |

コア層を0にしても、1KBで1割強、1MBでは1%しか縮まない。効くのは送り方のほう。

| 1MB を送る | 中央 | 欠落 |
|---|---:|---:|
| 別プロセス、Fast DDS の既定 | 7〜15 ms | 500通中 12〜198通 |
| 別プロセス、Cyclone DDS の既定 | 1.4 ms | 0 |
| 別プロセス、Fast DDS で共有メモリを32MBに広げる | 1.0 ms | 0 |
| 同上で、loaned message を使う | 0.57 ms | 0 |
| 同じプロセス、プロセス内通信なし | 0.39 ms | 0 |
| 同じプロセス、プロセス内通信で `unique_ptr` を渡す | 0.06 ms | 0 |

<<TRANSPORT_C>>

- カメラ画像のような大きいメッセージを Fast DDS で別プロセスへ送るなら、共有メモリを広げる。既定の大きさには1MBのメッセージが収まらない。

  ```bash
  export FASTDDS_DEFAULT_PROFILES_FILE=<このリポジトリ>/bench/transport/large_shm.xml
  ```

- 同じプロセスにまとめられるなら、`use_intra_process_comms(true)` と `std::unique_ptr` での送信が最も速く、大きさにほぼよらない。

## 確かめていないこと

- **実機での運転。** 全て仮想マシンとコンテナの中。最初は、公式版へすぐ戻せる状態（`install/setup.bash` を読み込まなければ公式版）で使うこと。
- **数日以上の連続運転。** 実際に続けたのは数時間。増え続けるものは傾きで、桁の一周は時間を進めて見たが、それ以外の「何日かに1度」は見つけられない。
- **PREEMPT_RT カーネル。** `SCHED_FIFO` は通常のカーネルで試した。
- **aarch64。** 型検査が通ることまで。メモリの順序が x86_64 より緩いので、ログの無ロック化のような箇所は、ThreadSanitizer では0でも実機で確かめる価値がある。
- **本物のマイコン。** FreeRTOS の POSIX ポートは、割り込みやスタックの深さを再現しない。

## 公式側に残る限界

Rust版に替えても変わらない。どれもC版で同じように起きる。

- **Fast DDS**：生存確認の期限（既定10秒）を超えて止まったあと、まれに一部の相手と再接続しない報告がある（[eProsima/Fast-DDS#6658](https://github.com/eProsima/Fast-DDS/issues/6658)）。今回の試験では起きなかった。相手の停止を検出したら、プロセスごと起動し直す監視を付けるのが確実。
- **Zenoh**：サービスとアクションを呼ぶ側のメモリが、呼んだ回数に応じて増える（公式版だけで測って、始めの2分間でサービス1回あたり約540バイト、アクション1回あたり約1.2KB。トピック・ログ・パラメータでは増えない）。長く続けたときの増え方は[3節](#3-長時間の運転)。メモリの確保に失敗すると必ず abort する。警告を標準出力へ書くので、`ros2 param dump > file` などの結果に混ざることがある（`RUST_LOG=error` で止まる）。
- **起動の途中の Ctrl-C**：ノードの生成が例外を投げる。捕まえなければ abort で終わる。
- **ros2 CLI**：混んでいると `Node not found` で失敗することがある。スクリプトから使うなら再試行を入れる。
- rclcpp の `TimeSource` と条件変数の競合は [README](../README.md#検証) に書いた。

## 走らせ方

```bash
tools/dev.sh exec stability/startup.sh              # 起動時に落ちるか              約1分
tools/dev.sh exec stability/exception.sh            # C++の例外                     約10秒
tools/dev.sh exec stability/race.sh                 # ログの競合（通常/TSan/ASan）  約1分
tools/dev.sh exec stability/wrap.sh                 # 通し番号の一周                約5秒
tools/dev.sh exec stability/clock.sh                # 時刻の飛び                    約10秒
tools/uptime.sh                                     # 長い稼働時間（root）          約10秒
tools/dev.sh exec stability/restart.sh              # 起動と停止のくり返し          約40秒
tools/dev.sh exec python3 stability/nomem.py core   # 確保の失敗を総当たり
tools/dev.sh exec stability/exhaust.sh              # 動作中のメモリ枯渇            約40秒
tools/faults.sh                                     # 外乱11種                      約3分
tools/dev.sh exec stability/rtos/build.sh           # micro-ROS と FreeRTOS を用意（初回だけ）
tools/dev.sh exec stability/rtos/run.sh             # RTOS との組み合わせ           約70秒
tools/dev.sh exec bench/transport/run.sh            # 遅延の内訳と送り方            約1分

for kind in overflow thread address; do tools/checked_build.sh $kind; done
OVERLAY=target/overlay-overflow/lib tools/conformance.sh rcl
tools/sanitized_tests.sh thread rcl                 # address も同じ

RLR_CONTAINER=rlr-soak MINUTES=180 tools/soak.sh    # 長時間の運転。専用のコンテナで
tools/soak.sh report                                # 途中経過
```

長時間の運転と他の試験を同じコンテナで同時に走らせると、DDS の通信が混ざって結果が意味を失う。`rlr-soak` は次のように作る。

```bash
docker run -d --name rlr-soak --network none --shm-size 1g -v "$PWD:/ws" \
  -v "$HOME/.rustup:/root/.rustup:ro" -v "$HOME/.cargo:/root/.cargo" -w /ws rlr-dev sleep infinity
```
