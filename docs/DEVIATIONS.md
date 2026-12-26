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
