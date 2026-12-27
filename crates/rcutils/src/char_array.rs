//! `rcutils/types/char_array.h`
use core::ffi::{VaList, c_char};
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::{check_allocator, check_arg, check_null_msg, set_error};

use crate::util::vsnprintf;

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_get_zero_initialized_char_array() -> rcutils_char_array_t {
    rcutils_char_array_t::ZERO
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_char_array_init(
    char_array: *mut rcutils_char_array_t,
    buffer_capacity: usize,
    allocator: *const rcutils_allocator_t,
) -> rcutils_ret_t {
    check_arg!(char_array, RCUTILS_RET_ERROR);
    check_allocator!(allocator, c"char array has no valid allocator", RCUTILS_RET_ERROR);
    let allocator = *allocator;
    (*char_array).owns_buffer = true;
    (*char_array).buffer_length = 0;
    (*char_array).buffer_capacity = buffer_capacity;
    (*char_array).allocator = allocator;
    if buffer_capacity > 0 {
        (*char_array).buffer = allocator.alloc(buffer_capacity).cast();
        if (*char_array).buffer.is_null() {
            set_error!(c"failed to allocate memory for char array");
            (*char_array).buffer_capacity = 0;
            return RCUTILS_RET_BAD_ALLOC;
        }
        *(*char_array).buffer = 0;
    }
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_char_array_fini(
    char_array: *mut rcutils_char_array_t,
) -> rcutils_ret_t {
    check_arg!(char_array, RCUTILS_RET_ERROR);
    if (*char_array).owns_buffer {
        let allocator = (*char_array).allocator;
        check_allocator!(&allocator, c"char array has no valid allocator", RCUTILS_RET_ERROR);
        allocator.free((*char_array).buffer.cast());
    }
    (*char_array).buffer = null_mut();
    (*char_array).buffer_length = 0;
    (*char_array).buffer_capacity = 0;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_char_array_resize(
    char_array: *mut rcutils_char_array_t,
    new_size: usize,
) -> rcutils_ret_t {
    check_arg!(char_array, RCUTILS_RET_ERROR);
    if new_size == 0 {
        set_error!(c"new size of char_array has to be greater than zero");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let allocator = (*char_array).allocator;
    check_allocator!(&allocator, c"char array has no valid allocator", RCUTILS_RET_ERROR);
    let old_buffer = (*char_array).buffer;
    let old_size = (*char_array).buffer_capacity;
    let old_length = (*char_array).buffer_length;
    if new_size == old_size {
        return RCUTILS_RET_OK;
    }
    if (*char_array).owns_buffer {
        // upstream は失敗時に旧バッファを解放したままポインタを残し、後のfiniで二重解放になる。
        // こちらは旧バッファを生かしたまま失敗を返す。
        let new_buffer = allocator.realloc(old_buffer.cast(), new_size);
        check_null_msg!(
            new_buffer,
            c"failed to reallocate memory for char array",
            RCUTILS_RET_BAD_ALLOC
        );
        (*char_array).buffer = new_buffer.cast();
    } else {
        let ret = rcutils_char_array_init(char_array, new_size, &allocator);
        if ret != RCUTILS_RET_OK {
            return ret;
        }
        let n = new_size.min(old_size);
        if n > 0 {
            core::ptr::copy_nonoverlapping(old_buffer, (*char_array).buffer, n);
            *(*char_array).buffer.add(n - 1) = 0;
        }
    }
    (*char_array).buffer_capacity = new_size;
    (*char_array).buffer_length = new_size.min(old_length);
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_char_array_expand_as_needed(
    char_array: *mut rcutils_char_array_t,
    new_size: usize,
) -> rcutils_ret_t {
    check_arg!(char_array, RCUTILS_RET_ERROR);
    let capacity = (*char_array).buffer_capacity;
    if new_size <= capacity {
        return RCUTILS_RET_OK;
    }
    rcutils_char_array_resize(char_array, new_size.max(capacity + (capacity >> 1)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_char_array_vsprintf(
    char_array: *mut rcutils_char_array_t,
    format: *const c_char,
    args: VaList<'_>,
) -> rcutils_ret_t {
    let size = vsnprintf((*char_array).buffer, (*char_array).buffer_capacity, format, args.clone());
    if size < 0 {
        set_error!(c"vsprintf on char array failed");
        return RCUTILS_RET_ERROR;
    }
    let new_size = size as usize + 1;
    if new_size > (*char_array).buffer_capacity {
        let ret = rcutils_char_array_expand_as_needed(char_array, new_size);
        if ret != RCUTILS_RET_OK {
            return ret;
        }
        let again =
            vsnprintf((*char_array).buffer, (*char_array).buffer_capacity, format, args.clone());
        if again != size {
            if rcutils_char_array_fini(char_array) == RCUTILS_RET_OK {
                set_error!(c"vsprintf on resized char array failed");
            } else {
                set_error!(c"vsprintf on resized char array failed; clean up failed too");
            }
            return RCUTILS_RET_ERROR;
        }
    }
    (*char_array).buffer_length = new_size;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_char_array_memcpy(
    char_array: *mut rcutils_char_array_t,
    src: *const c_char,
    n: usize,
) -> rcutils_ret_t {
    let ret = rcutils_char_array_expand_as_needed(char_array, n);
    if ret != RCUTILS_RET_OK {
        return ret;
    }
    if n > 0 {
        core::ptr::copy_nonoverlapping(src, (*char_array).buffer, n);
    }
    (*char_array).buffer_length = n;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_char_array_strcpy(
    char_array: *mut rcutils_char_array_t,
    src: *const c_char,
) -> rcutils_ret_t {
    rcutils_char_array_memcpy(char_array, src, libc::strlen(src) + 1)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_char_array_strncat(
    char_array: *mut rcutils_char_array_t,
    src: *const c_char,
    n: usize,
) -> rcutils_ret_t {
    check_arg!(char_array, RCUTILS_RET_ERROR);
    // buffer_length はNUL終端を含む。
    let current = (*char_array).buffer_length.saturating_sub(1);
    let new_length = current.saturating_add(n).saturating_add(1);
    let ret = rcutils_char_array_expand_as_needed(char_array, new_length);
    if ret != RCUTILS_RET_OK {
        return ret;
    }
    core::ptr::copy_nonoverlapping(src, (*char_array).buffer.add(current), n);
    *(*char_array).buffer.add(new_length - 1) = 0;
    (*char_array).buffer_length = new_length;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_char_array_strcat(
    char_array: *mut rcutils_char_array_t,
    src: *const c_char,
) -> rcutils_ret_t {
    rcutils_char_array_strncat(char_array, src, libc::strlen(src))
}

/// Rust側のバイト列を追記する（クレート内用）。
#[inline]
pub unsafe fn append(char_array: *mut rcutils_char_array_t, bytes: &[u8]) -> rcutils_ret_t {
    rcutils_char_array_strncat(char_array, bytes.as_ptr().cast(), bytes.len())
}
