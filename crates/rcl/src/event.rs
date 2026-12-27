//! `rcl/event.h`
use core::ffi::{CStr, c_uint, c_void};
use core::ptr::null_mut;
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rmw::*;
use ros2_abi::{check_allocator, check_arg, check_null_msg, set_error};

/// 添字は `rcl_publisher_event_type_t`
const PUBLISHER_EVENTS: [rmw_event_type_t; 5] = [
    RMW_EVENT_OFFERED_DEADLINE_MISSED,
    RMW_EVENT_LIVELINESS_LOST,
    RMW_EVENT_OFFERED_QOS_INCOMPATIBLE,
    RMW_EVENT_PUBLISHER_INCOMPATIBLE_TYPE,
    RMW_EVENT_PUBLICATION_MATCHED,
];
/// 添字は `rcl_subscription_event_type_t`
const SUBSCRIPTION_EVENTS: [rmw_event_type_t; 6] = [
    RMW_EVENT_REQUESTED_DEADLINE_MISSED,
    RMW_EVENT_LIVELINESS_CHANGED,
    RMW_EVENT_REQUESTED_QOS_INCOMPATIBLE,
    RMW_EVENT_MESSAGE_LOST,
    RMW_EVENT_SUBSCRIPTION_INCOMPATIBLE_TYPE,
    RMW_EVENT_SUBSCRIPTION_MATCHED,
];

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_get_zero_initialized_event() -> rcl_event_t {
    rcl_event_t { r#impl: null_mut() }
}

unsafe fn init(
    event: *mut rcl_event_t,
    allocator: &rcl_allocator_t,
    supported: &[rmw_event_type_t],
    event_type: c_uint,
    unsupported: &CStr,
    init_rmw: impl FnOnce(*mut rmw_event_t, rmw_event_type_t) -> rmw_ret_t,
) -> rcl_ret_t {
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    let Some(&rmw_event_type) = supported.get(event_type as usize) else {
        set_error!(unsupported);
        return RCL_RET_INVALID_ARGUMENT;
    };
    let implementation: *mut rcl_event_impl_t =
        allocator.alloc(size_of::<rcl_event_impl_t>()).cast();
    (*event).r#impl = implementation;
    check_null_msg!(implementation, c"allocating memory failed", RCL_RET_BAD_ALLOC);
    implementation.write(rcl_event_impl_t { rmw_handle: rmw_event_t::ZERO, allocator: *allocator });
    let ret = init_rmw(&raw mut (*implementation).rmw_handle, rmw_event_type);
    if ret != RMW_RET_OK {
        allocator.free(implementation.cast());
        (*event).r#impl = null_mut();
    }
    rcl_convert_rmw_ret_to_rcl_ret(ret)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_event_init(
    event: *mut rcl_event_t,
    publisher: *const rcl_publisher_t,
    event_type: rcl_publisher_event_type_t,
) -> rcl_ret_t {
    check_arg!(event, RCL_RET_EVENT_INVALID);
    check_arg!(publisher, RCL_RET_INVALID_ARGUMENT);
    let publisher = (*publisher).r#impl;
    check_null_msg!(publisher, c"publisher implementation is invalid", RCL_RET_INVALID_ARGUMENT);
    init(
        event,
        &(*publisher).options.allocator,
        &PUBLISHER_EVENTS,
        event_type,
        c"Event type for publisher not supported",
        |handle, kind| rmw_publisher_event_init(handle, (*publisher).rmw_handle, kind),
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_event_init(
    event: *mut rcl_event_t,
    subscription: *const rcl_subscription_t,
    event_type: rcl_subscription_event_type_t,
) -> rcl_ret_t {
    check_arg!(event, RCL_RET_EVENT_INVALID);
    check_arg!(subscription, RCL_RET_INVALID_ARGUMENT);
    let subscription = (*subscription).r#impl;
    check_null_msg!(
        subscription,
        c"subscription's implementation is invalid",
        RCL_RET_INVALID_ARGUMENT
    );
    init(
        event,
        &(*subscription).options.allocator,
        &SUBSCRIPTION_EVENTS,
        event_type,
        c"Event type for subscription not supported",
        |handle, kind| rmw_subscription_event_init(handle, (*subscription).rmw_handle, kind),
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_take_event(
    event: *const rcl_event_t,
    event_info: *mut c_void,
) -> rcl_ret_t {
    if !rcl_event_is_valid(event) {
        return RCL_RET_EVENT_INVALID;
    }
    check_arg!(event_info, RCL_RET_INVALID_ARGUMENT);
    let mut taken = false;
    let ret = rmw_take_event(&raw const (*(*event).r#impl).rmw_handle, event_info, &mut taken);
    if ret != RMW_RET_OK {
        forward_error!();
        return rcl_convert_rmw_ret_to_rcl_ret(ret);
    }
    if !taken {
        debug!(rcl_take_event, c"take_event request complete, unable to take event");
        return RCL_RET_EVENT_TAKE_FAILED;
    }
    debug!(rcl_take_event, c"take_event request success");
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_event_fini(event: *mut rcl_event_t) -> rcl_ret_t {
    check_arg!(event, RCL_RET_EVENT_INVALID);
    debug!(rcl_event_fini, c"Finalizing event");
    let mut result = RCL_RET_OK;
    let implementation = (*event).r#impl;
    if !implementation.is_null() {
        let allocator = (*implementation).allocator;
        let ret = rmw_event_fini(&raw mut (*implementation).rmw_handle);
        if ret != RMW_RET_OK {
            forward_error!();
            result = rcl_convert_rmw_ret_to_rcl_ret(ret);
        }
        allocator.free(implementation.cast());
        (*event).r#impl = null_mut();
    }
    debug!(rcl_event_fini, c"Event finalized");
    result
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_event_get_rmw_handle(
    event: *const rcl_event_t,
) -> *mut rmw_event_t {
    if !rcl_event_is_valid(event) {
        return null_mut();
    }
    &raw mut (*(*event).r#impl).rmw_handle
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_event_is_valid(event: *const rcl_event_t) -> bool {
    check_null_msg!(event, c"event pointer is invalid", false);
    let implementation = (*event).r#impl;
    check_null_msg!(implementation, c"event's implementation is invalid", false);
    if (*implementation).rmw_handle.event_type == RMW_EVENT_INVALID {
        set_error!(c"event's implementation not init");
        return false;
    }
    check_allocator!(&(*implementation).allocator, c"not valid allocator", false);
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_event_set_callback(
    event: *const rcl_event_t,
    callback: rcl_event_callback_t,
    user_data: *const c_void,
) -> rcl_ret_t {
    if !rcl_event_is_valid(event) {
        return RCL_RET_INVALID_ARGUMENT;
    }
    rmw_event_set_callback(&raw mut (*(*event).r#impl).rmw_handle, callback, user_data)
}
