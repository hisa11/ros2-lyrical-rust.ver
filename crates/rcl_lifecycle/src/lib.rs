//! `librcl_lifecycle.so`
//!
//! 1モジュールが上流の `src/*.c` 1ファイルに対応する。
//!
//! `extern "C"` 関数の前提は上流のヘッダと同じで、ポインタ引数は「null、またはヘッダの契約どおり
//! 有効な領域を指す」とする。
//!
//! 状態機械の構造体は rclcpp_lifecycle と rclpy が中を直接読む。配列の並び順も、
//! `transition_map.transitions` と `states[i].valid_transitions` の両方に遷移の写しがあることも、
//! 遷移の `start` / `goal` が `transition_map.states` の要素を指すことも、上流と同じに保つ。

use core::ffi::CStr;

/// `ROS_PACKAGE_NAME`
const LOGGER: &CStr = c"rcl_lifecycle";

/// `RCUTILS_LOG_*_NAMED(ROS_PACKAGE_NAME, ...)`
macro_rules! log {
    ($function:ident, $severity:ident, $($arg:tt)*) => {
        ros2_abi::log_named!($function, ros2_abi::rcutils::$severity, crate::LOGGER.as_ptr(), $($arg)*)
    };
}

mod com_interface;
mod default_state_machine;
mod rcl_lifecycle;
mod transition_map;
