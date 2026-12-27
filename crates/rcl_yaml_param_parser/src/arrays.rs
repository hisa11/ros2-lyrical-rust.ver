//! `impl/add_to_arrays.h` と、解析中の配列の伸長
use core::ffi::c_char;
use ros2_abi::rcl_yaml_param_parser::*;
use ros2_abi::rcutils::*;
use ros2_abi::{check_allocator, check_arg, write_stderr};

/// 要素を `capacity` 個まで伸ばす。失敗したら元のまま。
pub unsafe fn resize<T>(
    values: *mut *mut T,
    capacity: usize,
    allocator: &rcutils_allocator_t,
) -> bool {
    let new = match capacity.checked_mul(size_of::<T>()) {
        Some(bytes) if (*values).is_null() => allocator.alloc(bytes),
        Some(bytes) => allocator.realloc((*values).cast(), bytes),
        None => core::ptr::null_mut(),
    };
    if new.is_null() {
        return false;
    }
    *values = new.cast();
    true
}

/// 成功すると `value` の所有権を受け取る。
unsafe fn append<T: Copy>(
    val_array: *mut rcl_array<T>,
    value: *mut T,
    allocator: &rcutils_allocator_t,
) -> rcutils_ret_t {
    let array = &mut *val_array;
    if array.values.is_null() {
        array.values = value;
        array.size = 1;
        return RCUTILS_RET_OK;
    }
    if !resize(&mut array.values, array.size + 1, allocator) {
        write_stderr!(c"Error allocating mem\n");
        return RCUTILS_RET_BAD_ALLOC;
    }
    array.values.add(array.size).write(*value);
    array.size += 1;
    allocator.free(value.cast());
    RCUTILS_RET_OK
}

macro_rules! add_val_to_arr {
    ($name:ident, $array:ty, $value:ty) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name(
            val_array: *mut $array,
            value: *mut $value,
            allocator: rcutils_allocator_t,
        ) -> rcutils_ret_t {
            check_arg!(val_array, RCUTILS_RET_INVALID_ARGUMENT);
            check_arg!(value, RCUTILS_RET_INVALID_ARGUMENT);
            check_allocator!(&allocator, c"invalid allocator", RCUTILS_RET_INVALID_ARGUMENT);
            append(val_array, value, &allocator)
        }
    };
}
add_val_to_arr!(add_val_to_bool_arr, rcl_bool_array_t, bool);
add_val_to_arr!(add_val_to_int_arr, rcl_int64_array_t, i64);
add_val_to_arr!(add_val_to_double_arr, rcl_double_array_t, f64);

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn add_val_to_string_arr(
    val_array: *mut rcutils_string_array_t,
    value: *mut c_char,
    allocator: rcutils_allocator_t,
) -> rcutils_ret_t {
    check_arg!(val_array, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(value, RCUTILS_RET_INVALID_ARGUMENT);
    check_allocator!(&allocator, c"invalid allocator", RCUTILS_RET_INVALID_ARGUMENT);
    let array = &mut *val_array;
    if array.data.is_null() {
        let ret = rcutils_string_array_init(array, 1, &allocator);
        if ret != RCUTILS_RET_OK {
            return ret;
        }
        *array.data = value;
        return RCUTILS_RET_OK;
    }
    if !resize(&mut array.data, array.size + 1, &allocator) {
        write_stderr!(c"Error allocating mem\n");
        return RCUTILS_RET_BAD_ALLOC;
    }
    array.data.add(array.size).write(value);
    array.size += 1;
    RCUTILS_RET_OK
}
