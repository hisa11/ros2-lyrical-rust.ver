//! `librcl_logging_interface.so`
//!
//! `rcl_logging_interface.h` が宣言する関数のうち、このライブラリが持つのは上流と同じく1つだけ。
//! 残りの `rcl_logging_external_*` は `rcl_logging_spdlog` などの出力先が定義する。
//!
//! `extern "C"` 関数の前提は上流のヘッダと同じで、ポインタ引数は「null、またはヘッダの契約どおり
//! 有効な領域を指す」とする。

mod logging_dir;
