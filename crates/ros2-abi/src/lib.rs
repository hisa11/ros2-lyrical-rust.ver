//! ROS 2 Lyrical の C ABI。型はupstreamのヘッダが正で、`tools/abi_check.sh` がレイアウトを突き合わせる。
//!
//! ここには**状態を置かない**。各cdylibにコピーが入るため、グローバル変数を置くとライブラリごとに
//! 別物になる。エラー状態やログ設定は必ず librcutils.so のC関数を通して触る。
#![no_std]

pub use libc;

pub mod rcutils;
pub mod interfaces;
pub mod rcl;
pub mod rcl_action;
pub mod rcl_impl;
pub mod rcl_lifecycle;
pub mod rcl_yaml_param_parser;
pub mod rmw;
pub mod rosidl;

/// `RCUTILS_SET_ERROR_MSG`
#[macro_export]
macro_rules! set_error {
    ($msg:expr) => {
        $crate::rcutils::rcutils_set_error_state(
            ::core::ffi::CStr::as_ptr($msg),
            concat!(file!(), "\0").as_ptr().cast(),
            line!() as usize,
        )
    };
}

/// `RCUTILS_SET_ERROR_MSG_WITH_FORMAT_STRING`（書式はCのprintf）
#[macro_export]
macro_rules! set_error_fmt {
    ($fmt:expr $(, $arg:expr)* $(,)?) => {{
        let mut output_msg = [0 as ::core::ffi::c_char; $crate::rcutils::RCUTILS_ERROR_MESSAGE_MAX_LENGTH];
        let written = $crate::rcutils::rcutils_snprintf(
            output_msg.as_mut_ptr(), output_msg.len(), ::core::ffi::CStr::as_ptr($fmt) $(, $arg)*);
        if written < 0 {
            $crate::write_stderr!(c"Failed to call snprintf for error message formatting\n");
        } else {
            $crate::rcutils::rcutils_set_error_state(
                output_msg.as_ptr(), concat!(file!(), "\0").as_ptr().cast(), line!() as usize);
        }
    }};
}

/// `RCUTILS_SAFE_FWRITE_TO_STDERR`
#[macro_export]
macro_rules! write_stderr {
    ($msg:expr) => {
        $crate::rcutils::write_stderr_ptr(::core::ffi::CStr::as_ptr($msg))
    };
}

/// `RCUTILS_SAFE_FWRITE_TO_STDERR_WITH_FORMAT_STRING`
#[macro_export]
macro_rules! write_stderr_fmt {
    ($fmt:expr $(, $arg:expr)* $(,)?) => {{
        let mut output_msg = [0 as ::core::ffi::c_char; $crate::rcutils::RCUTILS_ERROR_MESSAGE_MAX_LENGTH];
        let written = $crate::rcutils::rcutils_snprintf(
            output_msg.as_mut_ptr(), output_msg.len(), ::core::ffi::CStr::as_ptr($fmt) $(, $arg)*);
        if written < 0 {
            $crate::write_stderr!(c"Failed to call snprintf for error message formatting\n");
        } else {
            $crate::rcutils::write_stderr_ptr(output_msg.as_ptr());
        }
    }};
}

/// `RCUTILS_CHECK_ARGUMENT_FOR_NULL`。引数名がエラー文に入る。
#[macro_export]
macro_rules! check_arg {
    ($arg:ident, $ret:expr) => {
        if $arg.is_null() {
            $crate::rcutils::rcutils_set_error_state(
                concat!(stringify!($arg), " argument is null\0").as_ptr().cast(),
                concat!(file!(), "\0").as_ptr().cast(),
                line!() as usize,
            );
            return $ret;
        }
    };
}

/// `RCUTILS_CHECK_FOR_NULL_WITH_MSG(value, msg, return ret)`
#[macro_export]
macro_rules! check_null_msg {
    ($value:expr, $msg:expr, $ret:expr) => {
        if $value.is_null() {
            $crate::set_error!($msg);
            return $ret;
        }
    };
}

/// `RCUTILS_CHECK_ALLOCATOR[_WITH_MSG](allocator, msg, return ret)`
#[macro_export]
macro_rules! check_allocator {
    ($allocator:expr, $ret:expr) => {
        if !$crate::rcutils::allocator_is_valid($allocator) {
            return $ret;
        }
    };
    ($allocator:expr, $msg:expr, $ret:expr) => {
        if !$crate::rcutils::allocator_is_valid($allocator) {
            $crate::set_error!($msg);
            return $ret;
        }
    };
}

/// `RCUTILS_CAN_FAIL_WITH`。`fault-injection` を持つクレートでだけ有効になる（配布版は upstream のdebと同じく無効）。
#[macro_export]
macro_rules! can_fail_with {
    ($action:expr) => {
        if cfg!(feature = "fault-injection")
            && $crate::rcutils::_rcutils_fault_injection_maybe_fail() == 0
        {
            $crate::libc::printf(
                c"%s:%d Injecting fault: %s\n".as_ptr(),
                concat!(file!(), "\0").as_ptr(),
                line!() as ::core::ffi::c_int,
                concat!(stringify!($action), "\0").as_ptr(),
            );
            $action
        }
    };
}

/// `RCUTILS_CAN_RETURN_WITH_ERROR_OF`
#[macro_export]
macro_rules! can_return_with {
    ($ret:expr) => {
        $crate::can_fail_with!(return $ret)
    };
}

/// `RCUTILS_CAN_SET_MSG_AND_RETURN_WITH_ERROR_OF`
#[macro_export]
macro_rules! can_set_msg_and_return_with {
    ($ret:expr) => {
        $crate::can_fail_with!({
            $crate::rcutils::rcutils_set_error_state(
                concat!("Injecting ", stringify!($ret), "\0").as_ptr().cast(),
                concat!(file!(), "\0").as_ptr().cast(),
                line!() as usize,
            );
            return $ret;
        })
    };
}

/// `RCUTILS_LOG_ERROR_NAMED` など。`file!()`/`line!()` を位置情報として渡す。
#[macro_export]
macro_rules! log_named {
    ($severity:expr, $name:expr, $fmt:expr $(, $arg:expr)* $(,)?) => {{
        static LOCATION: $crate::rcutils::StaticLogLocation = $crate::rcutils::StaticLogLocation(
            $crate::rcutils::rcutils_log_location_t {
                function_name: concat!(module_path!(), "\0").as_ptr().cast(),
                file_name: concat!(file!(), "\0").as_ptr().cast(),
                line_number: line!() as usize,
            });
        $crate::rcutils::rcutils_log(&LOCATION.0, $severity, $name, ::core::ffi::CStr::as_ptr($fmt) $(, $arg)*)
    }};
}
