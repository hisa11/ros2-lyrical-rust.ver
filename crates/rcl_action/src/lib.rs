//! `librcl_action.so`
//!
//! 1モジュールが上流の `src/rcl_action/*.c` 1ファイルに対応する。モジュールどうしは Rust のパスではなく
//! `ros2_abi::rcl_action` のC宣言を通して呼ぶ（理由は `crates/rcl/src/lib.rs` と同じ）。
//!
//! `extern "C"` 関数の前提は上流のヘッダと同じで、ポインタ引数は「null、またはヘッダの契約どおり
//! 有効な領域を指す」とする。

/// モジュール間でだけ使うシンボルを、動的シンボル表から外す。
#[allow(unused_macros)]
macro_rules! hidden {
    ($($name:ident),+ $(,)?) => {
        core::arch::global_asm!($(concat!(".hidden ", stringify!($name))),+);
    };
}

/// `RCL_SET_ERROR_MSG(rcutils_get_error_string().str)`。今のエラー文に、ここの位置を足して設定し直す。
#[allow(unused_macros)]
macro_rules! forward_error {
    () => {{
        let message = ros2_abi::rcutils::rcutils_get_error_string();
        ros2_abi::rcutils::rcutils_set_error_state(
            message.str.as_ptr(),
            concat!(file!(), "\0").as_ptr().cast(),
            line!() as usize,
        )
    }};
}

/// `RCUTILS_LOG_*_NAMED(ROS_PACKAGE_NAME, ...)`
#[allow(unused_macros)]
macro_rules! log {
    ($severity:ident, $($arg:tt)*) => {
        ros2_abi::log_named!(ros2_abi::rcutils::$severity, c"rcl_action".as_ptr(), $($arg)*)
    };
}
#[allow(unused_macros)]
macro_rules! debug {
    ($($arg:tt)*) => { log!(RCUTILS_LOG_SEVERITY_DEBUG, $($arg)*) };
}

/// 文字列リテラルをつないだ `&'static CStr`
#[allow(unused_macros)]
macro_rules! message {
    ($($part:expr),+ $(,)?) => {
        const {
            match core::ffi::CStr::from_bytes_with_nul(concat!($($part,)+ "\0").as_bytes()) {
                Ok(message) => message,
                Err(_) => panic!(),
            }
        }
    };
}

#[allow(dead_code)]
mod util;

#[cfg(port_action_client)]
mod action_client;
#[cfg(port_action_server)]
mod action_server;
#[cfg(port_goal_handle)]
mod goal_handle;
#[cfg(port_goal_state_machine)]
mod goal_state_machine;
#[cfg(port_graph)]
mod graph;
#[cfg(port_names)]
mod names;
#[cfg(port_types)]
mod types;
