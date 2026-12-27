//! `rcl_lifecycle/*.h` と、そこで使う `lifecycle_msgs`
//!
//! c-headers: rcl_lifecycle/rcl_lifecycle.h rcl_lifecycle/transition_map.h rcl_lifecycle/default_state_machine.h
//! c-headers: lifecycle_msgs/msg/state.h lifecycle_msgs/msg/transition.h lifecycle_msgs/msg/transition_event.h
use core::ffi::{c_char, c_uint, c_void};

use crate::interfaces::builtin_interfaces__msg__Time;
use crate::rcl::*;
use crate::rosidl::*;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct lifecycle_msgs__msg__State {
    pub id: u8,
    pub label: rosidl_runtime_c__String,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct lifecycle_msgs__msg__Transition {
    pub id: u8,
    pub label: rosidl_runtime_c__String,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct lifecycle_msgs__msg__TransitionEvent {
    pub stamp: builtin_interfaces__msg__Time,
    pub transition: lifecycle_msgs__msg__Transition,
    pub start_state: lifecycle_msgs__msg__State,
    pub goal_state: lifecycle_msgs__msg__State,
}

impl lifecycle_msgs__msg__TransitionEvent {
    pub const ZERO: Self = Self {
        stamp: builtin_interfaces__msg__Time { sec: 0, nanosec: 0 },
        transition: lifecycle_msgs__msg__Transition { id: 0, label: rosidl_string::EMPTY },
        start_state: lifecycle_msgs__msg__State { id: 0, label: rosidl_string::EMPTY },
        goal_state: lifecycle_msgs__msg__State { id: 0, label: rosidl_string::EMPTY },
    };
}

pub const lifecycle_msgs__msg__State__PRIMARY_STATE_UNKNOWN: u8 = 0;
pub const lifecycle_msgs__msg__State__PRIMARY_STATE_UNCONFIGURED: u8 = 1;
pub const lifecycle_msgs__msg__State__PRIMARY_STATE_INACTIVE: u8 = 2;
pub const lifecycle_msgs__msg__State__PRIMARY_STATE_ACTIVE: u8 = 3;
pub const lifecycle_msgs__msg__State__PRIMARY_STATE_FINALIZED: u8 = 4;
pub const lifecycle_msgs__msg__State__TRANSITION_STATE_CONFIGURING: u8 = 10;
pub const lifecycle_msgs__msg__State__TRANSITION_STATE_CLEANINGUP: u8 = 11;
pub const lifecycle_msgs__msg__State__TRANSITION_STATE_SHUTTINGDOWN: u8 = 12;
pub const lifecycle_msgs__msg__State__TRANSITION_STATE_ACTIVATING: u8 = 13;
pub const lifecycle_msgs__msg__State__TRANSITION_STATE_DEACTIVATING: u8 = 14;
pub const lifecycle_msgs__msg__State__TRANSITION_STATE_ERRORPROCESSING: u8 = 15;

pub const lifecycle_msgs__msg__Transition__TRANSITION_CONFIGURE: u8 = 1;
pub const lifecycle_msgs__msg__Transition__TRANSITION_CLEANUP: u8 = 2;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ACTIVATE: u8 = 3;
pub const lifecycle_msgs__msg__Transition__TRANSITION_DEACTIVATE: u8 = 4;
pub const lifecycle_msgs__msg__Transition__TRANSITION_UNCONFIGURED_SHUTDOWN: u8 = 5;
pub const lifecycle_msgs__msg__Transition__TRANSITION_INACTIVE_SHUTDOWN: u8 = 6;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ACTIVE_SHUTDOWN: u8 = 7;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_CONFIGURE_SUCCESS: u8 = 10;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_CONFIGURE_FAILURE: u8 = 11;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_CONFIGURE_ERROR: u8 = 12;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_CLEANUP_SUCCESS: u8 = 20;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_CLEANUP_FAILURE: u8 = 21;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_CLEANUP_ERROR: u8 = 22;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_ACTIVATE_SUCCESS: u8 = 30;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_ACTIVATE_FAILURE: u8 = 31;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_ACTIVATE_ERROR: u8 = 32;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_DEACTIVATE_SUCCESS: u8 = 40;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_DEACTIVATE_FAILURE: u8 = 41;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_DEACTIVATE_ERROR: u8 = 42;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_SHUTDOWN_SUCCESS: u8 = 50;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_SHUTDOWN_FAILURE: u8 = 51;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_SHUTDOWN_ERROR: u8 = 52;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_ERROR_SUCCESS: u8 = 60;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_ERROR_FAILURE: u8 = 61;
pub const lifecycle_msgs__msg__Transition__TRANSITION_ON_ERROR_ERROR: u8 = 62;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_lifecycle_state_t {
    pub label: *const c_char,
    pub id: u8,
    pub valid_transitions: *mut rcl_lifecycle_transition_t,
    pub valid_transition_size: c_uint,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_lifecycle_transition_t {
    pub label: *const c_char,
    pub id: c_uint,
    pub start: *mut rcl_lifecycle_state_t,
    pub goal: *mut rcl_lifecycle_state_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_lifecycle_transition_map_t {
    pub states: *mut rcl_lifecycle_state_t,
    pub states_size: c_uint,
    pub transitions: *mut rcl_lifecycle_transition_t,
    pub transitions_size: c_uint,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_lifecycle_com_interface_t {
    pub node_handle: *mut rcl_node_t,
    pub clock: *mut rcl_clock_t,
    pub pub_transition_event: rcl_publisher_t,
    pub srv_change_state: rcl_service_t,
    pub srv_get_state: rcl_service_t,
    pub srv_get_available_states: rcl_service_t,
    pub srv_get_available_transitions: rcl_service_t,
    pub srv_get_transition_graph: rcl_service_t,
    pub msg: lifecycle_msgs__msg__TransitionEvent,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_lifecycle_state_machine_options_t {
    pub initialize_default_states: bool,
    pub enable_com_interface: bool,
    pub allocator: rcl_allocator_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_lifecycle_state_machine_t {
    pub current_state: *const rcl_lifecycle_state_t,
    pub transition_map: rcl_lifecycle_transition_map_t,
    pub com_interface: rcl_lifecycle_com_interface_t,
    pub options: rcl_lifecycle_state_machine_options_t,
}

unsafe extern "C-unwind" {
    // default_state_machine.h
    pub static rcl_lifecycle_configure_label: *const c_char;
    pub static rcl_lifecycle_cleanup_label: *const c_char;
    pub static rcl_lifecycle_activate_label: *const c_char;
    pub static rcl_lifecycle_deactivate_label: *const c_char;
    pub static rcl_lifecycle_shutdown_label: *const c_char;
    pub static rcl_lifecycle_transition_success_label: *const c_char;
    pub static rcl_lifecycle_transition_failure_label: *const c_char;
    pub static rcl_lifecycle_transition_error_label: *const c_char;
    pub fn rcl_lifecycle_init_default_state_machine(
        state_machine: *mut rcl_lifecycle_state_machine_t,
        allocator: *const rcl_allocator_t,
    ) -> rcl_ret_t;

    // rcl_lifecycle.h
    pub fn rcl_lifecycle_get_zero_initialized_state() -> rcl_lifecycle_state_t;
    pub fn rcl_lifecycle_state_init(
        state: *mut rcl_lifecycle_state_t,
        id: u8,
        label: *const c_char,
        allocator: *const rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_lifecycle_state_fini(
        state: *mut rcl_lifecycle_state_t,
        allocator: *const rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_lifecycle_get_zero_initialized_transition() -> rcl_lifecycle_transition_t;
    pub fn rcl_lifecycle_transition_init(
        transition: *mut rcl_lifecycle_transition_t,
        id: c_uint,
        label: *const c_char,
        start: *mut rcl_lifecycle_state_t,
        goal: *mut rcl_lifecycle_state_t,
        allocator: *const rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_lifecycle_transition_fini(
        transition: *mut rcl_lifecycle_transition_t,
        allocator: *const rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_lifecycle_get_default_state_machine_options() -> rcl_lifecycle_state_machine_options_t;
    pub fn rcl_lifecycle_get_zero_initialized_state_machine() -> rcl_lifecycle_state_machine_t;
    pub fn rcl_lifecycle_state_machine_init(
        state_machine: *mut rcl_lifecycle_state_machine_t,
        node_handle: *mut rcl_node_t,
        clock: *mut rcl_clock_t,
        ts_pub_notify: *const rosidl_message_type_support_t,
        ts_srv_change_state: *const rosidl_service_type_support_t,
        ts_srv_get_state: *const rosidl_service_type_support_t,
        ts_srv_get_available_states: *const rosidl_service_type_support_t,
        ts_srv_get_available_transitions: *const rosidl_service_type_support_t,
        ts_srv_get_transition_graph: *const rosidl_service_type_support_t,
        state_machine_options: *const rcl_lifecycle_state_machine_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_lifecycle_state_machine_fini(
        state_machine: *mut rcl_lifecycle_state_machine_t,
        node_handle: *mut rcl_node_t,
    ) -> rcl_ret_t;
    pub fn rcl_lifecycle_state_machine_is_initialized(
        state_machine: *const rcl_lifecycle_state_machine_t,
    ) -> rcl_ret_t;
    pub fn rcl_lifecycle_get_transition_by_id(
        state: *const rcl_lifecycle_state_t,
        id: u8,
    ) -> *const rcl_lifecycle_transition_t;
    pub fn rcl_lifecycle_get_transition_by_label(
        state: *const rcl_lifecycle_state_t,
        label: *const c_char,
    ) -> *const rcl_lifecycle_transition_t;
    pub fn rcl_lifecycle_get_transition_label_by_id(
        transition_map: *const rcl_lifecycle_transition_map_t,
        transition_id: u8,
    ) -> *const c_char;
    pub fn rcl_lifecycle_trigger_transition_by_id(
        state_machine: *mut rcl_lifecycle_state_machine_t,
        id: u8,
        publish_notification: bool,
    ) -> rcl_ret_t;
    pub fn rcl_lifecycle_trigger_transition_by_label(
        state_machine: *mut rcl_lifecycle_state_machine_t,
        label: *const c_char,
        publish_notification: bool,
    ) -> rcl_ret_t;
    pub fn rcl_print_state_machine(state_machine: *const rcl_lifecycle_state_machine_t);
    pub fn rcl_print_transition_map(transition_map: *const rcl_lifecycle_transition_map_t);

    // transition_map.h
    pub fn rcl_lifecycle_get_zero_initialized_transition_map() -> rcl_lifecycle_transition_map_t;
    pub fn rcl_lifecycle_transition_map_is_initialized(
        transition_map: *const rcl_lifecycle_transition_map_t,
    ) -> rcl_ret_t;
    pub fn rcl_lifecycle_transition_map_fini(
        transition_map: *mut rcl_lifecycle_transition_map_t,
        allocator: *const rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_lifecycle_register_state(
        transition_map: *mut rcl_lifecycle_transition_map_t,
        state: rcl_lifecycle_state_t,
        allocator: *const rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_lifecycle_register_transition(
        transition_map: *mut rcl_lifecycle_transition_map_t,
        transition: rcl_lifecycle_transition_t,
        allocator: *const rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_lifecycle_get_state(
        transition_map: *mut rcl_lifecycle_transition_map_t,
        state_id: c_uint,
    ) -> *mut rcl_lifecycle_state_t;
    pub fn rcl_lifecycle_get_transitions(
        transition_map: *mut rcl_lifecycle_transition_map_t,
        transition_id: c_uint,
    ) -> *mut rcl_lifecycle_transition_t;

    // lifecycle_msgs
    pub fn lifecycle_msgs__msg__TransitionEvent__init(
        msg: *mut lifecycle_msgs__msg__TransitionEvent,
    ) -> bool;
    pub fn lifecycle_msgs__msg__TransitionEvent__fini(
        msg: *mut lifecycle_msgs__msg__TransitionEvent,
    );

    // tracetools
    pub fn ros_trace_rcl_lifecycle_state_machine_init(
        node_handle: *const c_void,
        state_machine: *const c_void,
    );
    pub fn ros_trace_rcl_lifecycle_transition(
        state_machine: *const c_void,
        start_label: *const c_char,
        goal_label: *const c_char,
    );
}
