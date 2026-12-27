//! `rcl/service.h`
use core::ffi::{c_char, c_void};
use core::ptr::{null, null_mut};
use ros2_abi::interfaces::*;
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::rosidl::*;
use ros2_abi::{can_return_with, check_allocator, check_arg, check_null_msg, set_error};

use crate::util::{
    Introspection, print_error, print_error_line, resolve_failure, stop_introspection, type_info,
    yes_no,
};

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_get_zero_initialized_service() -> rcl_service_t {
    rcl_service_t { r#impl: null_mut() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_init(
    service: *mut rcl_service_t,
    node: *const rcl_node_t,
    type_support: *const rosidl_service_type_support_t,
    service_name: *const c_char,
    options: *const rcl_service_options_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_return_with!(RCL_RET_ALREADY_INIT);
    can_return_with!(RCL_RET_NODE_INVALID);
    can_return_with!(RCL_RET_BAD_ALLOC);
    can_return_with!(RCL_RET_ERROR);
    can_return_with!(RCL_RET_SERVICE_NAME_INVALID);

    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    let allocator = &(*options).allocator;
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(service, RCL_RET_INVALID_ARGUMENT);
    if !rcl_node_is_valid(node) {
        return RCL_RET_NODE_INVALID;
    }
    check_arg!(type_support, RCL_RET_INVALID_ARGUMENT);
    check_arg!(service_name, RCL_RET_INVALID_ARGUMENT);
    debug!(rcl_service_init, c"Initializing service for service name '%s'", service_name);
    if !(*service).r#impl.is_null() {
        set_error!(c"service already initialized, or memory was unintialized");
        return RCL_RET_ALREADY_INIT;
    }

    let implementation: *mut rcl_service_impl_t =
        allocator.zalloc(1, size_of::<rcl_service_impl_t>()).cast();
    check_null_msg!(implementation, c"allocating memory failed", RCL_RET_BAD_ALLOC);
    let name = &raw mut (*implementation).remapped_service_name;
    let mut ret = rcl_node_resolve_name(node, service_name, *allocator, true, false, name);
    if ret == RCL_RET_OK {
        ret = create(implementation, node, type_support, &*options);
        if ret == RCL_RET_OK {
            (*service).r#impl = implementation;
            debug!(rcl_service_init, c"Service initialized");
            ros_trace_rcl_service_init(
                service.cast(),
                node.cast(),
                (*implementation).rmw_handle.cast(),
                *name,
            );
            return RCL_RET_OK;
        }
    } else {
        ret = resolve_failure(ret, RCL_RET_SERVICE_NAME_INVALID);
    }
    allocator.free((*name).cast());
    allocator.free(implementation.cast());
    ret
}

