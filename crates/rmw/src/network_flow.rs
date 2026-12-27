//! `rmw/network_flow_endpoint.h`, `rmw/network_flow_endpoint_array.h`
use core::ffi::c_char;
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{check_null_msg, set_error};

use crate::util::alloc_array;

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rmw_network_flow_endpoint_get_transport_protocol_string(
    transport_protocol: rmw_transport_protocol_t,
) -> *const c_char {
    match transport_protocol {
        RMW_TRANSPORT_PROTOCOL_UDP => c"UDP",
        RMW_TRANSPORT_PROTOCOL_TCP => c"TCP",
        _ => c"Unknown",
    }
    .as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rmw_network_flow_endpoint_get_internet_protocol_string(
    internet_protocol: rmw_internet_protocol_t,
) -> *const c_char {
    match internet_protocol {
        RMW_INTERNET_PROTOCOL_IPV4 => c"IPv4",
        RMW_INTERNET_PROTOCOL_IPV6 => c"IPv6",
        _ => c"Unknown",
    }
    .as_ptr()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_network_flow_endpoint_set_internet_address(
    network_flow_endpoint: *mut rmw_network_flow_endpoint_t,
    internet_address: *const c_char,
    size: usize,
) -> rmw_ret_t {
    check_null_msg!(
        network_flow_endpoint,
        c"network_flow_endpoint is null",
        RMW_RET_INVALID_ARGUMENT
    );
    check_null_msg!(internet_address, c"internet_address is null", RMW_RET_INVALID_ARGUMENT);
    if size >= RMW_INET_ADDRSTRLEN {
        set_error!(c"size is not less than RMW_INET_ADDRSTRLEN");
        return RMW_RET_INVALID_ARGUMENT;
    }
    // upstreamと同じく `size` ではなくNULまでを写し、入りきらない分は切る。
    let length = libc::strnlen(internet_address, RMW_INET_ADDRSTRLEN - 1);
    let out = (&raw mut (*network_flow_endpoint).internet_address).cast::<c_char>();
    core::ptr::copy(internet_address, out, length);
    *out.add(length) = 0;
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_network_flow_endpoint_array_check_zero(
    network_flow_endpoint_array: *const rmw_network_flow_endpoint_array_t,
) -> rmw_ret_t {
    check_null_msg!(
        network_flow_endpoint_array,
        c"network_flow_endpoint_array is null",
        RMW_RET_INVALID_ARGUMENT
    );
    if (*network_flow_endpoint_array).size != 0
        || !(*network_flow_endpoint_array).network_flow_endpoint.is_null()
        || !(*network_flow_endpoint_array).allocator.is_null()
    {
        set_error!(c"network_flow_endpoint_array is not zeroed");
        return RMW_RET_ERROR;
    }
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_network_flow_endpoint_array_init(
    network_flow_endpoint_array: *mut rmw_network_flow_endpoint_array_t,
    size: usize,
    allocator: *mut rcutils_allocator_t,
) -> rmw_ret_t {
    check_null_msg!(allocator, c"allocator is null", RMW_RET_INVALID_ARGUMENT);
    check_null_msg!(
        network_flow_endpoint_array,
        c"network_flow_endpoint_array is null",
        RMW_RET_INVALID_ARGUMENT
    );
    let endpoints = alloc_array(&*allocator, size);
    (*network_flow_endpoint_array).network_flow_endpoint = endpoints;
    check_null_msg!(
        endpoints,
        c"failed to allocate memory for network_flow_endpoint_array",
        RMW_RET_BAD_ALLOC
    );
    for i in 0..size {
        endpoints.add(i).write(rmw_network_flow_endpoint_t::ZERO);
    }
    (*network_flow_endpoint_array).size = size;
    (*network_flow_endpoint_array).allocator = allocator;
    RMW_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_network_flow_endpoint_array_fini(
    network_flow_endpoint_array: *mut rmw_network_flow_endpoint_array_t,
) -> rmw_ret_t {
    check_null_msg!(
        network_flow_endpoint_array,
        c"network_flow_endpoint_array is null",
        RMW_RET_INVALID_ARGUMENT
    );
    let allocator = (*network_flow_endpoint_array).allocator;
    check_null_msg!(
        allocator,
        c"network_flow_endpoint_array->allocator is null",
        RMW_RET_INVALID_ARGUMENT
    );
    (*allocator).free((*network_flow_endpoint_array).network_flow_endpoint.cast());
    (*network_flow_endpoint_array).network_flow_endpoint = null_mut();
    (*network_flow_endpoint_array).size = 0;
    (*network_flow_endpoint_array).allocator = null_mut();
    RMW_RET_OK
}
