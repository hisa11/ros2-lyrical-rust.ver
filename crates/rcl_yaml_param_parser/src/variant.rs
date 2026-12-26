//! `impl/yaml_variant.h`
use core::ffi::{CStr, c_char};
use core::ptr::null_mut;
use ros2_abi::rcl_yaml_param_parser::*;
use ros2_abi::rcutils::*;
use ros2_abi::{write_stderr, write_stderr_fmt};

unsafe fn free_value<T>(slot: &mut *mut T, allocator: &rcutils_allocator_t) {
    if !slot.is_null() {
        allocator.free((*slot).cast());
        *slot = null_mut();
    }
}

pub unsafe fn free_array<T>(slot: &mut *mut rcl_array<T>, allocator: &rcutils_allocator_t) {
    if let Some(array) = slot.as_mut() {
        free_value(&mut array.values, allocator);
        free_value(slot, allocator);
    }
}

pub unsafe fn free_string_array(
    slot: &mut *mut rcutils_string_array_t,
    allocator: &rcutils_allocator_t,
) {
    if !slot.is_null() {
        if rcutils_string_array_fini(*slot) != RCUTILS_RET_OK {
            write_stderr!(c"Error deallocating string array");
        }
        free_value(slot, allocator);
    }
}

/// 別の型で上書きされたパラメータは2つ以上の値を持つので、全部見て解放する（上流は先頭だけで漏れる）。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_yaml_variant_fini(
    param_var: *mut rcl_variant_t,
    allocator: rcutils_allocator_t,
) {
    let Some(variant) = param_var.as_mut() else {
        return;
    };
    free_value(&mut variant.bool_value, &allocator);
    free_value(&mut variant.integer_value, &allocator);
    free_value(&mut variant.double_value, &allocator);
    free_value(&mut variant.string_value, &allocator);
    free_array(&mut variant.byte_array_value, &allocator);
    free_array(&mut variant.bool_array_value, &allocator);
    free_array(&mut variant.integer_array_value, &allocator);
    free_array(&mut variant.double_array_value, &allocator);
    free_string_array(&mut variant.string_array_value, &allocator);
}

unsafe fn copy_value<T: Copy>(
    out: &mut *mut T,
    value: *const T,
    type_name: &CStr,
    allocator: &rcutils_allocator_t,
) -> bool {
    *out = allocator.alloc(size_of::<T>()).cast();
    if out.is_null() {
        write_stderr_fmt!(
            c"Error allocating variant mem when copying value of type %s\n",
            type_name.as_ptr()
        );
        return false;
    }
    out.write(*value);
    true
}

unsafe fn copy_array<T: Copy>(
    out: &mut *mut rcl_array<T>,
    array: *const rcl_array<T>,
    array_name: &CStr,
    type_name: &CStr,
    allocator: &rcutils_allocator_t,
) -> bool {
    *out = allocator.alloc(size_of::<rcl_array<T>>()).cast();
    if out.is_null() {
        write_stderr_fmt!(
            c"Error allocating mem for array of type %s\n",
            array_name.as_ptr()
        );
        return false;
    }
    out.write(rcl_array { values: null_mut(), size: 0 });
    let (out, array) = (&mut **out, &*array);
    if array.size != 0 {
        out.values = match array.size.checked_mul(size_of::<T>()) {
            Some(bytes) => allocator.alloc(bytes).cast(),
            None => null_mut(),
        };
        if out.values.is_null() {
            write_stderr_fmt!(
                c"Error allocating mem for array values of type %s\n",
                type_name.as_ptr()
            );
            return false;
        }
        core::ptr::copy_nonoverlapping(array.values, out.values, array.size);
    }
    out.size = array.size;
    true
}

unsafe fn copy_strings(
    out: &mut *mut rcutils_string_array_t,
    array: &rcutils_string_array_t,
    allocator: &rcutils_allocator_t,
) -> bool {
    *out = allocator.alloc(size_of::<rcutils_string_array_t>()).cast();
    if out.is_null() {
        write_stderr!(c"Error allocating mem\n");
        return false;
    }
    out.write(rcutils_string_array_t::ZERO);
    let ret = rcutils_string_array_init(*out, array.size, &array.allocator);
    if ret != RCUTILS_RET_OK {
        if ret == RCUTILS_RET_BAD_ALLOC {
            write_stderr!(c"Error allocating mem for string array\n");
        }
        return false;
    }
    let out = &mut **out;
    for index in 0..array.size {
        let copy = rcutils_strdup(*array.data.add(index), out.allocator);
        *out.data.add(index) = copy;
        if copy.is_null() {
            write_stderr!(c"Error allocating mem for string array values\n");
            return false;
        }
    }
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcl_yaml_variant_copy(
    out_param_var: *mut rcl_variant_t,
    param_var: *const rcl_variant_t,
    allocator: rcutils_allocator_t,
) -> bool {
    if param_var.is_null() || out_param_var.is_null() {
        return false;
    }
    let (out, from, allocator) = (&mut *out_param_var, &*param_var, &allocator);
    if !from.bool_value.is_null() {
        copy_value(&mut out.bool_value, from.bool_value, c"bool", allocator)
    } else if !from.integer_value.is_null() {
        copy_value(&mut out.integer_value, from.integer_value, c"int64_t", allocator)
    } else if !from.double_value.is_null() {
        copy_value(&mut out.double_value, from.double_value, c"double", allocator)
    } else if !from.string_value.is_null() {
        copy_string(&mut out.string_value, from.string_value, allocator)
    } else if !from.byte_array_value.is_null() {
        let (slot, array) = (&mut out.byte_array_value, from.byte_array_value);
        copy_array(slot, array, c"rcl_byte_array_t", c"uint8_t", allocator)
    } else if !from.bool_array_value.is_null() {
        let (slot, array) = (&mut out.bool_array_value, from.bool_array_value);
        copy_array(slot, array, c"rcl_bool_array_t", c"bool", allocator)
    } else if !from.integer_array_value.is_null() {
        let (slot, array) = (&mut out.integer_array_value, from.integer_array_value);
        copy_array(slot, array, c"rcl_int64_array_t", c"int64_t", allocator)
    } else if !from.double_array_value.is_null() {
        let (slot, array) = (&mut out.double_array_value, from.double_array_value);
        copy_array(slot, array, c"rcl_double_array_t", c"double", allocator)
    } else if !from.string_array_value.is_null() {
        copy_strings(&mut out.string_array_value, &*from.string_array_value, allocator)
    } else {
        true
    }
}

unsafe fn copy_string(
    out: &mut *mut c_char,
    value: *const c_char,
    allocator: &rcutils_allocator_t,
) -> bool {
    *out = rcutils_strdup(value, *allocator);
    if out.is_null() {
        write_stderr!(c"Error allocating variant mem when copying string_value\n");
        return false;
    }
    true
}
