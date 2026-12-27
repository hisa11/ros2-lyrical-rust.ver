# 上流との違い

ここに無い違いはバグとして扱う。「上流」は `tools/upstream.lock` の版。
外から観測できるものは `tools/regress.sh <rcutils | rmw | rcl | rcl_action>` でC版とRust版の挙動を並べて確かめられる。

## 全体
- エラー文の末尾に付く `, at <ファイル>:<行>` と、ログの `{file_name}` `{line_number}`（`/rosout` の `file` と `line`）はRust側の位置になる。`{function_name}` は上流のCの関数名のまま。
- 上流に無いロックを足した箇所がある。`fork` の前後で取り直すので子プロセスには残らないが、次の2つでは上流と違って止まりうる（ロガーのレベルを読んでいる最中の割り込みは、どの関数を呼んでも止まらない。`rcutils_logging_shutdown` だけは最大0.1秒待つ）。どちらも上流のヘッダが保証していない使い方。
  - ロガーのレベルを変えている最中に、同じスレッドへ割り込んだシグナルハンドラの中でも、レベルを変える・ログの設定を初期化する（出力とレベルの判定は何も待たない）。
  - 出力ハンドラの中と外で同じ mutex を取りながら `/rosout` の子ロガーを足し、その途中でメモリ確保に失敗する。
- 上流がnullを検査せずに落ちる箇所の一部で、エラーを返す。
- 読み込み時に、ビルドしたときの ROS 2 と入っている ROS 2 の版（`share/<パッケージ>/package.xml`）を比べる。食い違えば標準エラーに出し、`rcl_init` が `RCL_RET_ERROR` を返す。詳しくは [STABILITY.md](STABILITY.md)。
- 環境フックが `LD_BIND_NOW=1` を設定する。足りないシンボルは、使った瞬間ではなく起動時に見つかる。
- RMW や利用者のコールバックが投げた C++ の例外は、上流と同じくそのまま呼び出し元へ通り抜ける。Rust側のロックと使用中の印は、通り抜けるときに外れる。

## librcutils.so

### 公開しないシンボル
- `gtls_rcutils_*`（5個）。エラー処理の内部TLS変数。ヘッダに宣言がなく、`/opt/ros/lyrical` の全 `.so` に参照元が無い。

### 直したバグ
| 箇所 | 上流 | こちら |
|---|---|---|
| ロガーのレベル表と出力の設定 | 排他なしで読み書きし、並行に `set_logger_level` すると解放済み領域を読む | atomicで公開し、読み手がいる間は古い表を解放しない。読み手は何も待たないので、優先度の低いスレッドがレベルを変えていても、実時間スレッドのログの判定は遅れない |
| 初期化と終了 | 複数スレッドから同時に呼ぶと二重に初期化される | 直列化 |
| 出力書式の未知のエスケープ（`ab\qcd {message}`） | 書式の先頭より前のメモリを読む | `\q` をそのまま出す |
| 出力書式の末尾が未知のエスケープ | 書式全体が捨てられる | 同上 |
| 長い書式のあとに短い書式で再初期化 | 前の書式の残りが後ろに付く | 付かない |
| 範囲外の severity で `rcutils_logging_format_message` | 配列の外を読む | `RCUTILS_RET_ERROR` |
| `rcutils_logging_initialize` の失敗 | アロケータだけ設定されたまま残る | 元のまま |
| `rcutils_char_array_resize` の失敗 | 解放済みのポインタが残り、後の `fini` で二重解放 | 元のバッファを保つ |
| `rcutils_string_map_getn` / `key_existsn` | `n` より長いキーに誤って一致することがある（`"foobar"` の先頭3文字 `foo` でキー `foobar` に当たる） | ちょうど `n` 文字のキーだけに一致 |
| `rcutils_string_map_reserve` で縮小 | 途中に空きがあると後ろの要素が失われる | 前に詰めてから縮める |
| `rcutils_start_process` | 解放関数に `state` ではなく `&state` を渡す。引数配列の確保失敗で漏れる | 修正 |
| 子プロセスの `exec` 失敗 | `exit()` で親の `atexit` と未出力の標準出力まで実行する | `_exit(127)` |
| `rcutils_repl_str` で `from` が空 | 無限ループ | 複製を返す |
| `rcutils_join_path` | 2047バイトで黙って切れる | 切れない |
| `rcutils_cli_get_option` に空の範囲 | 範囲外を読む | null |

