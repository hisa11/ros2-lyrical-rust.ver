//! `com_interface.h`。状態機械の遷移の通知とサービス。公開しない。
use core::ffi::CStr;
use core::ptr::null_mut;
use ros2_abi::rcl::*;
use ros2_abi::rcl_lifecycle::*;
use ros2_abi::rosidl::*;
use ros2_abi::{check_arg, set_error};

const NANOSECONDS_PER_SECOND: rcl_time_point_value_t = 1_000_000_000;

pub unsafe fn rcl_lifecycle_get_zero_initialized_com_interface() -> rcl_lifecycle_com_interface_t {
    rcl_lifecycle_com_interface_t {
        node_handle: null_mut(),
        clock: null_mut(),
        pub_transition_event: rcl_get_zero_initialized_publisher(),
        srv_change_state: rcl_get_zero_initialized_service(),
        srv_get_state: rcl_get_zero_initialized_service(),
        srv_get_available_states: rcl_get_zero_initialized_service(),
        srv_get_available_transitions: rcl_get_zero_initialized_service(),
        srv_get_transition_graph: rcl_get_zero_initialized_service(),
        msg: lifecycle_msgs__msg__TransitionEvent::ZERO,
    }
}

pub unsafe fn rcl_lifecycle_com_interface_init(
    com_interface: *mut rcl_lifecycle_com_interface_t,
    node_handle: *mut rcl_node_t,
    clock: *mut rcl_clock_t,
    ts_pub_notify: *const rosidl_message_type_support_t,
    ts_srv_change_state: *const rosidl_service_type_support_t,
    ts_srv_get_state: *const rosidl_service_type_support_t,
    ts_srv_get_available_states: *const rosidl_service_type_support_t,
    ts_srv_get_available_transitions: *const rosidl_service_type_support_t,
    ts_srv_get_transition_graph: *const rosidl_service_type_support_t,
) -> rcl_ret_t {
    let ret = rcl_lifecycle_com_interface_publisher_init(
        com_interface,
        node_handle,
        clock,
        ts_pub_notify,
    );
    if ret != RCL_RET_OK {
        return ret;
    }
    let ret = rcl_lifecycle_com_interface_services_init(
        com_interface,
        node_handle,
        ts_srv_change_state,
        ts_srv_get_state,
        ts_srv_get_available_states,
        ts_srv_get_available_transitions,
        ts_srv_get_transition_graph,
    );
    if ret != RCL_RET_OK {
        // 後始末の失敗はログに出ている。返すのは最初の失敗。
        rcl_lifecycle_com_interface_publisher_fini(com_interface, node_handle);
    }
    ret
}

pub unsafe fn rcl_lifecycle_com_interface_publisher_init(
    com_interface: *mut rcl_lifecycle_com_interface_t,
    node_handle: *mut rcl_node_t,
    clock: *mut rcl_clock_t,
    ts_pub_notify: *const rosidl_message_type_support_t,
) -> rcl_ret_t {
    check_arg!(com_interface, RCL_RET_INVALID_ARGUMENT);
    check_arg!(node_handle, RCL_RET_INVALID_ARGUMENT);
    check_arg!(ts_pub_notify, RCL_RET_INVALID_ARGUMENT);
    if !rcl_clock_valid(clock) {
        set_error!(c"invalid clock");
        return RCL_RET_INVALID_ARGUMENT;
    }

    let options = rcl_publisher_get_default_options();
    let ret = rcl_publisher_init(
        &raw mut (*com_interface).pub_transition_event,
        node_handle,
        ts_pub_notify,
        c"~/transition_event".as_ptr(),
        &options,
    );
    if ret != RCL_RET_OK {
        rcl_lifecycle_com_interface_publisher_fini(com_interface, node_handle);
        return RCL_RET_ERROR;
    }
    // 失敗しても空のまま残るだけで、文字列は送るときに確保される。上流と同じく成功として扱う。
    lifecycle_msgs__msg__TransitionEvent__init(&raw mut (*com_interface).msg);
    (*com_interface).clock = clock;
    RCL_RET_OK
}

unsafe fn rcl_lifecycle_com_interface_publisher_fini(
    com_interface: *mut rcl_lifecycle_com_interface_t,
    node_handle: *mut rcl_node_t,
) -> rcl_ret_t {
    lifecycle_msgs__msg__TransitionEvent__fini(&raw mut (*com_interface).msg);
    let ret = rcl_publisher_fini(&raw mut (*com_interface).pub_transition_event, node_handle);
    if ret != RCL_RET_OK {
        log!(
            rcl_lifecycle_com_interface_publisher_fini,
            RCUTILS_LOG_SEVERITY_ERROR,
            c"Failed to destroy transition_event publisher"
        );
    }
    ret
}

