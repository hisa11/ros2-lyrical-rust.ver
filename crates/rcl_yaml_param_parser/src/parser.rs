//! `rcl_yaml_param_parser/parser.h`
use core::ffi::{c_char, c_int};
use core::ptr::null_mut;
use ros2_abi::rcl_yaml_param_parser::*;
use ros2_abi::rcutils::*;
use ros2_abi::{
    check_allocator, check_arg, check_null_msg, set_error, set_error_fmt, write_stderr,
};

use crate::libyaml::*;
use crate::namespace::namespace_tracker_t;
use crate::node_params::*;
use crate::parse::*;
use crate::variant::rcl_yaml_variant_copy;

const INIT_NUM_NODE_ENTRIES: usize = 128;

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_yaml_node_struct_init(
    allocator: rcutils_allocator_t,
) -> *mut rcl_params_t {
    rcl_yaml_node_struct_init_with_capacity(INIT_NUM_NODE_ENTRIES, allocator)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_yaml_node_struct_init_with_capacity(
    capacity: usize,
    allocator: rcutils_allocator_t,
) -> *mut rcl_params_t {
    check_allocator!(&allocator, c"invalid allocator", null_mut());
    if capacity == 0 {
        set_error!(c"capacity can't be zero");
        return null_mut();
    }
    let params_st = allocator.zalloc(1, size_of::<rcl_params_t>()).cast::<rcl_params_t>();
    check_null_msg!(params_st, c"Failed to allocate memory for parameters", null_mut());
    let node_names = allocator.zalloc(capacity, size_of::<*mut c_char>());
    if node_names.is_null() {
        allocator.free(params_st.cast());
        set_error!(c"Failed to allocate memory for parameter node names");
        return null_mut();
    }
    let params = allocator.zalloc(capacity, size_of::<rcl_node_params_t>());
    if params.is_null() {
        allocator.free(node_names);
        allocator.free(params_st.cast());
        set_error!(c"Failed to allocate memory for parameter values");
        return null_mut();
    }
    params_st.write(rcl_params_t {
        node_names: node_names.cast(),
        params: params.cast(),
        num_nodes: 0,
        capacity_nodes: capacity,
        allocator,
    });
    params_st
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_yaml_node_struct_reallocate(
    params_st: *mut rcl_params_t,
    new_capacity: usize,
    allocator: rcutils_allocator_t,
) -> rcutils_ret_t {
    check_arg!(params_st, RCUTILS_RET_INVALID_ARGUMENT);
    check_allocator!(&allocator, c"invalid allocator", RCUTILS_RET_INVALID_ARGUMENT);
    let params = &mut *params_st;
    if new_capacity < params.num_nodes {
        set_error_fmt!(
            c"new capacity '%zu' must be greater than or equal to '%zu'",
            new_capacity,
            params.num_nodes
        );
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let old = params.capacity_nodes;
    params.capacity_nodes = old.min(new_capacity);
    if !resize_zeroed(&mut params.node_names, old, new_capacity, &allocator) {
        params.capacity_nodes = old;
        set_error!(c"Failed to reallocate memory for parameter node names");
        return RCUTILS_RET_BAD_ALLOC;
    }
    if !resize_zeroed(&mut params.params, old, new_capacity, &allocator) {
        set_error!(c"Failed to reallocate memory for parameter values");
        return RCUTILS_RET_BAD_ALLOC;
    }
    params.capacity_nodes = new_capacity;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_yaml_node_struct_copy(
    params_st: *const rcl_params_t,
) -> *mut rcl_params_t {
    check_arg!(params_st, null_mut());
    let from = &*params_st;
    let out = rcl_yaml_node_struct_init_with_capacity(from.capacity_nodes, from.allocator);
    if out.is_null() {
        write_stderr!(c"Error allocating mem\n");
        return null_mut();
    }
    for index in 0..from.num_nodes {
        if !copy_node(&mut *out, from, index) {
            rcl_yaml_node_struct_fini(out);
            return null_mut();
        }
    }
    out
}

unsafe fn copy_node(out: &mut rcl_params_t, from: &rcl_params_t, node_idx: usize) -> bool {
    let allocator = from.allocator;
    let name = rcutils_strdup(*from.node_names.add(node_idx), allocator);
    if name.is_null() {
        write_stderr!(c"Error allocating mem\n");
        return false;
    }
    *out.node_names.add(node_idx) = name;
    out.num_nodes += 1;

    let node = &*from.params.add(node_idx);
    let out_node = &mut *out.params.add(node_idx);
    let ret = node_params_init_with_capacity(out_node, node.capacity_params, allocator);
    if ret != RCUTILS_RET_OK {
        if ret == RCUTILS_RET_BAD_ALLOC {
            write_stderr!(c"Error allocating mem\n");
        }
        return false;
    }
    for index in 0..node.num_params {
        let name = rcutils_strdup(*node.parameter_names.add(index), allocator);
        if name.is_null() {
            write_stderr!(c"Error allocating mem\n");
            return false;
        }
        *out_node.parameter_names.add(index) = name;
        out_node.num_params += 1;
        let (to, value) = (out_node.parameter_values.add(index), node.parameter_values.add(index));
        if !rcl_yaml_variant_copy(to, value, allocator) {
            return false;
        }
    }
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_yaml_node_struct_fini(params_st: *mut rcl_params_t) {
    let Some(params) = params_st.as_mut() else {
        return;
    };
    let allocator = params.allocator;
    if !params.node_names.is_null() {
        for index in 0..params.num_nodes {
            allocator.free((*params.node_names.add(index)).cast());
        }
        allocator.free(params.node_names.cast());
    }
    if !params.params.is_null() {
        for index in 0..params.num_nodes {
            rcl_yaml_node_params_fini(params.params.add(index), allocator);
        }
        allocator.free(params.params.cast());
    }
    allocator.free(params_st.cast());
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_parse_yaml_file(
    file_path: *const c_char,
    params_st: *mut rcl_params_t,
) -> bool {
    check_null_msg!(file_path, c"YAML file path is NULL", false);
    if params_st.is_null() {
        write_stderr!(c"Pass an initialized parameter structure");
        return false;
    }
    let mut parser = core::mem::MaybeUninit::<yaml_parser_t>::uninit();
    let parser = parser.as_mut_ptr();
    if yaml_parser_initialize(parser) == 0 {
        set_error!(c"Could not initialize the parser");
        return false;
    }
    let yaml_file = libc::fopen(file_path, c"r".as_ptr());
    if yaml_file.is_null() {
        yaml_parser_delete(parser);
        set_error!(c"Error opening YAML file");
        return false;
    }
    yaml_parser_set_input_file(parser, yaml_file);
    let mut ns_tracker = namespace_tracker_t::ZERO;
    let ret = parse_file_events(parser, &mut ns_tracker, params_st);
    libc::fclose(yaml_file);
    yaml_parser_delete(parser);
    let allocator = (*params_st).allocator;
    allocator.free(ns_tracker.node_ns.cast());
    allocator.free(ns_tracker.parameter_ns.cast());
    ret == RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_parse_yaml_value(
    node_name: *const c_char,
    param_name: *const c_char,
    yaml_value: *const c_char,
    params_st: *mut rcl_params_t,
) -> bool {
    check_arg!(node_name, false);
    check_arg!(param_name, false);
    check_arg!(yaml_value, false);
    if *node_name == 0 || *param_name == 0 || *yaml_value == 0 {
        return false;
    }
    if params_st.is_null() {
        write_stderr!(c"Pass an initialized parameter structure");
        return false;
    }
    let (mut node_idx, mut parameter_idx) = (0, 0);
    if find_node(node_name, params_st, &mut node_idx) != RCUTILS_RET_OK
        || find_parameter(node_idx, param_name, params_st, &mut parameter_idx) != RCUTILS_RET_OK
    {
        return false;
    }
    let mut parser = core::mem::MaybeUninit::<yaml_parser_t>::uninit();
    let parser = parser.as_mut_ptr();
    if yaml_parser_initialize(parser) == 0 {
        set_error!(c"Could not initialize the parser");
        return false;
    }
    yaml_parser_set_input_string(parser, yaml_value.cast(), libc::strlen(yaml_value));
    let ret = parse_value_events(parser, node_idx, parameter_idx, params_st);
    yaml_parser_delete(parser);
    ret == RCUTILS_RET_OK
}

/// 無ければ空のパラメータを作って返す（上流と同じ）。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_yaml_node_struct_get(
    node_name: *const c_char,
    param_name: *const c_char,
    params_st: *mut rcl_params_t,
) -> *mut rcl_variant_t {
    check_arg!(node_name, null_mut());
    check_arg!(param_name, null_mut());
    check_arg!(params_st, null_mut());
    let (mut node_idx, mut parameter_idx) = (0, 0);
    if find_node(node_name, params_st, &mut node_idx) != RCUTILS_RET_OK
        || find_parameter(node_idx, param_name, params_st, &mut parameter_idx) != RCUTILS_RET_OK
    {
        return null_mut();
    }
    (*(*params_st).params.add(node_idx)).parameter_values.add(parameter_idx)
}

unsafe fn print_array<T: Copy>(array: &rcl_array<T>, print: unsafe fn(T)) {
    libc::printf(c": ".as_ptr());
    if !array.values.is_null() {
        for index in 0..array.size {
            print(*array.values.add(index));
        }
    }
    libc::printf(c"\n".as_ptr());
}

fn bool_name(value: bool) -> *const c_char {
    if value { c"true" } else { c"false" }.as_ptr()
}

unsafe fn print_value(value: &rcl_variant_t) {
    if let Some(&value) = value.bool_value.as_ref() {
        libc::printf(c": %s\n".as_ptr(), bool_name(value));
    } else if let Some(&value) = value.integer_value.as_ref() {
        libc::printf(c": %ld\n".as_ptr(), value);
    } else if let Some(&value) = value.double_value.as_ref() {
        libc::printf(c": %lf\n".as_ptr(), value);
    } else if !value.string_value.is_null() {
        libc::printf(c": %s\n".as_ptr(), value.string_value);
    } else if let Some(array) = value.byte_array_value.as_ref() {
        print_array(array, |byte| {
            libc::printf(c"0x%02x, ".as_ptr(), c_int::from(byte));
        });
    } else if let Some(array) = value.bool_array_value.as_ref() {
        print_array(array, |value| {
            libc::printf(c"%s, ".as_ptr(), bool_name(value));
        });
    } else if let Some(array) = value.integer_array_value.as_ref() {
        print_array(array, |value| {
            libc::printf(c"%ld, ".as_ptr(), value);
        });
    } else if let Some(array) = value.double_array_value.as_ref() {
        print_array(array, |value| {
            libc::printf(c"%lf, ".as_ptr(), value);
        });
    } else if let Some(array) = value.string_array_value.as_ref() {
        libc::printf(c": ".as_ptr());
        for index in 0..array.size {
            let value = *array.data.add(index);
            if !value.is_null() {
                libc::printf(c"%s, ".as_ptr(), value);
            }
        }
        libc::printf(c"\n".as_ptr());
    }
}

/// 呼び出し側の `printf` と出力順が入れ替わらないよう、libc の標準出力に書く。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_yaml_node_struct_print(params_st: *const rcl_params_t) {
    let Some(params) = params_st.as_ref() else {
        return;
    };
    libc::printf(c"\n Node Name\t\t\t\tParameters\n".as_ptr());
    for node_idx in 0..params.num_nodes {
        let node_name = *params.node_names.add(node_idx);
        if !node_name.is_null() {
            libc::printf(c"%s\n".as_ptr(), node_name);
        }
        let Some(node) = params.params.add(node_idx).as_ref() else {
            continue;
        };
        if node.parameter_names.is_null() || node.parameter_values.is_null() {
            continue;
        }
        for index in 0..node.num_params {
            let name = *node.parameter_names.add(index);
            if !name.is_null() {
                libc::printf(c"%*s".as_ptr(), 50 as c_int, name);
            }
            print_value(&*node.parameter_values.add(index));
        }
    }
}