### 挙動は同じで中身が違うもの
- `rcutils_hash_map` は1エントリを1回の確保にまとめる（上流は3〜5回）。反復順と容量は同じ。
- `rcutils_calculate_directory_size` は1ファイルにつき `stat` を1回だけ呼ぶ（上流は3回）。
- コンソール出力は改行まで1回の `fwrite` で書く。

## librcl_yaml_param_parser.so

### 直したバグ
| 箇所 | 上流 | こちら |
|---|---|---|
| 既に現れたノードの `ros__parameters` に、キー無しで値を書く（`b: {ros__parameters: 5}`） | 直前に読んだノードの添字で書き込む。そのノードのパラメータが多いと配列の外に書く | `Cannot have a value before ros__parameters` で失敗 |
| 同じパラメータを別の型で上書き | 前の値が解放されない | 解放する（どちらの値が読まれるかは下記のとおり上流と同じ） |

### 挙動は同じで中身が違うもの
- 1ノードのパラメータが16個を超えたら、名前をハッシュで引く。
- 列は容量を倍にしながら伸ばす（上流は1要素ごとに全体を写す）。

### 直していない上流の不具合
結果が利用者から見えるので、上流に合わせている。
- 型の違う上書きは効かない。ファイルに `x: 1` があると `-p x:=1.5` を渡しても `1` のまま。
- `a/b` や `a.b` のように区切り文字を含むキーを入れ子で使うと、次の兄弟キーの名前がずれる（`ns: {sub/node1: ..., node2: ...}` の `node2` が `ns/sub/node2` になる）。
- 同じノードを2回書くと、入れ子のパラメータ（`group: {rate: 1}`）は上書きされず2つ登録される。

## librosidl_runtime_c.so

### 直したバグ
| 箇所 | 上流 | こちら |
|---|---|---|
| 使われない参照型の削除（`rosidl_runtime_c_type_description_utils_prune_referenced_type_descriptions_in_place`。`coerce_to_valid…` なども経由する） | ハッシュ表が指している要素を上書きしながらたどるため、正しい入力でも失敗したり、間違った集合のまま成功を返したりする | 必要な要素を新しい配列へ移す |
| `type_description_is_valid` に内容の違う重複型 | `return false`（=`RCUTILS_RET_OK`）で成功扱い | 元のエラーコードを返す |
| `append_field` / `append_referenced_*` の確保失敗、`capacity > size` の列、自分自身の要素の追加 | 二重解放や範囲外の `fini` | 複製を作り終えてから足す。失敗時は何も変えない |
| 文字列列・メッセージ列の `__Sequence__copy` の途中失敗 | 未初期化の要素を `fini` してプロセスが終了する | 伸ばした領域を0で埋める |
| `copy_init_sequence_from_referenced_type_descriptions_map` の失敗 | `*sequence` が解放済み領域を指す | null |
| `U16String__assignn` / `__resize` に巨大な長さ | バイト数の計算が桁あふれする | false |
| プリミティブ列の `copy` / `are_equal` に `rosidl::Buffer` を持つ列 | 要素の配列として読み、フラグまで写す | 入力がBufferなら `copy` は false。比較は両方が同じBufferを指すときだけ真 |
| `Field` / `IndividualTypeDescription` / `TypeDescription` の `get_type_description_sources` | 自分自身が欠け、末尾に空の要素が付く | 自分自身と参照型を返す |
| `FieldType__init` | `capacity` と `string_capacity` が未初期化 | 0 |
| 静的な型記述 | 最初の呼び出しで組み立てる（排他なし） | コンパイル時に作る定数 |

### 挙動は同じで中身が違うもの
- 型記述の列に要素を足すとき、空きがあれば使う。`capacity` は必ずしも1ずつ増えない。

## librmw.so

### 直したバグ
| 箇所 | 上流 | こちら |
|---|---|---|
| `rmw_validate_namespace_with_size` | 渡した長さを無視して終端まで読む（`"/ok/bad-part"` を長さ3で渡すと不正と判定する） | 渡された長さだけを調べる |
| `rmw_service_endpoint_info_set_gids` で `size` が16未満 | 1件につき必ず16バイト読み、入力の外を読む | `size` バイトだけ読み、残りは0（並びの間隔は同じ16バイト） |
| `rmw_service_endpoint_info_set_gids` / `rmw_topic_endpoint_info_set_gid` / `rmw_service_endpoint_info_set_qos_profiles` に、値やアロケータとしてnull | 落ちる | `RMW_RET_INVALID_ARGUMENT` |
| `rmw_subscription_content_filter_options_set` / `_copy` に自分自身の値を渡す | 解放してから読む | 先に複製する |
| `rmw_message_sequence_fini` / `rmw_message_info_sequence_fini` で、`data` があり `capacity` が0 | `assert` で終了する | 解放する |
| 要素数×要素サイズの桁あふれ（メッセージ列、エンドポイント情報の配列） | 小さく確保して成功を返す。範囲外に書くこともある | `RMW_RET_BAD_ALLOC` |

