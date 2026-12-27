//! `rcutils/types/uint8_array.h`
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::{check_allocator, check_arg, set_error};

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_get_zero_initialized_uint8_array() -> rcutils_uint8_array_t {
    rcutils_uint8_array_t::ZERO
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_uint8_array_init(
    uint8_array: *mut rcutils_uint8_array_t,
    buffer_capacity: usize,
    allocator: *const rcutils_allocator_t,
) -> rcutils_ret_t {
    check_arg!(uint8_array, RCUTILS_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, RCUTILS_RET_INVALID_ARGUMENT);
    let allocator = *allocator;
    (*uint8_array).buffer_length = 0;
    (*uint8_array).buffer_capacity = buffer_capacity;
    (*uint8_array).allocator = allocator;
    if buffer_capacity > 0 {
        if buffer_capacity == usize::MAX {
            set_error!(c"requested capacity for uint8_array too large");
            (*uint8_array).buffer_capacity = 0;
            return RCUTILS_RET_BAD_ALLOC;
        }
        (*uint8_array).buffer = allocator.alloc(buffer_capacity).cast();
        if (*uint8_array).buffer.is_null() {
            set_error!(c"failed to allocate memory for uint8 array");
            (*uint8_array).buffer_capacity = 0;
            return RCUTILS_RET_BAD_ALLOC;
        }
    }
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_uint8_array_fini(
    uint8_array: *mut rcutils_uint8_array_t,
) -> rcutils_ret_t {
    check_arg!(uint8_array, RCUTILS_RET_INVALID_ARGUMENT);
    let allocator = (*uint8_array).allocator;
    check_allocator!(&allocator, RCUTILS_RET_INVALID_ARGUMENT);
    allocator.free((*uint8_array).buffer.cast());
    (*uint8_array).buffer = null_mut();
    (*uint8_array).buffer_length = 0;
    (*uint8_array).buffer_capacity = 0;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_uint8_array_resize(
    uint8_array: *mut rcutils_uint8_array_t,
    new_size: usize,
) -> rcutils_ret_t {
    check_arg!(uint8_array, RCUTILS_RET_INVALID_ARGUMENT);
    if new_size == 0 {
        set_error!(c"new size of uint8_array has to be greater than zero");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    check_allocator!(&(*uint8_array).allocator, RCUTILS_RET_INVALID_ARGUMENT);
    if new_size == (*uint8_array).buffer_capacity {
        return RCUTILS_RET_OK;
    }
    if new_size == usize::MAX {
        set_error!(c"requested size for uint8_array too large");
        return RCUTILS_RET_BAD_ALLOC;
    }
    // 失敗時は旧バッファを解放して空にする（upstreamと同じ）。
    let mut allocator = (*uint8_array).allocator;
    (*uint8_array).buffer = crate::allocator::rcutils_reallocf(
        (*uint8_array).buffer.cast(),
        new_size,
        &raw mut allocator,
    )
    .cast();
    if (*uint8_array).buffer.is_null() {
        set_error!(c"failed to reallocate memory for uint8 array");
        (*uint8_array).buffer_capacity = 0;
        (*uint8_array).buffer_length = 0;
        return RCUTILS_RET_BAD_ALLOC;
    }
    (*uint8_array).buffer_capacity = new_size;
    (*uint8_array).buffer_length = (*uint8_array).buffer_length.min(new_size);
    RCUTILS_RET_OK
}
