//! `rcl/guard_condition.h`
use core::ptr::{null, null_mut};
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{check_allocator, check_arg, check_null_msg, set_error};

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_get_zero_initialized_guard_condition() -> rcl_guard_condition_t {
    rcl_guard_condition_t { context: null_mut(), r#impl: null_mut() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_guard_condition_init(
    guard_condition: *mut rcl_guard_condition_t,
    context: *mut rcl_context_t,
    options: rcl_guard_condition_options_t,
) -> rcl_ret_t {
    rcl_guard_condition_init_from_rmw(guard_condition, null(), context, options)
}

hidden!(rcl_guard_condition_init_from_rmw);

/// `rmw_guard_condition` が null なら作り、そうでなければ借りて使う（破棄は持ち主が行う）。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_guard_condition_init_from_rmw(
    guard_condition: *mut rcl_guard_condition_t,
    rmw_guard_condition: *const rmw_guard_condition_t,
    context: *mut rcl_context_t,
    options: rcl_guard_condition_options_t,
) -> rcl_ret_t {
    let allocator = &options.allocator;
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(guard_condition, RCL_RET_INVALID_ARGUMENT);
    if !(*guard_condition).r#impl.is_null() {
        set_error!(c"guard_condition already initialized, or memory was unintialized");
        return RCL_RET_ALREADY_INIT;
    }
    check_arg!(context, RCL_RET_INVALID_ARGUMENT);
    if !rcl_context_is_valid(context) {
        set_error!(
            c"the given context is not valid, either rcl_init() was not called or rcl_shutdown() was called."
        );
        return RCL_RET_NOT_INIT;
    }
    let implementation: *mut rcl_guard_condition_impl_t =
        allocator.alloc(size_of::<rcl_guard_condition_impl_t>()).cast();
    check_null_msg!(implementation, c"allocating memory failed", RCL_RET_BAD_ALLOC);
    let owned = rmw_guard_condition.is_null();
    let rmw_handle = if owned {
        rmw_create_guard_condition(&raw mut (*(*context).r#impl).rmw_context)
    } else {
        rmw_guard_condition.cast_mut()
    };
    if rmw_handle.is_null() {
        allocator.free(implementation.cast());
        forward_error!();
        return RCL_RET_ERROR;
    }
    implementation.write(rcl_guard_condition_impl_t {
        rmw_handle,
        allocated_rmw_guard_condition: owned,
        options,
        in_use_by_waitset: false,
        wait_mark: WaitMark::default(),
    });
    (*guard_condition).r#impl = implementation;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_guard_condition_fini(
    guard_condition: *mut rcl_guard_condition_t,
) -> rcl_ret_t {
    check_arg!(guard_condition, RCL_RET_INVALID_ARGUMENT);
    let implementation = (*guard_condition).r#impl;
    if implementation.is_null() {
        return RCL_RET_OK;
    }
    let mut result = RCL_RET_OK;
    let allocator = (*implementation).options.allocator;
    let rmw_handle = (*implementation).rmw_handle;
    if !rmw_handle.is_null()
        && (*implementation).allocated_rmw_guard_condition
        && rmw_destroy_guard_condition(rmw_handle) != RMW_RET_OK
    {
        forward_error!();
        result = RCL_RET_ERROR;
    }
    allocator.free(implementation.cast());
    (*guard_condition).r#impl = null_mut();
    result
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_guard_condition_get_default_options()
-> rcl_guard_condition_options_t {
    rcl_guard_condition_options_t { allocator: rcutils_get_default_allocator() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_trigger_guard_condition(
    guard_condition: *mut rcl_guard_condition_t,
) -> rcl_ret_t {
    if rcl_guard_condition_get_options(guard_condition).is_null() {
        return RCL_RET_INVALID_ARGUMENT;
    }
    if rmw_trigger_guard_condition((*(*guard_condition).r#impl).rmw_handle) != RMW_RET_OK {
        forward_error!();
        return RCL_RET_ERROR;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_guard_condition_get_options(
    guard_condition: *const rcl_guard_condition_t,
) -> *const rcl_guard_condition_options_t {
    check_arg!(guard_condition, null());
    let implementation = (*guard_condition).r#impl;
    check_null_msg!(implementation, c"guard condition implementation is invalid", null());
    &raw const (*implementation).options
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_guard_condition_get_rmw_handle(
    guard_condition: *const rcl_guard_condition_t,
) -> *mut rmw_guard_condition_t {
    if rcl_guard_condition_get_options(guard_condition).is_null() {
        return null_mut();
    }
    (*(*guard_condition).r#impl).rmw_handle
}
