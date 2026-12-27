//! `rcl_yaml_param_parser`
//!
//! c-headers: rcl_yaml_param_parser/types.h
use core::ffi::c_char;

use crate::rcutils::{rcutils_allocator_t, rcutils_ret_t, rcutils_string_array_t};

/// `rcl_{bool,int64,double,byte}_array_t`。要素型が違うだけなので共通にする。
///
/// c-name: rcl_byte_array_t
#[repr(C)]
pub struct rcl_array<T> {
    pub values: *mut T,
    pub size: usize,
}
pub type rcl_bool_array_t = rcl_array<bool>;
pub type rcl_int64_array_t = rcl_array<i64>;
pub type rcl_double_array_t = rcl_array<f64>;
pub type rcl_byte_array_t = rcl_array<u8>;

/// 読む側は上から順に見て、最初にnullでないものを値とみなす。
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_variant_t {
    pub bool_value: *mut bool,
    pub integer_value: *mut i64,
    pub double_value: *mut f64,
    pub string_value: *mut c_char,
    pub byte_array_value: *mut rcl_byte_array_t,
    pub bool_array_value: *mut rcl_bool_array_t,
    pub integer_array_value: *mut rcl_int64_array_t,
    pub double_array_value: *mut rcl_double_array_t,
    pub string_array_value: *mut rcutils_string_array_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_node_params_t {
    pub parameter_names: *mut *mut c_char,
    pub parameter_values: *mut rcl_variant_t,
    pub num_params: usize,
    pub capacity_params: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_params_t {
    pub node_names: *mut *mut c_char,
    pub params: *mut rcl_node_params_t,
    pub num_nodes: usize,
    pub capacity_nodes: usize,
    pub allocator: rcutils_allocator_t,
}

unsafe extern "C-unwind" {
    pub fn rcl_yaml_node_struct_init(allocator: rcutils_allocator_t) -> *mut rcl_params_t;
    pub fn rcl_yaml_node_struct_init_with_capacity(
        capacity: usize,
        allocator: rcutils_allocator_t,
    ) -> *mut rcl_params_t;
    pub fn rcl_yaml_node_struct_reallocate(
        params_st: *mut rcl_params_t,
        new_capacity: usize,
        allocator: rcutils_allocator_t,
    ) -> rcutils_ret_t;
    pub fn rcl_yaml_node_struct_copy(params_st: *const rcl_params_t) -> *mut rcl_params_t;
    pub fn rcl_yaml_node_struct_fini(params_st: *mut rcl_params_t);
    pub fn rcl_parse_yaml_file(file_path: *const c_char, params_st: *mut rcl_params_t) -> bool;
    pub fn rcl_parse_yaml_value(
        node_name: *const c_char,
        param_name: *const c_char,
        yaml_value: *const c_char,
        params_st: *mut rcl_params_t,
    ) -> bool;
    pub fn rcl_yaml_node_struct_get(
        node_name: *const c_char,
        param_name: *const c_char,
        params_st: *mut rcl_params_t,
    ) -> *mut rcl_variant_t;
    pub fn rcl_yaml_node_struct_print(params_st: *const rcl_params_t);
}
