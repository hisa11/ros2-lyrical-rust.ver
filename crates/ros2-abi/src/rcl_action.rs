//! `rcl_action/*.h`
//!
//! 最後の2つの `*_impl_t` は非公開だが、上流のテストが直接のぞくので並びを上流に合わせる。
//!
//! c-include: target/upstream/rcl/rcl_action/src
//! c-headers: rcl_action/rcl_action.h ./rcl_action/action_client_impl.h ./rcl_action/action_server_impl.h
use core::ffi::{c_char, c_uint, c_void};

use crate::interfaces::builtin_interfaces__msg__Time;
use crate::rcl::*;
use crate::rcutils::*;
use crate::rmw::*;
use crate::rosidl::*;

pub const UUID_SIZE: usize = 16;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct unique_identifier_msgs__msg__UUID {
    pub uuid: [u8; UUID_SIZE],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct action_msgs__msg__GoalInfo {
    pub goal_id: unique_identifier_msgs__msg__UUID,
    pub stamp: builtin_interfaces__msg__Time,
}

impl action_msgs__msg__GoalInfo {
    pub const ZERO: Self = Self {
        goal_id: unique_identifier_msgs__msg__UUID { uuid: [0; UUID_SIZE] },
        stamp: builtin_interfaces__msg__Time { sec: 0, nanosec: 0 },
    };
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct action_msgs__msg__GoalStatus {
    pub goal_info: action_msgs__msg__GoalInfo,
    pub status: i8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct action_msgs__msg__GoalStatusArray {
    pub status_list: rosidl_message_sequence<action_msgs__msg__GoalStatus>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct action_msgs__srv__CancelGoal_Request {
    pub goal_info: action_msgs__msg__GoalInfo,
}

pub const action_msgs__srv__CancelGoal_Response__ERROR_NONE: i8 = 0;
pub const action_msgs__srv__CancelGoal_Response__ERROR_REJECTED: i8 = 1;
pub const action_msgs__srv__CancelGoal_Response__ERROR_UNKNOWN_GOAL_ID: i8 = 2;
pub const action_msgs__srv__CancelGoal_Response__ERROR_GOAL_TERMINATED: i8 = 3;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct action_msgs__srv__CancelGoal_Response {
    pub return_code: i8,
    pub goals_canceling: rosidl_message_sequence<action_msgs__msg__GoalInfo>,
}

pub type rcl_action_goal_info_t = action_msgs__msg__GoalInfo;
pub type rcl_action_goal_status_t = action_msgs__msg__GoalStatus;
pub type rcl_action_cancel_request_t = action_msgs__srv__CancelGoal_Request;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_action_goal_status_array_t {
    pub msg: action_msgs__msg__GoalStatusArray,
    pub allocator: rcl_allocator_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_action_cancel_response_t {
    pub msg: action_msgs__srv__CancelGoal_Response,
    pub allocator: rcl_allocator_t,
}

pub type rcl_action_goal_state_t = i8;
pub const GOAL_STATE_UNKNOWN: rcl_action_goal_state_t = 0;
pub const GOAL_STATE_ACCEPTED: rcl_action_goal_state_t = 1;
pub const GOAL_STATE_EXECUTING: rcl_action_goal_state_t = 2;
pub const GOAL_STATE_CANCELING: rcl_action_goal_state_t = 3;
pub const GOAL_STATE_SUCCEEDED: rcl_action_goal_state_t = 4;
pub const GOAL_STATE_CANCELED: rcl_action_goal_state_t = 5;
pub const GOAL_STATE_ABORTED: rcl_action_goal_state_t = 6;
pub const GOAL_STATE_NUM_STATES: usize = 7;

pub type rcl_action_goal_event_t = c_uint;
pub const GOAL_EVENT_EXECUTE: rcl_action_goal_event_t = 0;
pub const GOAL_EVENT_CANCEL_GOAL: rcl_action_goal_event_t = 1;
pub const GOAL_EVENT_SUCCEED: rcl_action_goal_event_t = 2;
pub const GOAL_EVENT_ABORT: rcl_action_goal_event_t = 3;
pub const GOAL_EVENT_CANCELED: rcl_action_goal_event_t = 4;
pub const GOAL_EVENT_NUM_EVENTS: rcl_action_goal_event_t = 5;

pub enum rcl_action_goal_handle_impl_t {}

pub const INVAILD_GOAL_TERMINAL_TIMESTAMP: rcl_time_point_value_t = -1;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_action_goal_handle_t {
    pub r#impl: *mut rcl_action_goal_handle_impl_t,
}

pub const rcl_action_qos_profile_status_default: rmw_qos_profile_t =
    rmw_qos_profile_t {
        depth: 1,
        durability: RMW_QOS_POLICY_DURABILITY_TRANSIENT_LOCAL,
        ..rmw_qos_profile_default
    };

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_action_client_t {
    pub r#impl: *mut rcl_action_client_impl_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_action_client_options_t {
    pub goal_service_qos: rmw_qos_profile_t,
    pub result_service_qos: rmw_qos_profile_t,
    pub cancel_service_qos: rmw_qos_profile_t,
    pub feedback_topic_qos: rmw_qos_profile_t,
    pub status_topic_qos: rmw_qos_profile_t,
    pub allocator: rcl_allocator_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_action_server_t {
    pub r#impl: *mut rcl_action_server_impl_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_action_server_options_t {
    pub goal_service_qos: rmw_qos_profile_t,
    pub cancel_service_qos: rmw_qos_profile_t,
    pub result_service_qos: rmw_qos_profile_t,
    pub feedback_topic_qos: rmw_qos_profile_t,
    pub status_topic_qos: rmw_qos_profile_t,
    pub allocator: rcl_allocator_t,
    pub result_timeout: rcl_duration_t,
}

/// c-name: struct rcl_action_client_impl_s
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_action_client_impl_t {
    pub goal_client: rcl_client_t,
    pub cancel_client: rcl_client_t,
    pub result_client: rcl_client_t,
    pub feedback_subscription: rcl_subscription_t,
    pub status_subscription: rcl_subscription_t,
    pub options: rcl_action_client_options_t,
    pub remapped_action_name: *mut c_char,
    pub wait_set_goal_client_index: usize,
    pub wait_set_cancel_client_index: usize,
    pub wait_set_result_client_index: usize,
    pub wait_set_feedback_subscription_index: usize,
    pub wait_set_status_subscription_index: usize,
    pub type_hash: rosidl_type_hash_t,
    /// 購読側の絞り込みを使うのをやめたか。対象のゴールが多すぎるときと、設定に失敗したときに立てる。
    pub disable_feedback_sub_cft: bool,
}

/// c-name: struct rcl_action_server_impl_s
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_action_server_impl_t {
    pub goal_service: rcl_service_t,
    pub cancel_service: rcl_service_t,
    pub result_service: rcl_service_t,
    pub feedback_publisher: rcl_publisher_t,
    pub status_publisher: rcl_publisher_t,
    pub expire_timer: rcl_timer_t,
    pub goal_expire_callback: rcl_event_callback_with_data_t,
    pub remapped_action_name: *mut c_char,
    pub owns_expire_timer: bool,
    pub options: rcl_action_server_options_t,
    pub goal_handles: *mut *mut rcl_action_goal_handle_t,
    pub num_goal_handles: usize,
    pub clock: *mut rcl_clock_t,
    pub wait_set_goal_service_index: usize,
    pub wait_set_cancel_service_index: usize,
    pub wait_set_result_service_index: usize,
    pub wait_set_expire_timer_index: usize,
    pub type_hash: rosidl_type_hash_t,
}

unsafe extern "C" {
    // rcl_action/action_client.h
    pub fn rcl_action_get_zero_initialized_client() -> rcl_action_client_t;
    pub fn rcl_action_client_init(
        action_client: *mut rcl_action_client_t,
        node: *mut rcl_node_t,
        type_support: *const rosidl_action_type_support_t,
        action_name: *const c_char,
        options: *const rcl_action_client_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_client_fini(
        action_client: *mut rcl_action_client_t,
        node: *mut rcl_node_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_client_get_default_options() -> rcl_action_client_options_t;
    pub fn rcl_action_server_is_available(
        node: *const rcl_node_t,
        client: *const rcl_action_client_t,
        is_available: *mut bool,
    ) -> rcl_ret_t;
    pub fn rcl_action_send_goal_request(
        action_client: *const rcl_action_client_t,
        ros_goal_request: *const c_void,
        sequence_number: *mut i64,
    ) -> rcl_ret_t;
    pub fn rcl_action_take_goal_response(
        action_client: *const rcl_action_client_t,
        response_header: *mut rmw_request_id_t,
        ros_goal_response: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_take_feedback(
        action_client: *const rcl_action_client_t,
        ros_feedback: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_take_status(
        action_client: *const rcl_action_client_t,
        ros_status_array: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_send_result_request(
        action_client: *const rcl_action_client_t,
        ros_result_request: *const c_void,
        sequence_number: *mut i64,
    ) -> rcl_ret_t;
    pub fn rcl_action_take_result_response(
        action_client: *const rcl_action_client_t,
        response_header: *mut rmw_request_id_t,
        ros_result: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_send_cancel_request(
        action_client: *const rcl_action_client_t,
        ros_cancel_request: *const c_void,
        sequence_number: *mut i64,
    ) -> rcl_ret_t;
    pub fn rcl_action_take_cancel_response(
        action_client: *const rcl_action_client_t,
        response_header: *mut rmw_request_id_t,
        ros_cancel_response: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_client_get_action_name(
        action_client: *const rcl_action_client_t,
    ) -> *const c_char;
    pub fn rcl_action_client_get_options(
        action_client: *const rcl_action_client_t,
    ) -> *const rcl_action_client_options_t;
    pub fn rcl_action_client_is_valid(action_client: *const rcl_action_client_t) -> bool;
    pub fn rcl_action_client_configure_action_introspection(
        action_client: *mut rcl_action_client_t,
        node: *mut rcl_node_t,
        clock: *mut rcl_clock_t,
        type_support: *const rosidl_action_type_support_t,
        publisher_options: rcl_publisher_options_t,
        introspection_state: rcl_service_introspection_state_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_client_configure_feedback_subscription_filter_add_goal_id(
        action_client: *const rcl_action_client_t,
        goal_id_array: *const u8,
        array_size: usize,
    ) -> rcl_ret_t;
    pub fn rcl_action_client_configure_feedback_subscription_filter_remove_goal_id(
        action_client: *const rcl_action_client_t,
        goal_id_array: *const u8,
        array_size: usize,
    ) -> rcl_ret_t;
    pub fn rcl_action_client_set_goal_client_callback(
        action_client: *const rcl_action_client_t,
        callback: rcl_event_callback_t,
        user_data: *const c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_client_set_cancel_client_callback(
        action_client: *const rcl_action_client_t,
        callback: rcl_event_callback_t,
        user_data: *const c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_client_set_result_client_callback(
        action_client: *const rcl_action_client_t,
        callback: rcl_event_callback_t,
        user_data: *const c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_client_set_feedback_subscription_callback(
        action_client: *const rcl_action_client_t,
        callback: rcl_event_callback_t,
        user_data: *const c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_client_set_status_subscription_callback(
        action_client: *const rcl_action_client_t,
        callback: rcl_event_callback_t,
        user_data: *const c_void,
    ) -> rcl_ret_t;

    // rcl_action/action_server.h
    pub fn rcl_action_get_zero_initialized_server() -> rcl_action_server_t;
    pub fn rcl_action_server_init2(
        action_server: *mut rcl_action_server_t,
        node: *mut rcl_node_t,
        expire_timer: *const rcl_timer_t,
        type_support: *const rosidl_action_type_support_t,
        action_name: *const c_char,
        options: *const rcl_action_server_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_server_init(
        action_server: *mut rcl_action_server_t,
        node: *mut rcl_node_t,
        clock: *mut rcl_clock_t,
        type_support: *const rosidl_action_type_support_t,
        action_name: *const c_char,
        options: *const rcl_action_server_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_server_fini(
        action_server: *mut rcl_action_server_t,
        node: *mut rcl_node_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_server_get_default_options() -> rcl_action_server_options_t;
    pub fn rcl_action_take_goal_request(
        action_server: *const rcl_action_server_t,
        request_header: *mut rmw_request_id_t,
        ros_goal_request: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_send_goal_response(
        action_server: *const rcl_action_server_t,
        response_header: *mut rmw_request_id_t,
        ros_goal_response: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_accept_new_goal(
        action_server: *mut rcl_action_server_t,
        goal_info: *const rcl_action_goal_info_t,
    ) -> *mut rcl_action_goal_handle_t;
    pub fn rcl_action_publish_feedback(
        action_server: *const rcl_action_server_t,
        ros_feedback: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_get_goal_status_array(
        action_server: *const rcl_action_server_t,
        status_message: *mut rcl_action_goal_status_array_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_publish_status(
        action_server: *const rcl_action_server_t,
        status_message: *const c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_take_result_request(
        action_server: *const rcl_action_server_t,
        request_header: *mut rmw_request_id_t,
        ros_result_request: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_send_result_response(
        action_server: *const rcl_action_server_t,
        response_header: *mut rmw_request_id_t,
        ros_result_response: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_expire_goals(
        action_server: *const rcl_action_server_t,
        expired_goals: *mut rcl_action_goal_info_t,
        expired_goals_capacity: usize,
        num_expired: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_action_notify_goal_done(action_server: *const rcl_action_server_t) -> rcl_ret_t;
    pub fn rcl_action_take_cancel_request(
        action_server: *const rcl_action_server_t,
        request_header: *mut rmw_request_id_t,
        ros_cancel_request: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_process_cancel_request(
        action_server: *const rcl_action_server_t,
        cancel_request: *const rcl_action_cancel_request_t,
        cancel_response: *mut rcl_action_cancel_response_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_send_cancel_response(
        action_server: *const rcl_action_server_t,
        response_header: *mut rmw_request_id_t,
        ros_cancel_response: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_server_get_action_name(
        action_server: *const rcl_action_server_t,
    ) -> *const c_char;
    pub fn rcl_action_server_get_options(
        action_server: *const rcl_action_server_t,
    ) -> *const rcl_action_server_options_t;
    pub fn rcl_action_server_get_goal_handles(
        action_server: *const rcl_action_server_t,
        goal_handles: *mut *mut *mut rcl_action_goal_handle_t,
        num_goals: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_action_server_goal_exists(
        action_server: *const rcl_action_server_t,
        goal_info: *const rcl_action_goal_info_t,
    ) -> bool;
    pub fn rcl_action_server_is_valid(action_server: *const rcl_action_server_t) -> bool;
    pub fn rcl_action_server_is_valid_except_context(
        action_server: *const rcl_action_server_t,
    ) -> bool;
    pub fn rcl_action_server_configure_action_introspection(
        action_server: *mut rcl_action_server_t,
        node: *mut rcl_node_t,
        clock: *mut rcl_clock_t,
        type_support: *const rosidl_action_type_support_t,
        publisher_options: rcl_publisher_options_t,
        introspection_state: rcl_service_introspection_state_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_server_set_expired_event_callback(
        action_server: *const rcl_action_server_t,
        callback: rcl_event_callback_t,
        user_data: *const c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_server_set_goal_service_callback(
        action_server: *const rcl_action_server_t,
        callback: rcl_event_callback_t,
        user_data: *const c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_server_set_cancel_service_callback(
        action_server: *const rcl_action_server_t,
        callback: rcl_event_callback_t,
        user_data: *const c_void,
    ) -> rcl_ret_t;
    pub fn rcl_action_server_set_result_service_callback(
        action_server: *const rcl_action_server_t,
        callback: rcl_event_callback_t,
        user_data: *const c_void,
    ) -> rcl_ret_t;

    // rcl_action/goal_handle.h
    pub fn rcl_action_get_zero_initialized_goal_handle() -> rcl_action_goal_handle_t;
    pub fn rcl_action_goal_handle_init(
        goal_handle: *mut rcl_action_goal_handle_t,
        goal_info: *const rcl_action_goal_info_t,
        allocator: rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_goal_handle_fini(goal_handle: *mut rcl_action_goal_handle_t) -> rcl_ret_t;
    pub fn rcl_action_update_goal_state(
        goal_handle: *mut rcl_action_goal_handle_t,
        goal_event: rcl_action_goal_event_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_goal_handle_get_info(
        goal_handle: *const rcl_action_goal_handle_t,
        goal_info: *mut rcl_action_goal_info_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_goal_handle_get_status(
        goal_handle: *const rcl_action_goal_handle_t,
        status: *mut rcl_action_goal_state_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_goal_handle_get_goal_terminal_timestamp(
        goal_handle: *const rcl_action_goal_handle_t,
        timestamp: *mut rcl_time_point_value_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_goal_handle_is_active(goal_handle: *const rcl_action_goal_handle_t) -> bool;
    pub fn rcl_action_goal_handle_is_cancelable(
        goal_handle: *const rcl_action_goal_handle_t,
    ) -> bool;
    pub fn rcl_action_goal_handle_is_abortable(
        goal_handle: *const rcl_action_goal_handle_t,
    ) -> bool;
    pub fn rcl_action_goal_handle_is_valid(goal_handle: *const rcl_action_goal_handle_t) -> bool;

    // rcl_action/goal_state_machine.h
    pub fn rcl_action_transition_goal_state(
        state: rcl_action_goal_state_t,
        event: rcl_action_goal_event_t,
    ) -> rcl_action_goal_state_t;

    // rcl_action/graph.h
    pub fn rcl_action_get_client_names_and_types_by_node(
        node: *const rcl_node_t,
        allocator: *mut rcl_allocator_t,
        node_name: *const c_char,
        node_namespace: *const c_char,
        action_names_and_types: *mut rcl_names_and_types_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_get_server_names_and_types_by_node(
        node: *const rcl_node_t,
        allocator: *mut rcl_allocator_t,
        node_name: *const c_char,
        node_namespace: *const c_char,
        action_names_and_types: *mut rcl_names_and_types_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_get_names_and_types(
        node: *const rcl_node_t,
        allocator: *mut rcl_allocator_t,
        action_names_and_types: *mut rcl_names_and_types_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_count_clients(
        node: *const rcl_node_t,
        action_name: *const c_char,
        count: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_action_count_servers(
        node: *const rcl_node_t,
        action_name: *const c_char,
        count: *mut usize,
    ) -> rcl_ret_t;

    // rcl_action/names.h
    pub fn rcl_action_get_goal_service_name(
        action_name: *const c_char,
        allocator: rcl_allocator_t,
        goal_service_name: *mut *mut c_char,
    ) -> rcl_ret_t;
    pub fn rcl_action_get_cancel_service_name(
        action_name: *const c_char,
        allocator: rcl_allocator_t,
        cancel_service_name: *mut *mut c_char,
    ) -> rcl_ret_t;
    pub fn rcl_action_get_result_service_name(
        action_name: *const c_char,
        allocator: rcl_allocator_t,
        result_service_name: *mut *mut c_char,
    ) -> rcl_ret_t;
    pub fn rcl_action_get_feedback_topic_name(
        action_name: *const c_char,
        allocator: rcl_allocator_t,
        feedback_topic_name: *mut *mut c_char,
    ) -> rcl_ret_t;
    pub fn rcl_action_get_status_topic_name(
        action_name: *const c_char,
        allocator: rcl_allocator_t,
        status_topic_name: *mut *mut c_char,
    ) -> rcl_ret_t;

    // rcl_action/types.h
    pub fn rcl_action_get_zero_initialized_goal_info() -> rcl_action_goal_info_t;
    pub fn rcl_action_get_zero_initialized_goal_status_array() -> rcl_action_goal_status_array_t;
    pub fn rcl_action_get_zero_initialized_cancel_request() -> rcl_action_cancel_request_t;
    pub fn rcl_action_get_zero_initialized_cancel_response() -> rcl_action_cancel_response_t;
    pub fn rcl_action_goal_status_array_init(
        status_array: *mut rcl_action_goal_status_array_t,
        num_status: usize,
        allocator: rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_goal_status_array_fini(
        status_array: *mut rcl_action_goal_status_array_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_cancel_response_init(
        cancel_response: *mut rcl_action_cancel_response_t,
        num_goals_canceling: usize,
        allocator: rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_action_cancel_response_fini(
        cancel_response: *mut rcl_action_cancel_response_t,
    ) -> rcl_ret_t;

    // rcl_action/wait.h
    pub fn rcl_action_wait_set_add_action_client(
        wait_set: *mut rcl_wait_set_t,
        action_client: *const rcl_action_client_t,
        client_index: *mut usize,
        subscription_index: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_action_wait_set_add_action_server(
        wait_set: *mut rcl_wait_set_t,
        action_server: *const rcl_action_server_t,
        service_index: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_action_client_wait_set_get_num_entities(
        action_client: *const rcl_action_client_t,
        num_subscriptions: *mut usize,
        num_guard_conditions: *mut usize,
        num_timers: *mut usize,
        num_clients: *mut usize,
        num_services: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_action_server_wait_set_get_num_entities(
        action_server: *const rcl_action_server_t,
        num_subscriptions: *mut usize,
        num_guard_conditions: *mut usize,
        num_timers: *mut usize,
        num_clients: *mut usize,
        num_services: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_action_client_wait_set_get_entities_ready(
        wait_set: *const rcl_wait_set_t,
        action_client: *const rcl_action_client_t,
        is_feedback_ready: *mut bool,
        is_status_ready: *mut bool,
        is_goal_response_ready: *mut bool,
        is_cancel_response_ready: *mut bool,
        is_result_response_ready: *mut bool,
    ) -> rcl_ret_t;
    pub fn rcl_action_server_wait_set_get_entities_ready(
        wait_set: *const rcl_wait_set_t,
        action_server: *const rcl_action_server_t,
        is_goal_request_ready: *mut bool,
        is_cancel_request_ready: *mut bool,
        is_result_request_ready: *mut bool,
        is_goal_expired: *mut bool,
    ) -> rcl_ret_t;
}

// 公開しないシンボル。定義側は `hidden!` で動的シンボル表から外す。
unsafe extern "C" {
    pub static goal_state_descriptions: [*const c_char; GOAL_STATE_NUM_STATES];
    pub static goal_event_descriptions: [*const c_char; GOAL_EVENT_NUM_EVENTS as usize + 1];
    pub fn rcl_action_goal_handle_set_goal_terminal_timestamp(
        goal_handle: *const rcl_action_goal_handle_t,
        timestamp: rcl_time_point_value_t,
    ) -> rcl_ret_t;
}
