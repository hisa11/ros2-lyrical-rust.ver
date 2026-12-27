//! `rcl/logging.h`
//!
//! 出力先は標準出力、`/rosout`、外部のログライブラリの3つ。
//!
//! 上流はこれらの状態を普通のグローバル変数に置き、呼び出し側（rclcpp / rclpy）がログ全体を1つの mutex で
//! 囲むことを前提にしている。ここでは囲まれていなくても壊れないよう、状態をアトミックかロックの中に置き、
//! 外部ライブラリを止めるのは他のスレッドが使い終わってからにする。
use core::ffi::{VaList, c_char, c_int};
use core::ptr::null;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use ros2_abi::interfaces::*;
use ros2_abi::rcl::*;
use ros2_abi::rcutils::*;
use ros2_abi::{check_allocator, check_arg, check_null_msg, set_error};

use crate::util::{LineStorage, Users, autoinit_logging, line_buffer, report_failure};

/// `rcl_logging_multiple_output_handler` が呼ぶ出力先。この順に呼ぶ。
static OUTPUTS: AtomicU8 = AtomicU8::new(0);
const STDOUT: u8 = 1;
const ROSOUT: u8 = 2;
const EXTERNAL: u8 = 4;

// 最後の設定での有効・無効。`OUTPUTS` と違い、`rcl_logging_fini` の後も残る。
static ROSOUT_ENABLED: AtomicBool = AtomicBool::new(false);
static EXTERNAL_ENABLED: AtomicBool = AtomicBool::new(false);

struct External {
    active: bool,
    allocator: rcl_allocator_t,
    users: Users,
}
// SAFETY: allocator の `state` は、どのスレッドから使ってもよいものを渡すのが呼び出し側との契約。
unsafe impl Send for External {}

static LIBRARY: Mutex<External> = Mutex::new(External {
    active: false,
    allocator: rcutils_allocator_t::ZERO,
    users: Users::new(),
});
static LIBRARY_UNUSED: Condvar = Condvar::new();

