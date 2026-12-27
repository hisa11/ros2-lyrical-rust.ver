//! `rcl/init_options.h`
use core::ptr::{null, null_mut};
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{
    can_set_msg_and_return_with, check_allocator, check_arg, check_null_msg, set_error,
};

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_get_zero_initialized_init_options() -> rcl_init_options_t {
    rcl_init_options_t { r#impl: null_mut() }
}

unsafe fn allocate_impl(
    init_options: *mut rcl_init_options_t,
    allocator: rcl_allocator_t,
) -> rcl_ret_t {
    let implementation: *mut rcl_init_options_impl_t =
        allocator.alloc(size_of::<rcl_init_options_impl_t>()).cast();
    check_null_msg!(
        implementation,
        c"failed to allocate memory for init options impl",
        RCL_RET_BAD_ALLOC
    );
    implementation.write(rcl_init_options_impl_t {
        allocator,
        rmw_init_options: rmw_get_zero_initialized_init_options(),
    });
    (*init_options).r#impl = implementation;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_init_options_init(
    init_options: *mut rcl_init_options_t,
    allocator: rcl_allocator_t,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_set_msg_and_return_with!(RCL_RET_ALREADY_INIT);
    can_set_msg_and_return_with!(RCL_RET_BAD_ALLOC);
    can_set_msg_and_return_with!(RCL_RET_ERROR);
    check_arg!(init_options, RCL_RET_INVALID_ARGUMENT);
    if !(*init_options).r#impl.is_null() {
        set_error!(c"given init_options (rcl_init_options_t) is already initialized");
        return RCL_RET_ALREADY_INIT;
    }
    check_allocator!(&allocator, RCL_RET_INVALID_ARGUMENT);

    let ret = allocate_impl(init_options, allocator);
    if ret != RCL_RET_OK {
        return ret;
    }
    let rmw_options = &raw mut (*(*init_options).r#impl).rmw_init_options;
    let rmw_ret = rmw_init_options_init(rmw_options, allocator);
    if rmw_ret != RMW_RET_OK {
        allocator.free((*init_options).r#impl.cast());
        // 解放済みの領域を指したままにすると、呼び出し側の `rcl_init_options_fini` が二重に解放する。
        (*init_options).r#impl = null_mut();
        forward_error!();
        return rcl_convert_rmw_ret_to_rcl_ret(rmw_ret);
    }
    // RMW の既定は LOCALHOST。利用者が指定したかどうかを `rcl_init` で見分けるために未設定へ戻す。
    (*rmw_options).discovery_options.automatic_discovery_range =
        RMW_AUTOMATIC_DISCOVERY_RANGE_NOT_SET;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_init_options_copy(
    src: *const rcl_init_options_t,
    dst: *mut rcl_init_options_t,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_set_msg_and_return_with!(RCL_RET_ALREADY_INIT);
    can_set_msg_and_return_with!(RCL_RET_BAD_ALLOC);
    can_set_msg_and_return_with!(RCL_RET_ERROR);
    check_arg!(src, RCL_RET_INVALID_ARGUMENT);
    check_null_msg!((*src).r#impl, c"src->impl argument is null", RCL_RET_INVALID_ARGUMENT);
    let allocator = (*(*src).r#impl).allocator;
    check_allocator!(&allocator, RCL_RET_INVALID_ARGUMENT);
    check_arg!(dst, RCL_RET_INVALID_ARGUMENT);
    if !(*dst).r#impl.is_null() {
        set_error!(c"given dst (rcl_init_options_t) is already initialized");
        return RCL_RET_ALREADY_INIT;
    }

    let ret = allocate_impl(dst, allocator);
    if ret != RCL_RET_OK {
        return ret;
    }
    let rmw_ret = rmw_init_options_copy(
        &raw const (*(*src).r#impl).rmw_init_options,
        &raw mut (*(*dst).r#impl).rmw_init_options,
    );
    if rmw_ret != RMW_RET_OK {
        let error = rcutils_get_error_string();
        rcutils_reset_error();
        let ret = rcl_init_options_fini(dst);
        if ret != RCL_RET_OK {
            log!(rcl_init_options_copy,
                RCUTILS_LOG_SEVERITY_ERROR,
                c"failed to finalize dst rcl_init_options while handling failure to copy rmw_init_options, original ret '%d' and error: %s",
                rmw_ret,
                error.str.as_ptr(),
            );
            return ret;
        }
        set_error!(core::ffi::CStr::from_ptr(error.str.as_ptr()));
        return rcl_convert_rmw_ret_to_rcl_ret(rmw_ret);
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_init_options_fini(
    init_options: *mut rcl_init_options_t,
) -> rcl_ret_t {
    check_arg!(init_options, RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(
        (*init_options).r#impl,
        c"init_options->impl argument is null",
        RCL_RET_INVALID_ARGUMENT
    );
    let implementation = (*init_options).r#impl;
    let allocator = (*implementation).allocator;
    check_allocator!(&allocator, RCL_RET_INVALID_ARGUMENT);
    let rmw_ret = rmw_init_options_fini(&raw mut (*implementation).rmw_init_options);
    if rmw_ret != RMW_RET_OK {
        forward_error!();
        return rcl_convert_rmw_ret_to_rcl_ret(rmw_ret);
    }
    allocator.free(implementation.cast());
    (*init_options).r#impl = null_mut();
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_init_options_get_domain_id(
    init_options: *const rcl_init_options_t,
    domain_id: *mut usize,
) -> rcl_ret_t {
    check_arg!(init_options, RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(
        (*init_options).r#impl,
        c"init_options->impl argument is null",
        RCL_RET_INVALID_ARGUMENT
    );
    check_arg!(domain_id, RCL_RET_INVALID_ARGUMENT);
    *domain_id = (*(*init_options).r#impl).rmw_init_options.domain_id;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_init_options_set_domain_id(
    init_options: *mut rcl_init_options_t,
    domain_id: usize,
) -> rcl_ret_t {
    check_arg!(init_options, RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(
        (*init_options).r#impl,
        c"init_options->impl argument is null",
        RCL_RET_INVALID_ARGUMENT
    );
    (*(*init_options).r#impl).rmw_init_options.domain_id = domain_id;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_init_options_get_rmw_init_options(
    init_options: *mut rcl_init_options_t,
) -> *mut rmw_init_options_t {
    check_arg!(init_options, null_mut());
    check_null_msg!((*init_options).r#impl, c"init_options->impl argument is null", null_mut());
    &raw mut (*(*init_options).r#impl).rmw_init_options
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_init_options_get_allocator(
    init_options: *const rcl_init_options_t,
) -> *const rcl_allocator_t {
    check_arg!(init_options, null());
    check_null_msg!((*init_options).r#impl, c"init_options->impl argument is null", null());
    &raw const (*(*init_options).r#impl).allocator
}
