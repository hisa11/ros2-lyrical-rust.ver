//! `rcl/publisher.h`
use core::ffi::{c_char, c_void};
use core::ptr::{null, null_mut};
use ros2_abi::interfaces::*;
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::rosidl::*;
use ros2_abi::{
    can_return_with, check_allocator, check_arg, check_null_msg, set_error, write_stderr,
};

use crate::util::{print_error, print_error_line, resolve_failure, type_info};

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_get_zero_initialized_publisher() -> rcl_publisher_t {
    rcl_publisher_t { r#impl: null_mut() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_init(
    publisher: *mut rcl_publisher_t,
    node: *const rcl_node_t,
    type_support: *const rosidl_message_type_support_t,
    topic_name: *const c_char,
    options: *const rcl_publisher_options_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_return_with!(RCL_RET_ALREADY_INIT);
    can_return_with!(RCL_RET_NODE_INVALID);
    can_return_with!(RCL_RET_BAD_ALLOC);
    can_return_with!(RCL_RET_ERROR);
    can_return_with!(RCL_RET_TOPIC_NAME_INVALID);

    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    let allocator = &(*options).allocator;
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(publisher, RCL_RET_INVALID_ARGUMENT);
    if !(*publisher).r#impl.is_null() {
        set_error!(c"publisher already initialized, or memory was unintialized");
        return RCL_RET_ALREADY_INIT;
    }
    if !rcl_node_is_valid(node) {
        return RCL_RET_NODE_INVALID;
    }
    check_arg!(type_support, RCL_RET_INVALID_ARGUMENT);
    check_arg!(topic_name, RCL_RET_INVALID_ARGUMENT);
    debug!(rcl_publisher_init, c"Initializing publisher for topic name '%s'", topic_name);

    let mut resolved = null_mut();
    let ret = rcl_node_resolve_name(node, topic_name, *allocator, false, false, &mut resolved);
    let ret = if ret == RCL_RET_OK {
        create(publisher, node, type_support, resolved, &*options)
    } else {
        resolve_failure(ret, RCL_RET_TOPIC_NAME_INVALID)
    };
    allocator.free(resolved.cast());
    ret
}