/// 名前まで決まった `implementation` に、rmw側の実体と残りの項目を入れる。
unsafe fn create(
    implementation: *mut rcl_service_impl_t,
    node: *const rcl_node_t,
    type_support: *const rosidl_service_type_support_t,
    options: &rcl_service_options_t,
) -> rcl_ret_t {
    let name = (*implementation).remapped_service_name;
    debug!(rcl_service_init, c"Expanded and remapped service name '%s'", name);
    if options.qos.durability == RMW_QOS_POLICY_DURABILITY_TRANSIENT_LOCAL {
        log!(rcl_service_init,
            RCUTILS_LOG_SEVERITY_WARN,
            c"Warning: Setting QoS durability to 'transient local' for service servers can cause them to receive requests from clients that have since terminated."
        );
    }
    let rmw_node = rcl_node_get_rmw_handle(node);
    let rmw_handle = rmw_create_service(rmw_node, type_support, name, &options.qos);
    if rmw_handle.is_null() {
        forward_error!();
        return RCL_RET_ERROR;
    }
    let ret = 'init: {
        let request_qos = &raw mut (*implementation).actual_request_subscription_qos;
        let ret = rmw_service_request_subscription_get_actual_qos(rmw_handle, request_qos);
        if ret != RMW_RET_OK {
            forward_error!();
            break 'init rcl_convert_rmw_ret_to_rcl_ret(ret);
        }
        let response_qos = &raw mut (*implementation).actual_response_publisher_qos;
        let ret = rmw_service_response_publisher_get_actual_qos(rmw_handle, response_qos);
        if ret != RMW_RET_OK {
            forward_error!();
            break 'init rcl_convert_rmw_ret_to_rcl_ret(ret);
        }
        // rmw の get_actual_qos はこの項目を返さない。
        let avoid = options.qos.avoid_ros_namespace_conventions;
        (*request_qos).avoid_ros_namespace_conventions = avoid;
        (*response_qos).avoid_ros_namespace_conventions = avoid;

        let info = type_info!(type_support);
        let Some(type_hash) = info.register(node, c"Failed to register type for service") else {
            break 'init RCL_RET_ERROR;
        };
        (*implementation).options = *options;
        (*implementation).rmw_handle = rmw_handle;
        (*implementation).type_hash = type_hash;
        return RCL_RET_OK;
    };
    if rmw_destroy_service(rmw_node, rmw_handle) != RMW_RET_OK {
        print_error_line();
    }
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_fini(
    service: *mut rcl_service_t,
    node: *mut rcl_node_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_SERVICE_INVALID);
    can_return_with!(RCL_RET_NODE_INVALID);
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_return_with!(RCL_RET_ERROR);
    debug!(rcl_service_fini, c"Finalizing service");
    check_arg!(service, RCL_RET_SERVICE_INVALID);
    if !rcl_node_is_valid_except_context(node) {
        return RCL_RET_NODE_INVALID;
    }
    let mut result = RCL_RET_OK;
    let implementation = (*service).r#impl;
    if !implementation.is_null() {
        let allocator = (*implementation).options.allocator;
        let rmw_node = rcl_node_get_rmw_handle(node);
        if rmw_node.is_null() {
            return RCL_RET_INVALID_ARGUMENT;
        }
        let introspection = &raw mut (*implementation).service_event_publisher;
        let ret = stop_introspection(introspection, node, &allocator);
        if ret != RCL_RET_OK {
            forward_error!();
            result = ret;
        }
        if rmw_destroy_service(rmw_node, (*implementation).rmw_handle) != RMW_RET_OK {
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
        allocator.free((*implementation).remapped_service_name.cast());
        allocator.free(implementation.cast());
        (*service).r#impl = null_mut();
    }
    debug!(rcl_service_fini, c"Service finalized");
    result
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_get_default_options() -> rcl_service_options_t {
    rcl_service_options_t {
        qos: rmw_qos_profile_services_default,
        allocator: rcutils_get_default_allocator(),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_get_service_name(
    service: *const rcl_service_t,
) -> *const c_char {
    if !rcl_service_is_valid(service) {
        return null();
    }
    (*(*(*service).r#impl).rmw_handle).service_name
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_get_options(
    service: *const rcl_service_t,
) -> *const rcl_service_options_t {
    if !rcl_service_is_valid(service) {
        return null();
    }
    &raw const (*(*service).r#impl).options
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_get_rmw_handle(
    service: *const rcl_service_t,
) -> *mut rmw_service_t {
    if !rcl_service_is_valid(service) {
        return null_mut();
    }
    (*(*service).r#impl).rmw_handle
}

/// 観測が有効なら、要求の受信と応答の送信を `<service>/_service_event` に流す。
unsafe fn publish_event(
    implementation: *mut rcl_service_impl_t,
    event_type: u8,
    message: *const c_void,
    request_id: *const rmw_request_id_t,
) -> rcl_ret_t {
    if (*implementation).service_event_publisher.is_null() {
        return RCL_RET_OK;
    }
    let ret = rcl_send_service_event_message(
        (*implementation).service_event_publisher,
        event_type,
        message,
        (*request_id).sequence_number,
        (&raw const (*request_id).writer_guid).cast(),
    );
    if ret != RCL_RET_OK {
        forward_error!();
    }
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_take_request_with_info(
    service: *const rcl_service_t,
    request_header: *mut rmw_service_info_t,
    ros_request: *mut c_void,
) -> rcl_ret_t {
    debug!(rcl_take_request_with_info, c"Service server taking service request");
    if !rcl_service_is_valid(service) {
        return RCL_RET_SERVICE_INVALID;
    }
    check_arg!(request_header, RCL_RET_INVALID_ARGUMENT);
    check_arg!(ros_request, RCL_RET_INVALID_ARGUMENT);
    let implementation = (*service).r#impl;
    let mut taken = false;
    let ret =
        rmw_take_request((*implementation).rmw_handle, request_header, ros_request, &mut taken);
    if ret != RMW_RET_OK {
        forward_error!();
        return if ret == RMW_RET_BAD_ALLOC { RCL_RET_BAD_ALLOC } else { RCL_RET_ERROR };
    }
    debug!(rcl_take_request_with_info, c"Service take request succeeded: %s", yes_no(taken));
    if !taken {
        return RCL_RET_SERVICE_TAKE_FAILED;
    }
    let event = service_msgs__msg__ServiceEventInfo__REQUEST_RECEIVED;
    publish_event(implementation, event, ros_request, &raw const (*request_header).request_id)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_take_request(
    service: *const rcl_service_t,
    request_header: *mut rmw_request_id_t,
    ros_request: *mut c_void,
) -> rcl_ret_t {
    check_arg!(request_header, RCL_RET_INVALID_ARGUMENT);
    let mut header = rmw_service_info_t {
        source_timestamp: 0,
        received_timestamp: 0,
        request_id: *request_header,
    };
    let ret = rcl_take_request_with_info(service, &mut header, ros_request);
    *request_header = header.request_id;
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_send_response(
    service: *const rcl_service_t,
    request_header: *mut rmw_request_id_t,
    ros_response: *mut c_void,
) -> rcl_ret_t {
    debug!(rcl_send_response, c"Sending service response");
    if !rcl_service_is_valid(service) {
        return RCL_RET_SERVICE_INVALID;
    }
    check_arg!(request_header, RCL_RET_INVALID_ARGUMENT);
    check_arg!(ros_response, RCL_RET_INVALID_ARGUMENT);
    let implementation = (*service).r#impl;
    let ret = rmw_send_response((*implementation).rmw_handle, request_header, ros_response);
    if ret != RMW_RET_OK {
        forward_error!();
        return if ret == RMW_RET_TIMEOUT { RCL_RET_TIMEOUT } else { RCL_RET_ERROR };
    }
    let event = service_msgs__msg__ServiceEventInfo__RESPONSE_SENT;
    publish_event(implementation, event, ros_response, request_header)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_is_valid(service: *const rcl_service_t) -> bool {
    check_null_msg!(service, c"service pointer is invalid", false);
    let implementation = (*service).r#impl;
    check_null_msg!(implementation, c"service's implementation is invalid", false);
    check_null_msg!((*implementation).rmw_handle, c"service's rmw handle is invalid", false);
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_request_subscription_get_actual_qos(
    service: *const rcl_service_t,
) -> *const rmw_qos_profile_t {
    if !rcl_service_is_valid(service) {
        return null();
    }
    &raw const (*(*service).r#impl).actual_request_subscription_qos
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_response_publisher_get_actual_qos(
    service: *const rcl_service_t,
) -> *const rmw_qos_profile_t {
    if !rcl_service_is_valid(service) {
        return null();
    }
    &raw const (*(*service).r#impl).actual_response_publisher_qos
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_set_on_new_request_callback(
    service: *const rcl_service_t,
    callback: rcl_event_callback_t,
    user_data: *const c_void,
) -> rcl_ret_t {
    if !rcl_service_is_valid(service) {
        return RCL_RET_INVALID_ARGUMENT;
    }
    rmw_service_set_on_new_request_callback((*(*service).r#impl).rmw_handle, callback, user_data)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_configure_service_introspection(
    service: *mut rcl_service_t,
    node: *mut rcl_node_t,
    clock: *mut rcl_clock_t,
    type_support: *const rosidl_service_type_support_t,
    publisher_options: rcl_publisher_options_t,
    introspection_state: rcl_service_introspection_state_t,
) -> rcl_ret_t {
    if !rcl_service_is_valid(service) {
        return RCL_RET_SERVICE_INVALID;
    }
    check_arg!(node, RCL_RET_INVALID_ARGUMENT);
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    check_arg!(type_support, RCL_RET_INVALID_ARGUMENT);
    let implementation = (*service).r#impl;
    let allocator = (*implementation).options.allocator;
    let state = introspection_state;
    Introspection { node, clock, type_support, publisher_options, state }.apply(
        &raw mut (*implementation).service_event_publisher,
        (*implementation).remapped_service_name,
        &allocator,
    )
}