### 直していない上流の不具合
結果が利用者から見えるので、上流に合わせている。
- 名前が長すぎるときの文に、`'RMW_NAMESPACE_MAX_NAME_LENGTH'` のようなマクロ名がそのまま出る。
- エンドポイント情報の設定関数を2回呼ぶと、前の値が漏れる。

## librmw_implementation.so

### 公開しないシンボル
- C++の型情報（`std::shared_ptr` と `std::mutex` の内部クラス、6個）。必要な `.so` は自分の分を持っている。

### 直したバグ
| 箇所 | 上流 | こちら |
|---|---|---|
| 最初の `rmw_*` を複数のスレッドから同時に呼ぶ | 排他なしで読み込み、まれに異常終了する | atomicで1つに決める |
| RMWを読み込めないときの `rmw_init` | 関数の数だけ読み込みを繰り返し、標準エラーに千行以上の警告を出す | 1回だけ試す。戻り値と最後のエラー文は同じ |
| プロセスの終了時 | RMWの `.so` を `dlclose` する | 読み込んだままにする |

### 挙動は同じで中身が違うもの
- `ament_index_cpp`・`rcpputils`・`libstdc++` に依存しない。

## librcl.so

### 直したバグ
| 箇所 | 上流 | こちら |
|---|---|---|
| `rcl_wait` の重複検査 | エンティティ側の1つの `bool` を毎回 false に戻してから使う。同じguard conditionを2つのwait setで並行に待つと、重複していないのに `added multiple times` で失敗することがある | `rcl_wait` ごとの番号を記録し、一致したときだけ実際に探して確かめる |
| `rcl_wait_set_clear` を挟まずに `rcl_wait` を繰り返す（タイマーあり） | guard conditionの配列の外に書く | 容量で止める |
| `rcl_wait_set_resize` の確保失敗 | 元の配列が漏れる。タイマーの個数だけが残り、次の `rcl_wait` がnullを読む | 解放し、個数も0にする |
| `rcl_wait_set_init` の途中失敗 | 確保済みの配列が漏れる | 解放する |
| 周期が非常に長いタイマー（`INT64_MAX` など）を含む `rcl_wait` | 次の予定時刻が負に回り込んで「最も早い」と判定され、同じ時計の短いタイマーがあっても起きない（20msのタイマーが `timeout` の1秒まで遅れることを確認） | 予定時刻を `INT64_MAX` で止める |
| `rcl_timer_init2` の確保失敗 | 登録していないコールバックを外そうとしてエラーログを出す | 出さない |
| `rcl_timer_set_on_reset_callback` に未初期化のタイマー | nullを読む | `RCL_RET_TIMER_INVALID` |
| ROS時刻の上書きが有効かどうかのフラグ | `/clock` を受けるスレッドと時刻を読むスレッドが排他なしで触る | アトミック |
| サービス観測用パブリッシャの終了失敗 | トピック名が漏れる | 解放する |
| サービス観測の開始・送信の失敗 | エラーを消してから読むので `error not set` になる | 元のエラーを残す |
| `rcl_publisher_event_init` / `rcl_subscription_event_init` に未初期化のエンドポイント | nullを読む | `RCL_RET_INVALID_ARGUMENT` |
| `rcl_log_levels_copy` | 使っている個数だけ確保し、容量はコピー元の値を写す。コピー先に追加するとヒープの外に書く | 容量ぶん確保する |
| `rcl_log_levels_init` に巨大な個数 | 掛け算が桁あふれし、小さな領域を巨大な容量として成功を返す | `RCL_RET_BAD_ALLOC` |
| `rcl_parse_arguments` の配列の縮小（リマップ規則とパラメータファイル） | 独自アロケータの `reallocate` に `state` ではなくアロケータのアドレスを渡す | `state` を渡す |
| `--ros-args` を付けない昔の書き方のリマップを、デバッグログ有効で解析 | 1つ後ろの引数を表示しようとし、末尾では `argv` の外を読む | その引数自身を表示する |
| `rcl_arguments_copy` でパラメータの上書きの複製に失敗 | 成功を返し、上書きが黙って消える | `RCL_RET_BAD_ALLOC` |
| `rcl_expand_topic_name` の置換後の値に `}` がある | `}` を文字列の先頭から探すので、正しい `{node}` まで失敗する | `{` より後ろから探す |
| `rcl_get_secure_root` に空の名前 | 終端の次から読む | 見つからない扱い |
| `rcl_lexer_lookahead2_get_text` に未初期化の値、`argv` の途中にnull | nullを読む | null / `RCL_RET_INVALID_ARGUMENT` |
| `rcl_node_resolve_name` の後始末の失敗 | 結果を書いたあとにエラーを返し、文字列が漏れる | 解放してから返す |
| `rcl_wait_for_publishers` / `_subscribers` など | 1回起きると、待つ対象が wait set から外れたままになる。0.6秒でそろっても期限（3秒など）まで戻らない | 待つたびに入れ直す |
| 同じ関数の期限 | 起きるたびに、待ち始めからの経過を重ねて引くので、指定より早く期限切れになる | 待ち始めからの経過を1回だけ引く |
| `rcl_calculate_type_hash` に不正なUTF-8を含む型 | 計算していないハッシュを返して成功扱い | `RCL_RET_ERROR` |
| `/rosout` のパブリッシャを破棄している途中のログ（名前が `rcl` のノードなど。1スレッドでも起きる） | 解放済みのパブリッシャを使う | 表から外してから破棄する |
| `/rosout` へ出すログの途中で、使用中の印を書くメモリも取れない | 該当する処理が無い | そのログを `/rosout` に出さない。画面とファイルには出る |
| `/rosout` のパブリッシャの破棄に失敗したあとのログ | 同上 | 失敗しても表から外す。戻り値は同じ。RMW が例外を投げた場合は、二重に破棄しないよう、そのパブリッシャのメモリを残す |
| 同じ名前のノード2つのうち、あとから作ったほうを先に終える | 先のノードの `/rosout` パブリッシャが残り続ける | 持ち主のノードと一緒に破棄する |
| 上の状態で先のノードを登録し直してから `rcl_logging_rosout_fini` | 1つ残る | 両方破棄する |
| `rcl_logging_rosout_fini` を呼んでいるスレッドがあるときに、ノードを終える（呼び出し側が全体を排他していない場合） | 二重に破棄して落ちる | そのノードのパブリッシャの破棄が全部終わってから戻る |
| `/rosout` のパブリッシャの登録中に、確保する関数やログの出力から例外が通り抜ける | 捨てられたノードが表に残り、あとで使って落ちる | 表から外す。パブリッシャのメモリは残す |
| 子ロガーを残したままノードを終える | 子ロガーの名前が漏れる | 解放する |
| `rcl_logging_rosout_add_sublogger` の確保失敗 | 解放済みの名前を表に残して成功を返す | `RCL_RET_BAD_ALLOC`。表は元のまま |
| ログの出力と、ノードの終了・子ロガーの増減・`rcl_logging_fini` が並行 | 呼び出し側が全体を排他していないと落ちる | 内部で守る |
| 1つのノードの端点を複数のスレッドで作る・壊す | 型の登録数が狂い、破棄が失敗することがある | 型の一覧をロックで守る |
| `rcl_logging_configure` に初期化していない引数 | nullを読む | `RCL_RET_INVALID_ARGUMENT` |
| `rcl_init` に、enclaveを設定済みのオプション | 複製したenclaveが漏れる | 解放する |
| `rcl_init_options_fini` のあと、`rcl_init_options_init` の途中失敗のあと | `impl` が解放済みの領域を指す | null |
| `ROS_DOMAIN_ID` の読み取り | 前の `errno` の影響を受ける | 先に `errno` を消す |
| `rcl_node_fini` で引数の解放に失敗 | 途中で戻り、半分解放された状態で残る | 最後まで解放してからエラーを返す |
| 発見オプション・型記述の変換・型の登録・動的メッセージ型の途中失敗 | 作りかけの領域が漏れる。型の登録では使用中の型記述まで解放する | 作った分だけ解放する |

