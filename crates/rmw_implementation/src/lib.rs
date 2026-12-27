//! `librmw_implementation.so` のABI互換実装。
//!
//! 実体のRMW（`librmw_fastrtps_cpp.so` など）を実行時に選んで読み込み、`rmw_*` の呼び出しを転送する。
//! 関数の意味・戻り値・エラー文は upstream の `rmw_implementation` 3.1 に合わせる。意図的に変えた点は
//! `docs/DEVIATIONS.md` に列挙してある。
//!
//! 引数には触れずそのまま渡すので、ポインタの前提は転送先のRMWが決める。

mod ament_index;
mod interface;
mod library;
#[cfg(all(feature = "fault-injection", target_arch = "x86_64"))]
mod test_hooks;
