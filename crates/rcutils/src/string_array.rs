//! `rcutils/types/string_array.h`
use core::ffi::{c_char, c_int, c_void};
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::{can_return_with, check_allocator, check_null_msg, set_error};

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_get_zero_initialized_string_array() -> rcutils_string_array_t {
    rcutils_string_array_t::ZERO
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_array_init(
    string_array: *mut rcutils_string_array_t,
    size: usize,
    allocator: *const rcutils_allocator_t,
) -> rcutils_ret_t {
    can_return_with!(RCUTILS_RET_INVALID_ARGUMENT);
    can_return_with!(RCUTILS_RET_BAD_ALLOC);
    check_null_msg!(allocator, c"allocator is null", RCUTILS_RET_INVALID_ARGUMENT);
    check_null_msg!(string_array, c"string_array is null", RCUTILS_RET_INVALID_ARGUMENT);
    let allocator = *allocator;
    (*string_array).size = size;
    (*string_array).data = allocator.zalloc(size, size_of::<*mut c_char>()).cast();
    if (*string_array).data.is_null() && size != 0 {
        set_error!(c"failed to allocate string array");
        (*string_array).size = 0;
        return RCUTILS_RET_BAD_ALLOC;
    }
    (*string_array).allocator = allocator;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_array_fini(
    string_array: *mut rcutils_string_array_t,
) -> rcutils_ret_t {
    can_return_with!(RCUTILS_RET_INVALID_ARGUMENT);
    check_null_msg!(string_array, c"string_array is null", RCUTILS_RET_INVALID_ARGUMENT);
    if (*string_array).data.is_null() {
        return RCUTILS_RET_OK;
    }
    let allocator = (*string_array).allocator;
    check_allocator!(&allocator, c"allocator is invalid", RCUTILS_RET_INVALID_ARGUMENT);
    for i in 0..(*string_array).size {
        allocator.free((*(*string_array).data.add(i)).cast());
    }
    allocator.free((*string_array).data.cast());
    (*string_array).data = null_mut();
    (*string_array).size = 0;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_array_cmp(
    lhs: *const rcutils_string_array_t,
    rhs: *const rcutils_string_array_t,
    res: *mut c_int,
) -> rcutils_ret_t {
    check_null_msg!(lhs, c"lhs string array is null", RCUTILS_RET_INVALID_ARGUMENT);
    check_null_msg!(rhs, c"rhs string array is null", RCUTILS_RET_INVALID_ARGUMENT);
    check_null_msg!(res, c"res argument is null", RCUTILS_RET_INVALID_ARGUMENT);
    let common = (*lhs).size.min((*rhs).size);
    if common > 0 {
        check_null_msg!((*lhs).data, c"lhs->data is null", RCUTILS_RET_INVALID_ARGUMENT);
        check_null_msg!((*rhs).data, c"rhs->data is null", RCUTILS_RET_INVALID_ARGUMENT);
    }
    for i in 0..common {
        let (l, r) = (*(*lhs).data.add(i), *(*rhs).data.add(i));
        check_null_msg!(l, c"lhs array element is null", RCUTILS_RET_ERROR);
        check_null_msg!(r, c"rhs array element is null", RCUTILS_RET_ERROR);
        let order = libc::strcmp(l, r);
        if order != 0 {
            *res = order;
            return RCUTILS_RET_OK;
        }
    }
    *res = (*lhs).size.cmp(&(*rhs).size) as c_int;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_array_resize(
    string_array: *mut rcutils_string_array_t,
    new_size: usize,
) -> rcutils_ret_t {
    check_null_msg!(string_array, c"string_array is null", RCUTILS_RET_INVALID_ARGUMENT);
    let old_size = (*string_array).size;
    if old_size == new_size {
        return RCUTILS_RET_OK;
    }
    let allocator = (*string_array).allocator;
    check_allocator!(&allocator, c"allocator is invalid", RCUTILS_RET_INVALID_ARGUMENT);

    // 縮めるときは、reallocが成功してから解放できるように切り落とす要素を控えておく。
    let mut to_reclaim = rcutils_string_array_t::ZERO;
    if new_size < old_size {
        let removed = old_size - new_size;
        let ret = rcutils_string_array_init(&raw mut to_reclaim, removed, &allocator);
        if ret != RCUTILS_RET_OK {
            return ret;
        }
        core::ptr::copy_nonoverlapping(
            (*string_array).data.add(new_size),
            to_reclaim.data,
            removed,
        );
    }

    let new_data = match new_size.checked_mul(size_of::<*mut c_char>()) {
        Some(bytes) => allocator.realloc((*string_array).data.cast(), bytes).cast::<*mut c_char>(),
        None => null_mut(),
    };
    if new_data.is_null() && new_size != 0 {
        set_error!(c"failed to allocate string array");
        // 元の配列が文字列を持ち続けるので、控えの入れ物だけを捨てる。
        allocator.free(to_reclaim.data.cast());
        return RCUTILS_RET_BAD_ALLOC;
    }
    (*string_array).data = new_data;
    for i in old_size..new_size {
        *new_data.add(i) = null_mut();
    }
    (*string_array).size = new_size;
    rcutils_string_array_fini(&raw mut to_reclaim)
}

/// nullは末尾に並べる。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_string_array_sort_compare(
    lhs: *const c_void,
    rhs: *const c_void,
) -> c_int {
    let left = *lhs.cast::<*const c_char>();
    let right = *rhs.cast::<*const c_char>();
    match (left.is_null(), right.is_null()) {
        (true, true) => 0,
        (true, false) => 1,
        (false, true) => -1,
        (false, false) => libc::strcmp(left, right),
    }
}
