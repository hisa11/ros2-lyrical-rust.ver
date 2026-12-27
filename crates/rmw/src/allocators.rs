//! `rmw/allocators.h`, `rmw/convert_rcutils_ret_to_rmw_ret.h`, `rmw/sanity_checks.h`, `rmw_event_fini`
use core::ffi::c_void;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{check_arg, check_null_msg, set_error};

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_allocate(size: usize) -> *mut c_void {
    let pointer = rcutils_get_default_allocator().alloc(size);
    if !pointer.is_null() {
        libc::memset(pointer, 0, size);
    }
    pointer
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_free(pointer: *mut c_void) {
    rcutils_get_default_allocator().free(pointer);
}

macro_rules! handle_allocators {
    ($($allocate:ident, $free:ident: $ty:ty;)*) => {$(
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $allocate() -> *mut $ty {
            rmw_allocate(size_of::<$ty>()).cast()
        }
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $free(handle: *mut $ty) {
            rmw_free(handle.cast())
        }
    )*};
}

handle_allocators! {
    rmw_node_allocate, rmw_node_free: rmw_node_t;
    rmw_publisher_allocate, rmw_publisher_free: rmw_publisher_t;
    rmw_subscription_allocate, rmw_subscription_free: rmw_subscription_t;
    rmw_guard_condition_allocate, rmw_guard_condition_free: rmw_guard_condition_t;
    rmw_client_allocate, rmw_client_free: rmw_client_t;
    rmw_service_allocate, rmw_service_free: rmw_service_t;
    rmw_wait_set_allocate, rmw_wait_set_free: rmw_wait_set_t;
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rmw_convert_rcutils_ret_to_rmw_ret(
    rcutils_ret: rcutils_ret_t,
) -> rmw_ret_t {
    match rcutils_ret {
        RCUTILS_RET_OK => RMW_RET_OK,
        RCUTILS_RET_INVALID_ARGUMENT => RMW_RET_INVALID_ARGUMENT,
        RCUTILS_RET_BAD_ALLOC => RMW_RET_BAD_ALLOC,
        _ => RMW_RET_ERROR,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_check_zero_rmw_string_array(
    array: *mut rcutils_string_array_t,
) -> rmw_ret_t {
    check_null_msg!(array, c"array is null", RMW_RET_ERROR);
    if (*array).size != 0 {
        set_error!(c"array size is not zero");
        return RMW_RET_ERROR;
    }
    if !(*array).data.is_null() {
        set_error!(c"array data is not null");
        return RMW_RET_ERROR;
    }
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_event_fini(rmw_event: *mut rmw_event_t) -> rmw_ret_t {
    check_arg!(rmw_event, RMW_RET_INVALID_ARGUMENT);
    *rmw_event = rmw_event_t::ZERO;
    RMW_RET_OK
}
