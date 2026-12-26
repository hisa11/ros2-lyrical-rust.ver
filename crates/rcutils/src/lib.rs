//! `librcutils.so` のABI互換実装。
//!
//! 関数の意味・戻り値・エラー文は upstream の `rcutils` 7.1 に合わせる。意図的に変えた点は
//! `docs/DEVIATIONS.md` に列挙してある。
//!
//! 全ての `extern "C"` 関数の前提は upstream のヘッダと同じで、ポインタ引数は「null、または
//! ヘッダの契約どおり有効な領域を指す」とする。null検査はupstreamが行う箇所に加え、
//! 行わずに落ちていた箇所でも安全側に倒す。

mod allocator;
mod array_list;
mod base64;
mod char_array;
mod env;
mod error;
mod fault;
mod filesystem;
mod hash_map;
mod logging;
mod process;
mod sha256;
mod shared_library;
mod split;
mod string_array;
mod string_map;
mod strings;
mod time;
mod uint8_array;
mod util;
