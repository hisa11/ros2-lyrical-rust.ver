---
name: rust-abi-port
description: ROS 2 のCライブラリを ABI互換の Rust cdylib に移植・変更するときの規約とチェックリスト。crates/ 以下のRustを書く・直す・レビューする前に読む。
---
# ABI互換移植の規約

置き換え後の `.so` は、無改造の rclcpp / rclpy / ros2cli / RMW から読み込まれる。**ヘッダは upstream が正**で、こちらが合わせる。

## 構造
- 1ライブラリ = 1クレート = 1 cdylib。`[lib] name` を upstream と同じにし、`build.rs` で SONAME を付ける。
- 他のROSライブラリは**動的リンクで呼ぶ**（`ros2-abi` の extern 宣言）。rlibとして取り込むと、エラー状態やログ設定のグローバルが二重になる。C版とRust版がどう混ざっても動くことが条件。
- 外部crateは `libc` のみを既定とする。追加するときは理由を Cargo.toml に書く。

## 境界の書き方
- `#[unsafe(no_mangle)] pub unsafe extern "C-unwind" fn`。Cの関数の宣言と、関数ポインタの型も `"C-unwind"`。unsafe ブロックには `// SAFETY:` か、関数に前提を書く。
- Cから来る enum は整数で受ける。Rustの enum で受けると未知の値でUB。
- ポインタは参照にする前に null を検査する。C側が別名を持てる領域に `&mut` を作らない（`&raw mut` とポインタ演算で扱う）。
- 利用者に見える領域は必ず渡された `rcutils_allocator_t` で確保・解放する。片方だけRustのallocatorにしない。
- upstream がアロケーション失敗を返す経路は同じ戻り値で返す（upstreamテストは失敗するallocatorを注入する）。
- `panic = "unwind"` と `"C-unwind"` は、**C++の例外**のため。RMW（Fast DDS など）はメモリ不足で `std::bad_alloc` を投げ、rclcpp がそれを受ける。間にあるRustの関数を通り抜けるとき、`Drop` が走らないとロックや使用中の印が残り、あとで固まる。
  - 外の関数を呼ぶ間に持つもの（ロック、使用中の印、借りた領域）は、必ず `Drop` で返す型にする。呼び出しのあとに手で戻す書き方はしない。
  - libc に渡す関数（`pthread_atfork` のハンドラ）と `.init_array` の関数だけは `extern "C"` のまま。
  - `stability/exception.sh` で確かめる。
- Rust の `Vec` や `String` は、伸ばせないとプロセスごと abort する。使用中に通る経路では、失敗を返せる所（初期化・登録）で `try_reserve` し、あとは伸ばさない。
- 他のスレッドを待つ処理には、待つ相手が自分自身（割り込んだシグナルハンドラ、戻ってきたコールバック）だったときの出口を付ける。
- Rust自身のパニックは起こさない。`unwrap` や添字アクセスをC入力に対して使わない。`tools/panic_sites.py --check` が、出来上がった `.so` に残るパニックの入口を数える。増えたら消すか、起きない理由を `tools/panic_sites.txt` に書く。
- `thread_local!` は `const` 初期化かつ Drop なしの型だけ。プロセス終了時や dlclose 後にもログが呼ばれる。
- 可変長引数は `args: ...`（Rust 1.99以降）。`va_list*` は `*mut VaList`。

## 挙動
- 戻り値、エラー文字列、NULL時の動作は upstream に合わせる。エラー文中の `file:line` だけは変わってよい。
- upstream のバグを直すのは、呼び出し側から見て安全側に倒れる場合だけ。直したら `docs/DEVIATIONS.md` に1行。
- 速くする変更は、先に `perf-bench` で遅いことを示してから入れる。

## レビュー用チェックリスト
1. 所有権：確保と解放が同じallocatorか。エラー経路で漏れ・二重解放がないか。
2. レイアウト：`repr(C)` の並び・幅・符号がヘッダ通りか（`tools/layout_check.sh` が通るか）。
3. 整数：`size * n` の溢れ、`size_t` → `int` の縮小、`strlen + 1`。
4. 文字列：NUL終端しない `n` 指定、空文字列、非UTF-8。`str` に変換しない。
5. 並行性：グローバルの読み書きに happens-before があるか。コールバックをロック保持中に呼んでいないか。周期処理の中で通る経路（publish、take、wait、ログ）で、優先度の低いスレッドを待つロックを取っていないか。
6. fork / atexit / dlclose：静的破棄の順序に依存していないか。
