//! `rcutils/allocator.h`
use core::ffi::c_void;
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::{can_return_with, write_stderr};

unsafe extern "C-unwind" fn default_allocate(size: usize, _state: *mut c_void) -> *mut c_void {
    can_return_with!(null_mut());
    libc::malloc(size)
}

unsafe extern "C-unwind" fn default_deallocate(pointer: *mut c_void, _state: *mut c_void) {
    libc::free(pointer)
}

unsafe extern "C-unwind" fn default_reallocate(
    pointer: *mut c_void,
    size: usize,
    _state: *mut c_void,
) -> *mut c_void {
    can_return_with!(null_mut());
    libc::realloc(pointer, size)
}

unsafe extern "C-unwind" fn default_zero_allocate(
    count: usize,
    size: usize,
    _state: *mut c_void,
) -> *mut c_void {
    can_return_with!(null_mut());
    libc::calloc(count, size)
}

pub const DEFAULT: rcutils_allocator_t = rcutils_allocator_t {
    allocate: Some(default_allocate),
    deallocate: Some(default_deallocate),
    reallocate: Some(default_reallocate),
    zero_allocate: Some(default_zero_allocate),
    state: null_mut(),
};

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_get_zero_initialized_allocator() -> rcutils_allocator_t {
    rcutils_allocator_t::ZERO
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_get_default_allocator() -> rcutils_allocator_t {
    DEFAULT
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_allocator_is_valid(
    allocator: *const rcutils_allocator_t,
) -> bool {
    allocator_is_valid(allocator)
}

/// 失敗したら元の領域を解放してnullを返す `realloc`。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_reallocf(
    pointer: *mut c_void,
    size: usize,
    allocator: *mut rcutils_allocator_t,
) -> *mut c_void {
    if !allocator_is_valid(allocator) {
        write_stderr!(
            c"[rcutils|allocator] rcutils_reallocf(): invalid allocator or allocator function pointers, memory leaked\n"
        );
        return null_mut();
    }
    let new_pointer = (*allocator).realloc(pointer, size);
    if new_pointer.is_null() {
        (*allocator).free(pointer);
    }
    new_pointer
}