unsafe fn rcl_lifecycle_com_interface_services_init(
    com_interface: *mut rcl_lifecycle_com_interface_t,
    node_handle: *mut rcl_node_t,
    ts_srv_change_state: *const rosidl_service_type_support_t,
    ts_srv_get_state: *const rosidl_service_type_support_t,
    ts_srv_get_available_states: *const rosidl_service_type_support_t,
    ts_srv_get_available_transitions: *const rosidl_service_type_support_t,
    ts_srv_get_transition_graph: *const rosidl_service_type_support_t,
) -> rcl_ret_t {
    check_arg!(com_interface, RCL_RET_INVALID_ARGUMENT);
    check_arg!(node_handle, RCL_RET_INVALID_ARGUMENT);
    check_arg!(ts_srv_change_state, RCL_RET_INVALID_ARGUMENT);
    check_arg!(ts_srv_get_state, RCL_RET_INVALID_ARGUMENT);
    check_arg!(ts_srv_get_available_states, RCL_RET_INVALID_ARGUMENT);
    check_arg!(ts_srv_get_available_transitions, RCL_RET_INVALID_ARGUMENT);
    check_arg!(ts_srv_get_transition_graph, RCL_RET_INVALID_ARGUMENT);

    let services: [(*mut rcl_service_t, *const rosidl_service_type_support_t, &CStr); 5] = [
        (&raw mut (*com_interface).srv_change_state, ts_srv_change_state, c"~/change_state"),
        (&raw mut (*com_interface).srv_get_state, ts_srv_get_state, c"~/get_state"),
        (
            &raw mut (*com_interface).srv_get_available_states,
            ts_srv_get_available_states,
            c"~/get_available_states",
        ),
        (
            &raw mut (*com_interface).srv_get_available_transitions,
            ts_srv_get_available_transitions,
            c"~/get_available_transitions",
        ),
        (
            &raw mut (*com_interface).srv_get_transition_graph,
            ts_srv_get_transition_graph,
            c"~/get_transition_graph",
        ),
    ];
    for (service, type_support, name) in services {
        let options = rcl_service_get_default_options();
        let ret = rcl_service_init(service, node_handle, type_support, name.as_ptr(), &options);
        if ret != RCL_RET_OK {
            rcl_lifecycle_com_interface_services_fini(com_interface, node_handle);
            return RCL_RET_ERROR;
        }
    }
    RCL_RET_OK
}

unsafe fn rcl_lifecycle_com_interface_services_fini(
    com_interface: *mut rcl_lifecycle_com_interface_t,
    node_handle: *mut rcl_node_t,
) -> rcl_ret_t {
    // 作ったときの逆順
    let services: [(*mut rcl_service_t, &CStr); 5] = [
        (&raw mut (*com_interface).srv_get_transition_graph, c"get_transition_graph"),
        (&raw mut (*com_interface).srv_get_available_transitions, c"get_available_transitions"),
        (&raw mut (*com_interface).srv_get_available_states, c"get_available_states"),
        (&raw mut (*com_interface).srv_get_state, c"get_state"),
        (&raw mut (*com_interface).srv_change_state, c"change_state"),
    ];
    let mut result = RCL_RET_OK;
    for (service, name) in services {
        if rcl_service_fini(service, node_handle) != RCL_RET_OK {
            log!(
                rcl_lifecycle_com_interface_services_fini,
                RCUTILS_LOG_SEVERITY_ERROR,
                c"Failed to destroy %s service",
                name.as_ptr()
            );
            result = RCL_RET_ERROR;
        }
    }
    result
}

pub unsafe fn rcl_lifecycle_com_interface_fini(
    com_interface: *mut rcl_lifecycle_com_interface_t,
    node_handle: *mut rcl_node_t,
) -> rcl_ret_t {
    let services = rcl_lifecycle_com_interface_services_fini(com_interface, node_handle);
    let publisher = rcl_lifecycle_com_interface_publisher_fini(com_interface, node_handle);
    if services == RCL_RET_OK && publisher == RCL_RET_OK { RCL_RET_OK } else { RCL_RET_ERROR }
}

pub unsafe fn rcl_lifecycle_com_interface_publish_notification(
    com_interface: *mut rcl_lifecycle_com_interface_t,
    transition: *const rcl_lifecycle_transition_t,
) -> rcl_ret_t {
    let mut timestamp: rcl_time_point_value_t = 0;
    let ret = rcl_clock_get_now((*com_interface).clock, &mut timestamp);
    if ret != RCL_RET_OK {
        return ret;
    }
    let msg = &raw mut (*com_interface).msg;
    (*msg).stamp.sec = (timestamp / NANOSECONDS_PER_SECOND) as i32;
    (*msg).stamp.nanosec = (timestamp % NANOSECONDS_PER_SECOND) as u32;
    (*msg).transition.id = (*transition).id as u8;
    rosidl_runtime_c__String__assign(&raw mut (*msg).transition.label, (*transition).label);
    let (start, goal) = ((*transition).start, (*transition).goal);
    (*msg).start_state.id = (*start).id;
    rosidl_runtime_c__String__assign(&raw mut (*msg).start_state.label, (*start).label);
    (*msg).goal_state.id = (*goal).id;
    rosidl_runtime_c__String__assign(&raw mut (*msg).goal_state.label, (*goal).label);

    rcl_publish(&raw const (*com_interface).pub_transition_event, msg.cast(), null_mut())
}
