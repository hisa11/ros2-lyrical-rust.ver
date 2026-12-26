# 上流との違い

ここに無い違いはバグとして扱う。「上流」は `tools/upstream.lock` の版。

## 全体
- エラー文の末尾に付く `, at <ファイル>:<行>` はRust側の位置になる。
- 上流がnullを検査せずに落ちる箇所の一部で、エラーを返す。

## librcutils.so

### 公開しないシンボル
- `gtls_rcutils_*`（5個）。エラー処理の内部TLS変数。ヘッダに宣言がなく、`/opt/ros/lyrical` の全 `.so` に参照元が無い。

### 直したバグ
| 箇所 | 上流 | こちら |
|---|---|---|
| ロガーのレベル表 | 排他なしで読み書きし、並行に `set_logger_level` すると解放済み領域を読む | ロックとatomicで保護 |
| 初期化と終了 | 複数スレッドから同時に呼ぶと二重に初期化される | 直列化 |
| 出力書式の未知のエスケープ（`ab\qcd {message}`） | 書式の先頭より前のメモリを読む | `\q` をそのまま出す |
| 出力書式の末尾が未知のエスケープ | 書式全体が捨てられる | 同上 |
| 長い書式のあとに短い書式で再初期化 | 前の書式の残りが後ろに付く | 付かない |
| 範囲外の severity で `rcutils_logging_format_message` | 配列の外を読む | `RCUTILS_RET_ERROR` |
| `rcutils_logging_initialize` の失敗 | アロケータだけ設定されたまま残る | 元のまま |
| `rcutils_char_array_resize` の失敗 | 解放済みのポインタが残り、後の `fini` で二重解放 | 元のバッファを保つ |
| `rcutils_string_array_resize` / `rcutils_hash_map` の拡張失敗 | 一時領域が漏れる | 漏れない |
| `rcutils_string_map_getn` / `key_existsn` | `n` より長いキーに誤って一致することがある（`"foobar"` の先頭3文字 `foo` でキー `foobar` に当たる） | ちょうど `n` 文字のキーだけに一致 |
| `rcutils_string_map_reserve` で縮小 | 途中に空きがあると後ろの要素が失われる | 前に詰めてから縮める |
| `rcutils_start_process` | 解放関数に `state` ではなく `&state` を渡す。引数配列の確保失敗で漏れる | 修正 |
| 子プロセスの `exec` 失敗 | `exit()` で親の `atexit` と未出力の標準出力まで実行する | `_exit(127)` |
| `rcutils_repl_str` で `from` が空 | 無限ループ | 複製を返す |
| `rcutils_format_string_limit` で `limit == 0` | 桁あふれ | null |
| `rcutils_join_path` | 2047バイトで黙って切れる | 切れない |
| `rcutils_get_symbol` | 以前の `dlerror` が残っていると、見つかったシンボルまで失敗になる | 先に消す |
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

### 挙動は同じで中身が違うもの
- `rcl_wait` が戻るときの「呼ぶ時刻になったか」の判定は、同じ時計のタイマーが並んでいるあいだ、時刻を1回だけ取る（上流はタイマーごと）。
- 字句解析は状態遷移表ではなく先頭の文字からの分岐。
- 独自アロケータの `deallocate` にnullを渡さない箇所がある。

### 直していない上流の不具合
結果が利用者から見えるので、上流に合わせている。
- `~a` のような2文字の名前が有効と判定される。
- `rcl_arguments_copy` はログ関係の設定を写さない。
- 自分自身を含む置換（`{"a": "{a}"}`）は終わらない。