### 挙動は同じで中身が違うもの
- `rcl_wait` が戻るときの「呼ぶ時刻になったか」の判定は、同じ時計のタイマーが並んでいるあいだ、時刻を1回だけ取る（上流はタイマーごと）。
- 字句解析は状態遷移表ではなく先頭の文字からの分岐。
- 独自アロケータの `deallocate` にnullを渡さない箇所がある。

### 直していない上流の不具合
結果が利用者から見えるので、上流に合わせている。
- `~a` のような2文字の名前が有効と判定される。
- `rcl_arguments_copy` はログ関係の設定を写さない。
- 自分自身を含む置換（`{"a": "{a}"}`）は終わらない。
- `rcl_logging_configure` は `/rosout` の初期化に失敗しても、そのあとの処理の結果を返す。
- 同じ名前のノードが2つあると、あとから作ったほうのログも先のノードのパブリッシャから出る。
- `rcl_logging_fini` を2つのスレッドから同時に呼ぶのは、上流と同じく守られない。

## librcl_action.so

### 直したバグ
| 箇所 | 上流 | こちら |
|---|---|---|
| `rcl_action_accept_new_goal` の途中の確保失敗 | ゴールの配列が解放済みの領域を指し、次の操作で落ちる | サーバは使い続けられる |
| `rcl_action_expire_goals` で配列の縮小に失敗 | 個数が古いまま残り、`server_fini` で二重解放 | 先に個数を減らす。戻り値は同じ |
| `rcl_action_goal_handle_fini` を2回 | 二重解放 | 2回目は何もしない |
| `rcl_action_update_goal_state` に範囲外のイベント | 表の外を読む | `RCL_RET_ACTION_GOAL_EVENT_INVALID` |
| wait set に入れていないサーバで `rcl_action_server_wait_set_get_entities_ready` | 初期化していない添字で配列の外を読む | 全て false |
| 未初期化のサーバに `rcl_action_server_set_expired_event_callback`、`rcl_action_server_init2` にnullのタイマー | nullを読み書きする | エラーを返す |
| `rcl_action_server_init2` のサーバを終えたあと、利用者がタイマーを動かす | 解放済みの領域を読む | 終えるときにコールバックから外す |
| `result_timeout` が `INT64_MAX` に近く、時刻が戻る | 桁あふれでタイマーの周期が0になる | 上限で止める |
| フィードバックの絞り込みにゴールを足すときの確保失敗 | 成功を返すが、足したゴールのフィードバックが届かない | 絞り込みを外して `RCL_RET_ERROR` |
| フィードバックの絞り込みからゴールを外すときの失敗 | ゴールIDの文字列が漏れる | 解放する |
| `rcl_action_get_goal_service_name` などに長い名前 | 2047バイトで黙って切れ、goal と result が同じ名前になる | 切れない |

