//! `rcutils/types/array_list.h`
use core::ffi::c_void;
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::{check_allocator, check_arg, set_error};

struct Impl {
    size: usize,
    capacity: usize,
    list: *mut u8,
    data_size: usize,
    allocator: rcutils_allocator_t,
}

macro_rules! validated {
    ($array_list:ident) => {{
        check_arg!($array_list, RCUTILS_RET_INVALID_ARGUMENT);
        let this = (*$array_list).r#impl.cast::<Impl>();
        if this.is_null() {
            set_error!(c"array_list is not initialized");
            return RCUTILS_RET_NOT_INITIALIZED;
        }
        this
    }};
}

macro_rules! check_index {
    ($this:ident, $index:ident) => {
        if (*$this).size <= $index {
            set_error!(c"index is out of bounds of the list");
            return RCUTILS_RET_INVALID_ARGUMENT;
        }
    };
}

unsafe fn slot(this: *const Impl, index: usize) -> *mut u8 {
    (*this).list.add((*this).data_size * index)
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcutils_get_zero_initialized_array_list() -> rcutils_array_list_t {
    rcutils_array_list_t { r#impl: null_mut() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_array_list_init(
    array_list: *mut rcutils_array_list_t,
    initial_capacity: usize,
    data_size: usize,
    allocator: *const rcutils_allocator_t,
) -> rcutils_ret_t {
    check_arg!(array_list, RCUTILS_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, RCUTILS_RET_INVALID_ARGUMENT);
    if !(*array_list).r#impl.is_null() {
        set_error!(c"array_list is already initialized");
        return RCUTILS_RET_INVALID_ARGUMENT;
    } else if initial_capacity < 1 {
        set_error!(c"initial_capacity cannot be less than 1");
        return RCUTILS_RET_INVALID_ARGUMENT;
    } else if data_size < 1 {
        set_error!(c"data_size cannot be less than 1");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let allocator = *allocator;
    let this = allocator.alloc(size_of::<Impl>()).cast::<Impl>();
    if this.is_null() {
        set_error!(c"failed to allocate memory for array list impl");
        return RCUTILS_RET_BAD_ALLOC;
    }
    let list = match initial_capacity.checked_mul(data_size) {
        Some(bytes) => allocator.alloc(bytes).cast::<u8>(),
        None => null_mut(),
    };
    if list.is_null() {
        allocator.free(this.cast());
        set_error!(c"failed to allocate memory for array list data");
        return RCUTILS_RET_BAD_ALLOC;
    }
    this.write(Impl { size: 0, capacity: initial_capacity, list, data_size, allocator });
    (*array_list).r#impl = this.cast();
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_array_list_fini(
    array_list: *mut rcutils_array_list_t,
) -> rcutils_ret_t {
    let this = validated!(array_list);
    let allocator = (*this).allocator;
    allocator.free((*this).list.cast());
    allocator.free(this.cast());
    (*array_list).r#impl = null_mut();
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_array_list_add(
    array_list: *mut rcutils_array_list_t,
    data: *const c_void,
) -> rcutils_ret_t {
    let this = validated!(array_list);
    check_arg!(data, RCUTILS_RET_INVALID_ARGUMENT);
    if (*this).size == (*this).capacity {
        let grown = (*this).capacity.checked_mul(2);
        let Some((capacity, bytes)) =
            grown.and_then(|c| Some((c, c.checked_mul((*this).data_size)?)))
        else {
            return RCUTILS_RET_BAD_ALLOC;
        };
        let list = (*this).allocator.realloc((*this).list.cast(), bytes);
        if list.is_null() {
            return RCUTILS_RET_BAD_ALLOC;
        }
        (*this).list = list.cast();
        (*this).capacity = capacity;
    }
    core::ptr::copy_nonoverlapping(data.cast(), slot(this, (*this).size), (*this).data_size);
    (*this).size += 1;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_array_list_set(
    array_list: *mut rcutils_array_list_t,
    index: usize,
    data: *const c_void,
) -> rcutils_ret_t {
    let this = validated!(array_list);
    check_arg!(data, RCUTILS_RET_INVALID_ARGUMENT);
    check_index!(this, index);
    core::ptr::copy(data.cast(), slot(this, index), (*this).data_size);
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_array_list_remove(
    array_list: *mut rcutils_array_list_t,
    index: usize,
) -> rcutils_ret_t {
    let this = validated!(array_list);
    check_index!(this, index);
    let following = (*this).size - (index + 1);
    core::ptr::copy(slot(this, index + 1), slot(this, index), (*this).data_size * following);
    (*this).size -= 1;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_array_list_get(
    array_list: *const rcutils_array_list_t,
    index: usize,
    data: *mut c_void,
) -> rcutils_ret_t {
    let this = validated!(array_list);
    check_arg!(data, RCUTILS_RET_INVALID_ARGUMENT);
    check_index!(this, index);
    core::ptr::copy(slot(this, index), data.cast(), (*this).data_size);
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcutils_array_list_get_size(
    array_list: *const rcutils_array_list_t,
    size: *mut usize,
) -> rcutils_ret_t {
    let this = validated!(array_list);
    check_arg!(size, RCUTILS_RET_INVALID_ARGUMENT);
    *size = (*this).size;
    RCUTILS_RET_OK
}
