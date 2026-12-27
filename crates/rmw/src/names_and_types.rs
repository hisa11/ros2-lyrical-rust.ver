//! `rmw/names_and_types.h`
use core::ptr::{null, null_mut};
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{can_return_with, check_allocator, check_null_msg, log_named, set_error};

use crate::allocators::rmw_convert_rcutils_ret_to_rmw_ret;

/// `RMW_SET_ERROR_MSG(rcutils_get_error_string().str)`
macro_rules! forward_rcutils_error {
    () => {
        let previous = rcutils_get_error_string();
        rcutils_set_error_state(
            previous.str.as_ptr(),
            concat!(file!(), "\0").as_ptr().cast(),
            line!() as usize,
        );
    };
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_names_and_types_check_zero(
    names_and_types: *mut rmw_names_and_types_t,
) -> rmw_ret_t {
    can_return_with!(RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(names_and_types, c"names_and_types is null", RMW_RET_INVALID_ARGUMENT);
    if !(*names_and_types).names.data.is_null() || (*names_and_types).names.size != 0 {
        set_error!(c"names array is not zeroed");
        return RMW_RET_INVALID_ARGUMENT;
    }
    if !(*names_and_types).types.is_null() {
        set_error!(c"types array is not NULL");
        return RMW_RET_INVALID_ARGUMENT;
    }
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_names_and_types_init(
    names_and_types: *mut rmw_names_and_types_t,
    size: usize,
    allocator: *mut rcutils_allocator_t,
) -> rmw_ret_t {
    can_return_with!(RMW_RET_INVALID_ARGUMENT);
    can_return_with!(RMW_RET_BAD_ALLOC);
    check_allocator!(allocator, c"allocator is null", RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(names_and_types, c"names_and_types is null", RMW_RET_INVALID_ARGUMENT);
    let names = &raw mut (*names_and_types).names;
    let ret = rcutils_string_array_init(names, size, allocator);
    if ret != RCUTILS_RET_OK {
        forward_rcutils_error!();
        return rmw_convert_rcutils_ret_to_rmw_ret(ret);
    }
    (*names_and_types).types =
        (*allocator).zalloc(size, size_of::<rcutils_string_array_t>()).cast();
    if (*names_and_types).types.is_null() && size != 0 {
        if rcutils_string_array_fini(names) != RCUTILS_RET_OK {
            log_named!(
                rmw_names_and_types_init,
                RCUTILS_LOG_SEVERITY_ERROR,
                null(),
                c"error while reporting error: %s",
                rcutils_get_error_string().str.as_ptr()
            );
        }
        set_error!(c"failed to allocate memory for types");
        return RMW_RET_BAD_ALLOC;
    }
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_names_and_types_fini(
    names_and_types: *mut rmw_names_and_types_t,
) -> rmw_ret_t {
    check_null_msg!(names_and_types, c"names_and_types is null", RMW_RET_INVALID_ARGUMENT);
    let names = &raw mut (*names_and_types).names;
    let types = (*names_and_types).types;
    if !types.is_null() {
        // types の確保元は持っていないので、同じallocatorで作られた names のものを使う。
        let allocator = (*names).allocator;
        check_allocator!(&allocator, c"allocator is invalid", RMW_RET_INVALID_ARGUMENT);
        for i in 0..(*names).size {
            let ret = rcutils_string_array_fini(types.add(i));
            if ret != RCUTILS_RET_OK {
                forward_rcutils_error!();
                return rmw_convert_rcutils_ret_to_rmw_ret(ret);
            }
        }
        allocator.free(types.cast());
        (*names_and_types).types = null_mut();
    }
    let ret = rcutils_string_array_fini(names);
    if ret != RCUTILS_RET_OK {
        forward_rcutils_error!();
        return rmw_convert_rcutils_ret_to_rmw_ret(ret);
    }
    RMW_RET_OK
}
