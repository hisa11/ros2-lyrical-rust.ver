//! ノード・publisher・subscriptionの作成時に渡すオプション。
//! `rmw/enclave.h`, `rmw/security_options.h`, `rmw/publisher_options.h`, `rmw/subscription_options.h`,
//! `rmw/subscription_content_filter_options.h`
use core::ffi::{CStr, c_char};
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{check_allocator, check_arg, check_null_msg, set_error, write_stderr};

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rmw_get_default_publisher_options() -> rmw_publisher_options_t {
    rmw_publisher_options_t::default()
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rmw_get_default_subscription_options() -> rmw_subscription_options_t {
    rmw_subscription_options_t::default()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_enclave_options_copy(
    src: *const c_char,
    allocator: *const rcutils_allocator_t,
    dst: *mut *mut c_char,
) -> rmw_ret_t {
    check_arg!(src, RMW_RET_INVALID_ARGUMENT);
    check_arg!(dst, RMW_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, RMW_RET_INVALID_ARGUMENT);
    let new_enclave = rcutils_strdup(src, *allocator);
    check_null_msg!(new_enclave, c"failed to copy enclave options", RMW_RET_BAD_ALLOC);
    *dst = new_enclave;
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_enclave_options_fini(
    enclave_options: *mut c_char,
    allocator: *const rcutils_allocator_t,
) -> rmw_ret_t {
    check_arg!(enclave_options, RMW_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, RMW_RET_INVALID_ARGUMENT);
    (*allocator).free(enclave_options.cast());
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rmw_get_default_security_options() -> rmw_security_options_t {
    rmw_security_options_t {
        enforce_security: RMW_SECURITY_ENFORCEMENT_PERMISSIVE,
        security_root_path: null_mut(),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_security_options_copy(
    src: *const rmw_security_options_t,
    allocator: *const rcutils_allocator_t,
    dst: *mut rmw_security_options_t,
) -> rmw_ret_t {
    check_arg!(src, RMW_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, RMW_RET_INVALID_ARGUMENT);
    check_arg!(dst, RMW_RET_INVALID_ARGUMENT);
    let new_root_path = rcutils_strdup((*src).security_root_path, *allocator);
    if new_root_path.is_null() && !(*src).security_root_path.is_null() {
        set_error!(c"failed to copy security root path");
        return RMW_RET_BAD_ALLOC;
    }
    (*allocator).free((*dst).security_root_path.cast());
    (*dst).security_root_path = new_root_path;
    (*dst).enforce_security = (*src).enforce_security;
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_security_options_set_root_path(
    security_root_path: *const c_char,
    allocator: *const rcutils_allocator_t,
    security_options: *mut rmw_security_options_t,
) -> rmw_ret_t {
    check_arg!(security_root_path, RMW_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, RMW_RET_INVALID_ARGUMENT);
    check_arg!(security_options, RMW_RET_INVALID_ARGUMENT);
    let new_root_path = rcutils_strdup(security_root_path, *allocator);
    check_null_msg!(new_root_path, c"failed to copy security root path", RMW_RET_BAD_ALLOC);
    (*allocator).free((*security_options).security_root_path.cast());
    (*security_options).security_root_path = new_root_path;
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_security_options_fini(
    security_options: *mut rmw_security_options_t,
    allocator: *const rcutils_allocator_t,
) -> rmw_ret_t {
    check_arg!(security_options, RMW_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, RMW_RET_INVALID_ARGUMENT);
    (*allocator).free((*security_options).security_root_path.cast());
    *security_options = rmw_security_options_t::ZERO;
    RMW_RET_OK
}

const FINI_FAILED: &CStr = c"Failed to fini string array.\n";

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_subscription_content_filter_options_init(
    filter_expression: *const c_char,
    expression_parameters_argc: usize,
    expression_parameter_argv: *mut *const c_char,
    allocator: *const rcutils_allocator_t,
    options: *mut rmw_subscription_content_filter_options_t,
) -> rmw_ret_t {
    check_arg!(filter_expression, RMW_RET_INVALID_ARGUMENT);
    if expression_parameters_argc > 0 {
        check_arg!(expression_parameter_argv, RMW_RET_INVALID_ARGUMENT);
    }
    check_allocator!(allocator, RMW_RET_INVALID_ARGUMENT);
    check_arg!(options, RMW_RET_INVALID_ARGUMENT);

    let new_filter_expression = rcutils_strdup(filter_expression, *allocator);
    check_null_msg!(new_filter_expression, c"failed to copy filter expression", RMW_RET_BAD_ALLOC);
    if expression_parameters_argc > 0 {
        let parameters = &raw mut (*options).expression_parameters;
        if rcutils_string_array_init(parameters, expression_parameters_argc, allocator)
            != RCUTILS_RET_OK
        {
            set_error!(c"failed to init string array for expression parameters");
            (*allocator).free(new_filter_expression.cast());
            return RMW_RET_BAD_ALLOC;
        }
        for i in 0..expression_parameters_argc {
            let copy = rcutils_strdup(*expression_parameter_argv.add(i), *allocator);
            *(*parameters).data.add(i) = copy;
            if copy.is_null() {
                set_error!(c"failed to copy expression parameter");
                if rcutils_string_array_fini(parameters) != RCUTILS_RET_OK {
                    write_stderr!(FINI_FAILED);
                }
                (*allocator).free(new_filter_expression.cast());
                return RMW_RET_BAD_ALLOC;
            }
        }
    }
    (*options).filter_expression = new_filter_expression;
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_subscription_content_filter_options_set(
    filter_expression: *const c_char,
    expression_parameters_argc: usize,
    expression_parameter_argv: *mut *const c_char,
    allocator: *const rcutils_allocator_t,
    options: *mut rmw_subscription_content_filter_options_t,
) -> rmw_ret_t {
    check_arg!(options, RMW_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, RMW_RET_INVALID_ARGUMENT);
    // 引数が `options` 自身の文字列を指していても読めるよう、古い値を捨てる前に複製する。
    let mut new_options = rmw_subscription_content_filter_options_t::ZERO;
    let ret = rmw_subscription_content_filter_options_init(
        filter_expression,
        expression_parameters_argc,
        expression_parameter_argv,
        allocator,
        &raw mut new_options,
    );
    // 複製に失敗しても、upstreamと同じく `options` は空にして返す。
    let fini_ret = rmw_subscription_content_filter_options_fini(options, allocator);
    if fini_ret != RMW_RET_OK {
        if ret == RMW_RET_OK {
            let _ = rmw_subscription_content_filter_options_fini(&raw mut new_options, allocator);
        }
        return fini_ret;
    }
    if ret == RMW_RET_OK {
        *options = new_options;
    }
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_subscription_content_filter_options_copy(
    src: *const rmw_subscription_content_filter_options_t,
    allocator: *const rcutils_allocator_t,
    dst: *mut rmw_subscription_content_filter_options_t,
) -> rmw_ret_t {
    check_arg!(src, RMW_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, RMW_RET_INVALID_ARGUMENT);
    check_arg!(dst, RMW_RET_INVALID_ARGUMENT);
    rmw_subscription_content_filter_options_set(
        (*src).filter_expression,
        (*src).expression_parameters.size,
        (*src).expression_parameters.data.cast(),
        allocator,
        dst,
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_subscription_content_filter_options_fini(
    options: *mut rmw_subscription_content_filter_options_t,
    allocator: *const rcutils_allocator_t,
) -> rmw_ret_t {
    check_arg!(options, RMW_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, RMW_RET_INVALID_ARGUMENT);
    if !(*options).filter_expression.is_null() {
        (*allocator).free((*options).filter_expression.cast());
        (*options).filter_expression = null_mut();
    }
    if rcutils_string_array_fini(&raw mut (*options).expression_parameters) != RCUTILS_RET_OK {
        write_stderr!(FINI_FAILED);
        return RMW_RET_ERROR;
    }
    RMW_RET_OK
}
