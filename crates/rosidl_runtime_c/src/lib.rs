//! `librosidl_runtime_c.so` のABI互換実装。
//!
//! 関数の意味・戻り値・エラー文は upstream の `rosidl_runtime_c` に合わせる。意図的に変えた点は
//! `docs/DEVIATIONS.md` に列挙してある。
//!
//! 全ての `extern "C"` 関数の前提は upstream のヘッダと同じで、ポインタ引数は「null、または
//! ヘッダの契約どおり有効な領域を指す」とする。
//!
//! ここで確保した領域はCのコードが同じ関数群や `free` で解放し、逆もある。利用者に見える領域は
//! 必ず `rcutils_get_default_allocator()` で確保・解放する。

#[macro_use]
mod element;
mod handles;
mod primitives;
mod string;
mod type_description;
mod type_description_utils;
mod type_hash;