unsafe fn create(
    publisher: *mut rcl_publisher_t,
    node: *const rcl_node_t,
    type_support: *const rosidl_message_type_support_t,
    topic_name: *const c_char,
    options: &rcl_publisher_options_t,
) -> rcl_ret_t {
    debug!(rcl_publisher_init, c"Expanded and remapped topic name '%s'", topic_name);
    let allocator = &options.allocator;
    let implementation: *mut rcl_publisher_impl_t =
        allocator.zalloc(1, size_of::<rcl_publisher_impl_t>()).cast();
    check_null_msg!(implementation, c"allocating memory failed", RCL_RET_BAD_ALLOC);

    let rmw_handle = rmw_create_publisher(
        rcl_node_get_rmw_handle(node),
        type_support,
        topic_name,
        &options.qos,
        &options.rmw_publisher_options,
    );
    if rmw_handle.is_null() {
        forward_error!();
        allocator.free(implementation.cast());
        return RCL_RET_ERROR;
    }
    let type_hash = 'fail: {
        let actual_qos = &raw mut (*implementation).actual_qos;
        if rmw_publisher_get_actual_qos(rmw_handle, actual_qos) != RMW_RET_OK {
            forward_error!();
            break 'fail None;
        }
        type_info!(type_support).register(node, c"Failed to register type for subscription")
    };
    let Some(type_hash) = type_hash else {
        if rmw_destroy_publisher(rcl_node_get_rmw_handle(node), rmw_handle) != RMW_RET_OK {
            print_error_line();
        }
        allocator.free(implementation.cast());
        return RCL_RET_ERROR;
    };

    // `rmw_publisher_get_actual_qos` はこの項目を返さない。
    (*implementation).actual_qos.avoid_ros_namespace_conventions =
        options.qos.avoid_ros_namespace_conventions;
    (*implementation).options = *options;
    (*implementation).rmw_handle = rmw_handle;
    (*implementation).type_hash = type_hash;
    (*implementation).context = (*node).context;
    (*publisher).r#impl = implementation;
    debug!(rcl_publisher_init, c"Publisher initialized");
    ros_trace_rcl_publisher_init(
        publisher.cast(),
        node.cast(),
        rmw_handle.cast(),
        topic_name,
        options.qos.depth,
    );
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_fini(
    publisher: *mut rcl_publisher_t,
    node: *mut rcl_node_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_PUBLISHER_INVALID);
    can_return_with!(RCL_RET_NODE_INVALID);
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_return_with!(RCL_RET_ERROR);

    check_arg!(publisher, RCL_RET_PUBLISHER_INVALID);
    if !rcl_node_is_valid_except_context(node) {
        return RCL_RET_NODE_INVALID;
    }
    debug!(rcl_publisher_fini, c"Finalizing publisher");
    let mut result = RCL_RET_OK;
    let implementation = (*publisher).r#impl;
    if !implementation.is_null() {
        let allocator = (*implementation).options.allocator;
        let rmw_node = rcl_node_get_rmw_handle(node);
        if rmw_node.is_null() {
            return RCL_RET_INVALID_ARGUMENT;
        }
        if rmw_destroy_publisher(rmw_node, (*implementation).rmw_handle) != RMW_RET_OK {
            forward_error!();
            result = RCL_RET_ERROR;
        }
        if (*implementation).type_hash.version != ROSIDL_TYPE_HASH_VERSION_UNSET
            && rcl_node_type_cache_unregister_type(node, &raw const (*implementation).type_hash)
                != RCL_RET_OK
        {
            print_error();
            result = RCL_RET_ERROR;
        }
        allocator.free(implementation.cast());
        (*publisher).r#impl = null_mut();
    }
    debug!(rcl_publisher_fini, c"Publisher finalized");
    result
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_get_default_options() -> rcl_publisher_options_t {
    let mut disable_loaned_message = false;
    if rcl_get_disable_loaned_message(&mut disable_loaned_message) != RCL_RET_OK {
        write_stderr!(c"Failed to get disable_loaned_message: ");
        print_error();
        rcutils_reset_error();
        disable_loaned_message = false;
    }
    rcl_publisher_options_t {
        qos: rmw_qos_profile_default,
        allocator: rcutils_get_default_allocator(),
        rmw_publisher_options: rmw_get_default_publisher_options(),
        disable_loaned_message,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_borrow_loaned_message(
    publisher: *const rcl_publisher_t,
    type_support: *const rosidl_message_type_support_t,
    ros_message: *mut *mut c_void,
) -> rcl_ret_t {
    if !rcl_publisher_is_valid(publisher) {
        return RCL_RET_PUBLISHER_INVALID;
    }
    rcl_convert_rmw_ret_to_rcl_ret(rmw_borrow_loaned_message(
        (*(*publisher).r#impl).rmw_handle,
        type_support,
        ros_message,
    ))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_return_loaned_message_from_publisher(
    publisher: *const rcl_publisher_t,
    loaned_message: *mut c_void,
) -> rcl_ret_t {
    if !rcl_publisher_is_valid(publisher) {
        return RCL_RET_PUBLISHER_INVALID;
    }
    check_arg!(loaned_message, RCL_RET_INVALID_ARGUMENT);
    rcl_convert_rmw_ret_to_rcl_ret(rmw_return_loaned_message_from_publisher(
        (*(*publisher).r#impl).rmw_handle,
        loaned_message,
    ))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publish(
    publisher: *const rcl_publisher_t,
    ros_message: *const c_void,
    allocation: *mut rmw_publisher_allocation_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_PUBLISHER_INVALID);
    can_return_with!(RCL_RET_ERROR);
    if !rcl_publisher_is_valid(publisher) {
        return RCL_RET_PUBLISHER_INVALID;
    }
    check_arg!(ros_message, RCL_RET_INVALID_ARGUMENT);
    ros_trace_rcl_publish(publisher.cast(), ros_message);
    if rmw_publish((*(*publisher).r#impl).rmw_handle, ros_message, allocation) != RMW_RET_OK {
        forward_error!();
        return RCL_RET_ERROR;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publish_serialized_message(
    publisher: *const rcl_publisher_t,
    serialized_message: *const rcl_serialized_message_t,
    allocation: *mut rmw_publisher_allocation_t,
) -> rcl_ret_t {
    if !rcl_publisher_is_valid(publisher) {
        return RCL_RET_PUBLISHER_INVALID;
    }
    check_arg!(serialized_message, RCL_RET_INVALID_ARGUMENT);
    ros_trace_rcl_publish(publisher.cast(), serialized_message.cast());
    let ret = rmw_publish_serialized_message(
        (*(*publisher).r#impl).rmw_handle,
        serialized_message,
        allocation,
    );
    match ret {
        RMW_RET_OK => return RCL_RET_OK,
        _ => forward_error!(),
    }
    if ret == RMW_RET_BAD_ALLOC { RCL_RET_BAD_ALLOC } else { RCL_RET_ERROR }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publish_loaned_message(
    publisher: *const rcl_publisher_t,
    ros_message: *mut c_void,
    allocation: *mut rmw_publisher_allocation_t,
) -> rcl_ret_t {
    if !rcl_publisher_is_valid(publisher) {
        return RCL_RET_PUBLISHER_INVALID;
    }
    check_arg!(ros_message, RCL_RET_INVALID_ARGUMENT);
    ros_trace_rcl_publish(publisher.cast(), ros_message);
    let handle = (*(*publisher).r#impl).rmw_handle;
    if rmw_publish_loaned_message(handle, ros_message, allocation) != RMW_RET_OK {
        forward_error!();
        return RCL_RET_ERROR;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_assert_liveliness(
    publisher: *const rcl_publisher_t,
) -> rcl_ret_t {
    if !rcl_publisher_is_valid(publisher) {
        return RCL_RET_PUBLISHER_INVALID;
    }
    if rmw_publisher_assert_liveliness((*(*publisher).r#impl).rmw_handle) != RMW_RET_OK {
        forward_error!();
        return RCL_RET_ERROR;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_wait_for_all_acked(
    publisher: *const rcl_publisher_t,
    timeout: rcl_duration_value_t,
) -> rcl_ret_t {
    if !rcl_publisher_is_valid(publisher) {
        return RCL_RET_PUBLISHER_INVALID;
    }
    let timeout = match timeout {
        ..0 => RMW_DURATION_INFINITE,
        0 => RMW_DURATION_UNSPECIFIED,
        _ => rmw_time_t {
            sec: (timeout / 1_000_000_000) as u64,
            nsec: (timeout % 1_000_000_000) as u64,
        },
    };
    let ret = rmw_publisher_wait_for_all_acked((*(*publisher).r#impl).rmw_handle, timeout);
    match ret {
        RMW_RET_OK => return RCL_RET_OK,
        RMW_RET_TIMEOUT => return RCL_RET_TIMEOUT,
        _ => forward_error!(),
    }
    if ret == RMW_RET_UNSUPPORTED { RCL_RET_UNSUPPORTED } else { RCL_RET_ERROR }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_get_topic_name(
    publisher: *const rcl_publisher_t,
) -> *const c_char {
    if !rcl_publisher_is_valid_except_context(publisher) {
        return null();
    }
    (*(*(*publisher).r#impl).rmw_handle).topic_name
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_get_options(
    publisher: *const rcl_publisher_t,
) -> *const rcl_publisher_options_t {
    if !rcl_publisher_is_valid_except_context(publisher) {
        return null();
    }
    &raw const (*(*publisher).r#impl).options
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_get_rmw_handle(
    publisher: *const rcl_publisher_t,
) -> *mut rmw_publisher_t {
    if !rcl_publisher_is_valid_except_context(publisher) {
        return null_mut();
    }
    (*(*publisher).r#impl).rmw_handle
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_get_context(
    publisher: *const rcl_publisher_t,
) -> *mut rcl_context_t {
    if !rcl_publisher_is_valid_except_context(publisher) {
        return null_mut();
    }
    (*(*publisher).r#impl).context
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_is_valid(publisher: *const rcl_publisher_t) -> bool {
    if !rcl_publisher_is_valid_except_context(publisher) {
        return false;
    }
    if !rcl_context_is_valid((*(*publisher).r#impl).context) {
        if !rcutils_error_is_set() {
            set_error!(c"publisher's context is invalid");
        }
        return false;
    }
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_is_valid_except_context(
    publisher: *const rcl_publisher_t,
) -> bool {
    check_null_msg!(publisher, c"publisher pointer is invalid", false);
    let implementation = (*publisher).r#impl;
    check_null_msg!(implementation, c"publisher implementation is invalid", false);
    check_null_msg!((*implementation).rmw_handle, c"publisher's rmw handle is invalid", false);
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_get_subscription_count(
    publisher: *const rcl_publisher_t,
    subscription_count: *mut usize,
) -> rcl_ret_t {
    if !rcl_publisher_is_valid(publisher) {
        return RCL_RET_PUBLISHER_INVALID;
    }
    check_arg!(subscription_count, RCL_RET_INVALID_ARGUMENT);
    let ret = rmw_publisher_count_matched_subscriptions(
        (*(*publisher).r#impl).rmw_handle,
        subscription_count,
    );
    if ret != RMW_RET_OK {
        forward_error!();
    }
    rcl_convert_rmw_ret_to_rcl_ret(ret)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_get_actual_qos(
    publisher: *const rcl_publisher_t,
) -> *const rmw_qos_profile_t {
    if !rcl_publisher_is_valid_except_context(publisher) {
        return null();
    }
    &raw const (*(*publisher).r#impl).actual_qos
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_publisher_can_loan_messages(
    publisher: *const rcl_publisher_t,
) -> bool {
    if !rcl_publisher_is_valid(publisher) {
        return false;
    }
    let implementation = (*publisher).r#impl;
    !(*implementation).options.disable_loaned_message
        && (*(*implementation).rmw_handle).can_loan_messages
}