fn library() -> MutexGuard<'static, External> {
    LIBRARY.lock().unwrap_or_else(PoisonError::into_inner)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_logging_configure_with_output_handler(
    global_args: *const rcl_arguments_t,
    allocator: *const rcl_allocator_t,
    output_handler: rcutils_logging_output_handler_t,
) -> rcl_ret_t {
    check_arg!(global_args, RCL_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    if output_handler.is_none() {
        set_error!(c"output_handler argument is null");
        return RCL_RET_INVALID_ARGUMENT;
    }
    let arguments = (*global_args).r#impl;
    check_null_msg!(arguments, c"global_args->impl argument is null", RCL_RET_INVALID_ARGUMENT);
    autoinit_logging(*allocator);

    let external = !(*arguments).log_ext_lib_disabled;
    ROSOUT_ENABLED.store(!(*arguments).log_rosout_disabled, Ordering::Release);
    EXTERNAL_ENABLED.store(external, Ordering::Release);
    OUTPUTS.store(0, Ordering::Release);

    let levels = &raw const (*arguments).log_levels;
    let mut default_level = -1;
    if (*levels).default_logger_level != RCUTILS_LOG_SEVERITY_UNSET as rcl_log_severity_t {
        default_level = (*levels).default_logger_level as c_int;
        rcutils_logging_set_default_logger_level(default_level);
    }
    for i in 0..(*levels).num_logger_settings {
        let setting = *(*levels).logger_settings.add(i);
        if rcutils_logging_set_logger_level(setting.name, setting.level as c_int) != RCUTILS_RET_OK
        {
            return RCL_RET_ERROR;
        }
    }

    let mut status = RCL_RET_OK;
    if !(*arguments).log_stdout_disabled {
        OUTPUTS.fetch_or(STDOUT, Ordering::AcqRel);
    }
    if ROSOUT_ENABLED.load(Ordering::Acquire) {
        status = rcl_logging_rosout_init(allocator);
        if status == RCL_RET_OK {
            OUTPUTS.fetch_or(ROSOUT, Ordering::AcqRel);
        }
    }
    if external {
        status = rcl_logging_external_initialize(
            (*arguments).external_log_file_name_prefix,
            (*arguments).external_log_config_file,
            *allocator,
        );
        if status == RCL_LOGGING_RET_OK {
            if rcl_logging_external_set_logger_level(null(), default_level) != RCL_LOGGING_RET_OK {
                status = RCL_RET_ERROR;
            }
            let mut library = library();
            library.allocator = *allocator;
            library.active = true;
            drop(library);
            OUTPUTS.fetch_or(EXTERNAL, Ordering::AcqRel);
        }
    }
    rcutils_logging_set_output_handler(output_handler);
    status
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_logging_configure(
    global_args: *const rcl_arguments_t,
    allocator: *const rcl_allocator_t,
) -> rcl_ret_t {
    rcl_logging_configure_with_output_handler(
        global_args,
        allocator,
        Some(ros2_abi::rcl::rcl_logging_multiple_output_handler),
    )
}

/// 以後のログは標準出力だけに出す。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_logging_fini() -> rcl_ret_t {
    rcutils_logging_set_output_handler(Some(rcutils_logging_console_output_handler));
    OUTPUTS.store(STDOUT, Ordering::Release);

    let mut status = RCL_RET_OK;
    if ROSOUT_ENABLED.load(Ordering::Acquire) {
        status = rcl_logging_rosout_fini();
    }
    if status == RCL_RET_OK && EXTERNAL_ENABLED.load(Ordering::Acquire) {
        let mut library = library();
        library.active = false;
        while library.users.used_elsewhere(0) {
            library = LIBRARY_UNUSED.wait(library).unwrap_or_else(PoisonError::into_inner);
        }
        drop(library);
        status = rcl_logging_external_shutdown();
    }
    status
}

#[unsafe(no_mangle)]
pub extern "C" fn rcl_logging_rosout_enabled() -> bool {
    ROSOUT_ENABLED.load(Ordering::Acquire)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_logging_multiple_output_handler(
    location: *const rcutils_log_location_t,
    severity: c_int,
    name: *const c_char,
    timestamp: rcutils_time_point_value_t,
    format: *const c_char,
    args: *mut VaList<'_>,
) {
    // 途中で `rcl_logging_fini` が走っても、`/rosout` と外部ライブラリは自分で終了済みかどうかを調べる。
    let outputs = OUTPUTS.load(Ordering::Acquire);
    if outputs & STDOUT != 0 {
        rcutils_logging_console_output_handler(location, severity, name, timestamp, format, args);
    }
    if outputs & ROSOUT != 0 {
        rcl_logging_rosout_output_handler(location, severity, name, timestamp, format, args);
    }
    if outputs & EXTERNAL != 0 {
        external_output_handler(location, severity, name, timestamp, format, args);
    }
}

/// 生きている間は外部ライブラリが止まらない。
struct InUse {
    allocator: rcl_allocator_t,
}

impl InUse {
    fn start() -> Option<Self> {
        let mut library = library();
        if !library.active {
            return None;
        }
        library.users.enter(0);
        Some(Self { allocator: library.allocator })
    }
}

impl Drop for InUse {
    fn drop(&mut self) {
        library().users.leave(0);
        LIBRARY_UNUSED.notify_all();
    }
}

unsafe fn external_output_handler(
    location: *const rcutils_log_location_t,
    severity: c_int,
    name: *const c_char,
    timestamp: rcutils_time_point_value_t,
    format: *const c_char,
    args: *mut VaList<'_>,
) {
    let Some(library) = InUse::start() else { return };
    let mut message_storage = LineStorage::uninit();
    let mut message = line_buffer(&mut message_storage, library.allocator);
    let mut output_storage = LineStorage::uninit();
    let mut output = line_buffer(&mut output_storage, library.allocator);

    if rcutils_char_array_vsprintf(&mut message, format, (*args).clone()) != RCUTILS_RET_OK {
        report_failure(c"failed to format user log message: ");
    } else if rcutils_logging_format_message(
        location,
        severity,
        name,
        timestamp,
        message.buffer,
        &mut output,
    ) != RCUTILS_RET_OK
    {
        report_failure(c"failed to format log message: ");
    }
    // 整形に失敗しても、そこまでの内容（空文字列のこともある）を1件として渡す。
    let text = if output.buffer.is_null() { c"".as_ptr() } else { output.buffer.cast_const() };
    rcl_logging_external_log(severity, name, text);

    for array in [&mut message, &mut output] {
        if rcutils_char_array_fini(array) != RCUTILS_RET_OK {
            report_failure(c"failed to finalize char array: ");
        }
    }
}
