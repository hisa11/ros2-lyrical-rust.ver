//! ロガーごとのログレベルの一覧（`rcl/log_level.h`）
use core::ffi::c_char;
use core::ptr::null_mut;
use ros2_abi::rcl::*;
use ros2_abi::rcutils::*;
use ros2_abi::{check_allocator, check_arg, check_null_msg, set_error};

unsafe fn allocate_settings(
    count: usize,
    allocator: &rcl_allocator_t,
) -> *mut rcl_logger_setting_t {
    // 上流は掛け算の桁あふれを見ておらず、小さい領域を大きい容量として扱ってしまう。
    match count.checked_mul(size_of::<rcl_logger_setting_t>()) {
        Some(size) => allocator.alloc(size).cast(),
        None => null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_get_zero_initialized_log_levels() -> rcl_log_levels_t {
    rcl_log_levels_t {
        default_logger_level: RCUTILS_LOG_SEVERITY_UNSET,
        logger_settings: null_mut(),
        num_logger_settings: 0,
        capacity_logger_settings: 0,
        allocator: rcl_allocator_t::ZERO,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_log_levels_init(
    log_levels: *mut rcl_log_levels_t,
    allocator: *const rcl_allocator_t,
    logger_count: usize,
) -> rcl_ret_t {
    check_arg!(log_levels, RCL_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    if !(*log_levels).logger_settings.is_null() {
        set_error!(c"invalid logger settings");
        return RCL_RET_INVALID_ARGUMENT;
    }
    log_levels.write(rcl_log_levels_t {
        capacity_logger_settings: logger_count,
        allocator: *allocator,
        ..rcl_get_zero_initialized_log_levels()
    });
    if logger_count > 0 {
        let settings = allocate_settings(logger_count, &*allocator);
        check_null_msg!(settings, c"Error allocating memory", RCL_RET_BAD_ALLOC);
        (*log_levels).logger_settings = settings;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_log_levels_copy(
    src: *const rcl_log_levels_t,
    dst: *mut rcl_log_levels_t,
) -> rcl_ret_t {
    check_arg!(src, RCL_RET_INVALID_ARGUMENT);
    check_arg!(dst, RCL_RET_INVALID_ARGUMENT);
    let source = *src;
    let allocator = source.allocator;
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    if !(*dst).logger_settings.is_null() {
        set_error!(c"invalid logger settings");
        return RCL_RET_INVALID_ARGUMENT;
    }

    // 上流は使用数ぶんだけ確保して容量はコピー元の値を写すので、後の追加が領域の外に書く。
    let capacity = source.capacity_logger_settings.max(source.num_logger_settings);
    let settings = allocate_settings(capacity, &allocator);
    check_null_msg!(settings, c"Error allocating memory", RCL_RET_BAD_ALLOC);
    dst.write(rcl_log_levels_t { logger_settings: settings, num_logger_settings: 0, ..source });
    for i in 0..source.num_logger_settings {
        let setting = *source.logger_settings.add(i);
        let name = rcutils_strdup(setting.name, allocator);
        if name.is_null() {
            if rcl_log_levels_fini(dst) != RCL_RET_OK {
                set_error!(c"Error while finalizing log levels due to another error");
            }
            return RCL_RET_BAD_ALLOC;
        }
        settings.add(i).write(rcl_logger_setting_t { name, ..setting });
        (*dst).num_logger_settings = i + 1;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_log_levels_fini(
    log_levels: *mut rcl_log_levels_t,
) -> rcl_ret_t {
    check_arg!(log_levels, RCL_RET_INVALID_ARGUMENT);
    let settings = (*log_levels).logger_settings;
    // ゼロ初期化しただけのものは、アロケータが無くても終了できる。
    if !settings.is_null() {
        let allocator = (*log_levels).allocator;
        check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
        for i in 0..(*log_levels).num_logger_settings {
            allocator.free((*settings.add(i)).name.cast_mut().cast());
        }
        (*log_levels).num_logger_settings = 0;
        allocator.free(settings.cast());
        (*log_levels).logger_settings = null_mut();
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_log_levels_shrink_to_size(
    log_levels: *mut rcl_log_levels_t,
) -> rcl_ret_t {
    check_arg!(log_levels, RCL_RET_INVALID_ARGUMENT);
    let allocator = (*log_levels).allocator;
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    let settings = (*log_levels).logger_settings;
    let count = (*log_levels).num_logger_settings;
    if count == 0 {
        allocator.free(settings.cast());
        (*log_levels).logger_settings = null_mut();
        (*log_levels).capacity_logger_settings = 0;
    } else if count < (*log_levels).capacity_logger_settings {
        let shrunk = allocator.realloc(settings.cast(), size_of::<rcl_logger_setting_t>() * count);
        if shrunk.is_null() {
            return RCL_RET_BAD_ALLOC;
        }
        (*log_levels).logger_settings = shrunk.cast();
        (*log_levels).capacity_logger_settings = count;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_log_levels_add_logger_setting(
    log_levels: *mut rcl_log_levels_t,
    logger_name: *const c_char,
    log_level: rcl_log_severity_t,
) -> rcl_ret_t {
    check_arg!(log_levels, RCL_RET_INVALID_ARGUMENT);
    let settings = (*log_levels).logger_settings;
    check_null_msg!(
        settings,
        c"log_levels->logger_settings argument is null",
        RCL_RET_INVALID_ARGUMENT
    );
    check_arg!(logger_name, RCL_RET_INVALID_ARGUMENT);
    let allocator = (*log_levels).allocator;
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);

    let count = (*log_levels).num_logger_settings;
    for i in 0..count {
        let setting = settings.add(i);
        if libc::strcmp((*setting).name, logger_name) == 0 {
            if (*setting).level != log_level {
                debug!(
                    rcl_log_levels_add_logger_setting,
                    c"Minimum log level of logger [%s] will be replaced from %d to %d",
                    logger_name,
                    (*setting).level,
                    log_level
                );
                (*setting).level = log_level;
            }
            return RCL_RET_OK;
        }
    }

    if count >= (*log_levels).capacity_logger_settings {
        set_error!(c"No capacity to store a logger setting");
        return RCL_RET_ERROR;
    }
    let name = rcutils_strdup(logger_name, allocator);
    check_null_msg!(name, c"failed to copy logger name", RCL_RET_BAD_ALLOC);
    settings.add(count).write(rcl_logger_setting_t { name, level: log_level });
    (*log_levels).num_logger_settings = count + 1;
    RCL_RET_OK
}
