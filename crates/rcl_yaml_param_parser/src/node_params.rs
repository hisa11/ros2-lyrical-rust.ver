//! `impl/node_params.h`
use core::ffi::c_char;
use core::ptr::null_mut;
use ros2_abi::rcl_yaml_param_parser::*;
use ros2_abi::rcutils::*;
use ros2_abi::{check_allocator, check_arg, set_error, set_error_fmt};

use crate::variant::rcl_yaml_variant_fini;

const INIT_NUM_PARAMS_PER_NODE: usize = 128;

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn node_params_init(
    node_params: *mut rcl_node_params_t,
    allocator: rcutils_allocator_t,
) -> rcutils_ret_t {
    node_params_init_with_capacity(node_params, INIT_NUM_PARAMS_PER_NODE, allocator)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn node_params_init_with_capacity(
    node_params: *mut rcl_node_params_t,
    capacity: usize,
    allocator: rcutils_allocator_t,
) -> rcutils_ret_t {
    check_arg!(node_params, RCUTILS_RET_INVALID_ARGUMENT);
    check_allocator!(&allocator, c"invalid allocator", RCUTILS_RET_INVALID_ARGUMENT);
    if capacity == 0 {
        set_error!(c"capacity can't be zero");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let node = &mut *node_params;
    node.parameter_names = allocator.zalloc(capacity, size_of::<*mut c_char>()).cast();
    if node.parameter_names.is_null() {
        set_error!(c"Failed to allocate memory for node parameter names");
        return RCUTILS_RET_BAD_ALLOC;
    }
    node.parameter_values = allocator.zalloc(capacity, size_of::<rcl_variant_t>()).cast();
    if node.parameter_values.is_null() {
        allocator.free(node.parameter_names.cast());
        node.parameter_names = null_mut();
        set_error!(c"Failed to allocate memory for node parameter values");
        return RCUTILS_RET_BAD_ALLOC;
    }
    node.num_params = 0;
    node.capacity_params = capacity;
    RCUTILS_RET_OK
}

/// 配列を伸縮し、増えた分をゼロで埋める。失敗したら元のまま。
pub unsafe fn resize_zeroed<T>(
    values: &mut *mut T,
    old_capacity: usize,
    new_capacity: usize,
    allocator: &rcutils_allocator_t,
) -> bool {
    if !crate::arrays::resize(values, new_capacity, allocator) {
        return false;
    }
    if new_capacity > old_capacity {
        values.add(old_capacity).write_bytes(0, new_capacity - old_capacity);
    }
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn node_params_reallocate(
    node_params: *mut rcl_node_params_t,
    new_capacity: usize,
    allocator: rcutils_allocator_t,
) -> rcutils_ret_t {
    check_arg!(node_params, RCUTILS_RET_INVALID_ARGUMENT);
    check_allocator!(&allocator, c"invalid allocator", RCUTILS_RET_INVALID_ARGUMENT);
    let node = &mut *node_params;
    if new_capacity < node.num_params {
        set_error_fmt!(
            c"new capacity '%zu' must be greater than or equal to '%zu'",
            new_capacity,
            node.num_params
        );
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let old = node.capacity_params;
    // 縮める途中で失敗しても容量が実際より大きく見えないよう、先に小さいほうへ合わせる。
    node.capacity_params = old.min(new_capacity);
    if !resize_zeroed(&mut node.parameter_names, old, new_capacity, &allocator) {
        node.capacity_params = old;
        set_error!(c"Failed to reallocate node parameter names");
        return RCUTILS_RET_BAD_ALLOC;
    }
    if !resize_zeroed(&mut node.parameter_values, old, new_capacity, &allocator) {
        set_error!(c"Failed to reallocate node parameter values");
        return RCUTILS_RET_BAD_ALLOC;
    }
    node.capacity_params = new_capacity;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_yaml_node_params_fini(
    node_params_st: *mut rcl_node_params_t,
    allocator: rcutils_allocator_t,
) {
    let Some(node) = node_params_st.as_mut() else {
        return;
    };
    if !node.parameter_names.is_null() {
        for index in 0..node.num_params {
            allocator.free((*node.parameter_names.add(index)).cast());
        }
        allocator.free(node.parameter_names.cast());
        node.parameter_names = null_mut();
    }
    if !node.parameter_values.is_null() {
        for index in 0..node.num_params {
            rcl_yaml_variant_fini(node.parameter_values.add(index), allocator);
        }
        allocator.free(node.parameter_values.cast());
        node.parameter_values = null_mut();
    }
    node.num_params = 0;
    node.capacity_params = 0;
}
