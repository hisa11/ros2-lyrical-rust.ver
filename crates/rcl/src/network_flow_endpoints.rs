//! `rcl/network_flow_endpoints.h`
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{check_allocator, check_arg, set_error_fmt};

unsafe fn get(
    allocator: *mut rcutils_allocator_t,
    network_flow_endpoint_array: *mut rcl_network_flow_endpoint_array_t,
    get_from_rmw: impl FnOnce() -> rmw_ret_t,
) -> rcl_ret_t {
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(network_flow_endpoint_array, RCL_RET_INVALID_ARGUMENT);
    let ret = rmw_network_flow_endpoint_array_check_zero(network_flow_endpoint_array);
    if ret != RMW_RET_OK {
        let message = rcutils_get_error_string();
        rcutils_reset_error();
        set_error_fmt!(
            c"rcl_network_flow_endpoint_array_t must be zero initialized: %s,\nUse rcl_get_zero_initialized_network_flow_endpoint_array",
            message.str.as_ptr()
        );
        return rcl_convert_rmw_ret_to_rcl_ret(ret);
    }
    let ret = get_from_rmw();
    if ret != RMW_RET_OK {
        let message = rcutils_get_error_string();
        rcutils_reset_error();
        ros2_abi::set_error!(core::ffi::CStr::from_ptr(message.str.as_ptr()));
    }
    rcl_convert_rmw_ret_to_rcl_ret(ret)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_get_network_flow_endpoints(
    publisher: *const rcl_publisher_t,
    allocator: *mut rcutils_allocator_t,
    network_flow_endpoint_array: *mut rcl_network_flow_endpoint_array_t,
) -> rcl_ret_t {
    if !rcl_publisher_is_valid(publisher) {
        return RCL_RET_INVALID_ARGUMENT;
    }
    get(allocator, network_flow_endpoint_array, || {
        rmw_publisher_get_network_flow_endpoints(
            rcl_publisher_get_rmw_handle(publisher),
            allocator,
            network_flow_endpoint_array,
        )
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_get_network_flow_endpoints(
    subscription: *const rcl_subscription_t,
    allocator: *mut rcutils_allocator_t,
    network_flow_endpoint_array: *mut rcl_network_flow_endpoint_array_t,
) -> rcl_ret_t {
    if !rcl_subscription_is_valid(subscription) {
        return RCL_RET_INVALID_ARGUMENT;
    }
    get(allocator, network_flow_endpoint_array, || {
        rmw_subscription_get_network_flow_endpoints(
            rcl_subscription_get_rmw_handle(subscription),
            allocator,
            network_flow_endpoint_array,
        )
    })
}