### 挙動は同じで中身が違うもの
- 期限切れのゴールは、配列を1回たどって詰める（上流は1件ごとに後ろ全体をずらす）。

### 直していない上流の不具合
結果が利用者から見えるので、上流に合わせている。
- 負の `result_timeout` は、ヘッダでは「期限切れにしない」だが、`rcl_action_server_init` は拒否する。
- `rcl_action_get_goal_status_array` などの出力に使用済みの構造体を渡すと、前の領域が漏れる。

## librcl_lifecycle.so

### 直したバグ
| 箇所 | 上流 | こちら |
|---|---|---|
| 遷移を登録したあとの `rcl_lifecycle_register_state` | 状態の配列が動いても、遷移の `start` / `goal` が前の領域を指し続ける | 新しい領域に付け替える |
| `rcl_lifecycle_register_transition` の途中の確保失敗 | 片方の表にだけ残り、やり直すと重複する | どちらにも載せない |
| `rcl_lifecycle_transition_fini` で `start` と `goal` が同じ | 二重解放 | 1回だけ解放する |
| `rcl_lifecycle_state_machine_fini` のあと、または既定の初期化の失敗のあと | `current_state` が解放済みの領域を指す | null。次の遷移は `Transition is not registered.` |
| `state_machine_init` / `_fini` / `_is_initialized`、`init_default_state_machine`、`rcl_print_state_machine`、ラベルでの検索、`register_transition` にnull | 落ちる | エラーを返す（検索は一致なし） |

### 挙動は同じで中身が違うもの
- 既定の状態と遷移は表から登録する。順序と確保の回数は同じ。

### 直していない上流の不具合
結果が利用者から見えるので、上流に合わせている。
- 初期化済みの機械に `state_machine_init` を再び呼ぶと、エラーを返したうえで、動いていた通知用のパブリッシャも終わらせる。
- 遷移の通知に失敗しても `current_state` は進んだまま。

## librcl_logging_interface.so
違いは無い。
