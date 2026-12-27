//! `rcl/*.h`
//!
//! c-headers: rcl/arguments.h rcl/client.h rcl/context.h rcl/discovery_options.h rcl/domain_id.h rcl/dynamic_message_type_support.h
//! c-headers: rcl/event.h rcl/event_callback.h rcl/expand_topic_name.h rcl/graph.h rcl/guard_condition.h rcl/init.h
//! c-headers: rcl/init_options.h rcl/lexer.h rcl/lexer_lookahead.h rcl/log_level.h rcl/logging.h rcl/logging_rosout.h
//! c-headers: rcl/network_flow_endpoints.h rcl/node.h rcl/node_options.h rcl/node_type_cache.h rcl/publisher.h rcl/remap.h
//! c-headers: rcl/security.h rcl/service.h rcl/service_introspection.h rcl/subscription.h rcl/time.h rcl/timer.h
//! c-headers: rcl/type_hash.h rcl/validate_topic_name.h rcl/wait.h
use core::ffi::{CStr, VaList, c_char, c_int, c_uint, c_void};

use crate::interfaces::*;
use crate::rcl_impl::*;
use crate::rcl_yaml_param_parser::rcl_params_t;
use crate::rcutils::*;
use crate::rmw::*;
use crate::rosidl::*;

pub type rcl_ret_t = rmw_ret_t;
pub type rcl_allocator_t = rcutils_allocator_t;
pub type rcl_serialized_message_t = rmw_serialized_message_t;
/// 実体は `enum RCUTILS_LOG_SEVERITY`
pub type rcl_log_severity_t = c_int;
pub type rcl_context_instance_id_t = u64;
pub type rcl_event_callback_t = rmw_event_callback_t;
pub type rcl_names_and_types_t = rmw_names_and_types_t;
pub type rcl_topic_endpoint_info_t = rmw_topic_endpoint_info_t;
pub type rcl_topic_endpoint_info_array_t = rmw_topic_endpoint_info_array_t;
pub type rcl_service_endpoint_info_t = rmw_service_endpoint_info_t;
pub type rcl_service_endpoint_info_array_t = rmw_service_endpoint_info_array_t;
pub type rcl_network_flow_endpoint_array_t = rmw_network_flow_endpoint_array_t;
pub type rcl_time_point_value_t = rcutils_time_point_value_t;
pub type rcl_duration_value_t = rcutils_duration_value_t;
pub type rcl_jump_callback_t = Option<
    unsafe extern "C-unwind" fn(
        time_jump: *const rcl_time_jump_t,
        before_jump: bool,
        user_data: *mut c_void,
    ),
>;
pub type rcl_timer_callback_t = Option<
    unsafe extern "C-unwind" fn(timer: *mut rcl_timer_t, last_call_time: i64, callback_data: usize),
>;
pub const RCL_DEFAULT_DOMAIN_ID: usize = RMW_DEFAULT_DOMAIN_ID;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_arguments_t {
    pub r#impl: *mut rcl_arguments_impl_t,
}

pub const RCL_ROS_ARGS_FLAG: &CStr = c"--ros-args";
pub const RCL_ROS_ARGS_EXPLICIT_END_TOKEN: &CStr = c"--";
pub const RCL_PARAM_FLAG: &CStr = c"--param";
pub const RCL_SHORT_PARAM_FLAG: &CStr = c"-p";
pub const RCL_PARAM_FILE_FLAG: &CStr = c"--params-file";
pub const RCL_REMAP_FLAG: &CStr = c"--remap";
pub const RCL_SHORT_REMAP_FLAG: &CStr = c"-r";
pub const RCL_ENCLAVE_FLAG: &CStr = c"--enclave";
pub const RCL_SHORT_ENCLAVE_FLAG: &CStr = c"-e";
pub const RCL_LOG_LEVEL_FLAG: &CStr = c"--log-level";
pub const RCL_EXTERNAL_LOG_FILE_NAME_PREFIX: &CStr = c"--log-file-name";
pub const RCL_EXTERNAL_LOG_CONFIG_FLAG: &CStr = c"--log-config-file";
pub const RCL_LOG_STDOUT_FLAG_SUFFIX: &CStr = c"stdout-logs";
pub const RCL_LOG_ROSOUT_FLAG_SUFFIX: &CStr = c"rosout-logs";
pub const RCL_LOG_EXT_LIB_FLAG_SUFFIX: &CStr = c"external-lib-logs";
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_client_t {
    pub r#impl: *mut rcl_client_impl_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_client_options_t {
    pub qos: rmw_qos_profile_t,
    pub allocator: rcl_allocator_t,
}

/// `instance_id_storage` は `atomic_uint_least64_t` として使われる。
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_context_t {
    pub global_arguments: rcl_arguments_t,
    pub r#impl: *mut rcl_context_impl_t,
    pub instance_id_storage: u64,
}

pub type rcl_publisher_event_type_t = c_uint;
pub const RCL_PUBLISHER_OFFERED_DEADLINE_MISSED: rcl_publisher_event_type_t = 0;
pub const RCL_PUBLISHER_LIVELINESS_LOST: rcl_publisher_event_type_t = 1;
pub const RCL_PUBLISHER_OFFERED_INCOMPATIBLE_QOS: rcl_publisher_event_type_t = 2;
pub const RCL_PUBLISHER_INCOMPATIBLE_TYPE: rcl_publisher_event_type_t = 3;
pub const RCL_PUBLISHER_MATCHED: rcl_publisher_event_type_t = 4;

pub type rcl_subscription_event_type_t = c_uint;
pub const RCL_SUBSCRIPTION_REQUESTED_DEADLINE_MISSED: rcl_subscription_event_type_t = 0;
pub const RCL_SUBSCRIPTION_LIVELINESS_CHANGED: rcl_subscription_event_type_t = 1;
pub const RCL_SUBSCRIPTION_REQUESTED_INCOMPATIBLE_QOS: rcl_subscription_event_type_t = 2;
pub const RCL_SUBSCRIPTION_MESSAGE_LOST: rcl_subscription_event_type_t = 3;
pub const RCL_SUBSCRIPTION_INCOMPATIBLE_TYPE: rcl_subscription_event_type_t = 4;
pub const RCL_SUBSCRIPTION_MATCHED: rcl_subscription_event_type_t = 5;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_event_t {
    pub r#impl: *mut rcl_event_impl_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_event_callback_with_data_t {
    pub callback: rcl_event_callback_t,
    pub user_data: *const c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_guard_condition_t {
    pub context: *mut rcl_context_t,
    pub r#impl: *mut rcl_guard_condition_impl_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_guard_condition_options_t {
    pub allocator: rcl_allocator_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_init_options_t {
    pub r#impl: *mut rcl_init_options_impl_t,
}

pub type rcl_lexeme_t = c_uint;
pub const RCL_LEXEME_NONE: rcl_lexeme_t = 0;
pub const RCL_LEXEME_EOF: rcl_lexeme_t = 1;
pub const RCL_LEXEME_TILDE_SLASH: rcl_lexeme_t = 2;
pub const RCL_LEXEME_URL_SERVICE: rcl_lexeme_t = 3;
pub const RCL_LEXEME_URL_TOPIC: rcl_lexeme_t = 4;
pub const RCL_LEXEME_COLON: rcl_lexeme_t = 5;
pub const RCL_LEXEME_NODE: rcl_lexeme_t = 6;
pub const RCL_LEXEME_NS: rcl_lexeme_t = 7;
pub const RCL_LEXEME_SEPARATOR: rcl_lexeme_t = 8;
pub const RCL_LEXEME_BR1: rcl_lexeme_t = 9;
pub const RCL_LEXEME_BR2: rcl_lexeme_t = 10;
pub const RCL_LEXEME_BR3: rcl_lexeme_t = 11;
pub const RCL_LEXEME_BR4: rcl_lexeme_t = 12;
pub const RCL_LEXEME_BR5: rcl_lexeme_t = 13;
pub const RCL_LEXEME_BR6: rcl_lexeme_t = 14;
pub const RCL_LEXEME_BR7: rcl_lexeme_t = 15;
pub const RCL_LEXEME_BR8: rcl_lexeme_t = 16;
pub const RCL_LEXEME_BR9: rcl_lexeme_t = 17;
pub const RCL_LEXEME_TOKEN: rcl_lexeme_t = 18;
pub const RCL_LEXEME_FORWARD_SLASH: rcl_lexeme_t = 19;
pub const RCL_LEXEME_WILD_ONE: rcl_lexeme_t = 20;
pub const RCL_LEXEME_WILD_MULTI: rcl_lexeme_t = 21;
pub const RCL_LEXEME_DOT: rcl_lexeme_t = 22;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_lexer_lookahead2_t {
    pub r#impl: *mut rcl_lexer_lookahead2_impl_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_logger_setting_t {
    pub name: *const c_char,
    pub level: rcl_log_severity_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_log_levels_t {
    pub default_logger_level: rcl_log_severity_t,
    pub logger_settings: *mut rcl_logger_setting_t,
    pub num_logger_settings: usize,
    pub capacity_logger_settings: usize,
    pub allocator: rcl_allocator_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_node_t {
    pub context: *mut rcl_context_t,
    pub r#impl: *mut rcl_node_impl_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_node_options_t {
    pub allocator: rcl_allocator_t,
    pub use_global_arguments: bool,
    pub arguments: rcl_arguments_t,
    pub enable_rosout: bool,
    pub rosout_qos: rmw_qos_profile_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_type_info_t {
    pub type_description: *mut type_description_interfaces__msg__TypeDescription,
    pub type_sources: *mut type_description_interfaces__msg__TypeSource__Sequence,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_publisher_t {
    pub r#impl: *mut rcl_publisher_impl_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_publisher_options_t {
    pub qos: rmw_qos_profile_t,
    pub allocator: rcl_allocator_t,
    pub rmw_publisher_options: rmw_publisher_options_t,
    pub disable_loaned_message: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_remap_t {
    pub r#impl: *mut rcl_remap_impl_t,
}

pub const RMW_IMPLEMENTATION_ENV_VAR_NAME: &CStr = c"RMW_IMPLEMENTATION";
pub const RCL_ASSERT_RMW_ID_MATCHES_ENV_VAR_NAME: &CStr = c"RCL_ASSERT_RMW_ID_MATCHES";
pub const ROS_SECURITY_ENCLAVE_OVERRIDE: &CStr = c"ROS_SECURITY_ENCLAVE_OVERRIDE";
pub const ROS_SECURITY_KEYSTORE_VAR_NAME: &CStr = c"ROS_SECURITY_KEYSTORE";
pub const ROS_SECURITY_STRATEGY_VAR_NAME: &CStr = c"ROS_SECURITY_STRATEGY";
pub const ROS_SECURITY_ENABLE_VAR_NAME: &CStr = c"ROS_SECURITY_ENABLE";
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_service_t {
    pub r#impl: *mut rcl_service_impl_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_service_options_t {
    pub qos: rmw_qos_profile_t,
    pub allocator: rcl_allocator_t,
}

pub type rcl_service_introspection_state_t = c_uint;
pub const RCL_SERVICE_INTROSPECTION_OFF: rcl_service_introspection_state_t = 0;
pub const RCL_SERVICE_INTROSPECTION_METADATA: rcl_service_introspection_state_t = 1;
pub const RCL_SERVICE_INTROSPECTION_CONTENTS: rcl_service_introspection_state_t = 2;

pub const RCL_SERVICE_INTROSPECTION_TOPIC_POSTFIX: &CStr = c"/_service_event";
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_subscription_t {
    pub r#impl: *mut rcl_subscription_impl_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_subscription_options_t {
    pub qos: rmw_qos_profile_t,
    pub allocator: rcl_allocator_t,
    pub rmw_subscription_options: rmw_subscription_options_t,
    pub disable_loaned_message: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_subscription_content_filter_options_t {
    pub rmw_subscription_content_filter_options: rmw_subscription_content_filter_options_t,
}

pub type rcl_clock_type_t = c_uint;
pub const RCL_CLOCK_UNINITIALIZED: rcl_clock_type_t = 0;
pub const RCL_ROS_TIME: rcl_clock_type_t = 1;
pub const RCL_SYSTEM_TIME: rcl_clock_type_t = 2;
pub const RCL_STEADY_TIME: rcl_clock_type_t = 3;

pub type rcl_clock_change_t = c_uint;
pub const RCL_ROS_TIME_NO_CHANGE: rcl_clock_change_t = 1;
pub const RCL_ROS_TIME_ACTIVATED: rcl_clock_change_t = 2;
pub const RCL_ROS_TIME_DEACTIVATED: rcl_clock_change_t = 3;
pub const RCL_SYSTEM_TIME_NO_CHANGE: rcl_clock_change_t = 4;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_duration_t {
    pub nanoseconds: rcl_duration_value_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_time_jump_t {
    pub clock_change: rcl_clock_change_t,
    pub delta: rcl_duration_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_jump_threshold_t {
    pub on_clock_change: bool,
    pub min_forward: rcl_duration_t,
    pub min_backward: rcl_duration_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_jump_callback_info_t {
    pub callback: rcl_jump_callback_t,
    pub threshold: rcl_jump_threshold_t,
    pub user_data: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_clock_t {
    pub r#type: rcl_clock_type_t,
    pub jump_callbacks: *mut rcl_jump_callback_info_t,
    pub num_jump_callbacks: usize,
    pub get_now: Option<
        unsafe extern "C-unwind" fn(
            data: *mut c_void,
            now: *mut rcl_time_point_value_t,
        ) -> rcl_ret_t,
    >,
    pub data: *mut c_void,
    pub allocator: rcl_allocator_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_time_point_t {
    pub nanoseconds: rcl_time_point_value_t,
    pub clock_type: rcl_clock_type_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_timer_t {
    pub r#impl: *mut rcl_timer_impl_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_timer_on_reset_callback_data_t {
    pub on_reset_callback: rcl_event_callback_t,
    pub user_data: *const c_void,
    pub reset_counter: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_timer_call_info_t {
    pub expected_call_time: rcl_time_point_value_t,
    pub actual_call_time: rcl_time_point_value_t,
}

pub const RCL_RET_OK: rcl_ret_t = RMW_RET_OK;
pub const RCL_RET_ERROR: rcl_ret_t = RMW_RET_ERROR;
pub const RCL_RET_TIMEOUT: rcl_ret_t = RMW_RET_TIMEOUT;
pub const RCL_RET_BAD_ALLOC: rcl_ret_t = RMW_RET_BAD_ALLOC;
pub const RCL_RET_INVALID_ARGUMENT: rcl_ret_t = RMW_RET_INVALID_ARGUMENT;
pub const RCL_RET_UNSUPPORTED: rcl_ret_t = RMW_RET_UNSUPPORTED;
pub const RCL_RET_ALREADY_INIT: rcl_ret_t = 100;
pub const RCL_RET_NOT_INIT: rcl_ret_t = 101;
pub const RCL_RET_MISMATCHED_RMW_ID: rcl_ret_t = 102;
pub const RCL_RET_TOPIC_NAME_INVALID: rcl_ret_t = 103;
pub const RCL_RET_SERVICE_NAME_INVALID: rcl_ret_t = 104;
pub const RCL_RET_UNKNOWN_SUBSTITUTION: rcl_ret_t = 105;
pub const RCL_RET_ALREADY_SHUTDOWN: rcl_ret_t = 106;
pub const RCL_RET_NOT_FOUND: rcl_ret_t = 107;
pub const RCL_RET_NODE_INVALID: rcl_ret_t = 200;
pub const RCL_RET_NODE_INVALID_NAME: rcl_ret_t = 201;
pub const RCL_RET_NODE_INVALID_NAMESPACE: rcl_ret_t = 202;
pub const RCL_RET_NODE_NAME_NON_EXISTENT: rcl_ret_t = 203;
pub const RCL_RET_PUBLISHER_INVALID: rcl_ret_t = 300;
pub const RCL_RET_SUBSCRIPTION_INVALID: rcl_ret_t = 400;
pub const RCL_RET_SUBSCRIPTION_TAKE_FAILED: rcl_ret_t = 401;
pub const RCL_RET_CLIENT_INVALID: rcl_ret_t = 500;
pub const RCL_RET_CLIENT_TAKE_FAILED: rcl_ret_t = 501;
pub const RCL_RET_SERVICE_INVALID: rcl_ret_t = 600;
pub const RCL_RET_SERVICE_TAKE_FAILED: rcl_ret_t = 601;
pub const RCL_RET_TIMER_INVALID: rcl_ret_t = 800;
pub const RCL_RET_TIMER_CANCELED: rcl_ret_t = 801;
pub const RCL_RET_WAIT_SET_INVALID: rcl_ret_t = 900;
pub const RCL_RET_WAIT_SET_EMPTY: rcl_ret_t = 901;
pub const RCL_RET_WAIT_SET_FULL: rcl_ret_t = 902;
pub const RCL_RET_INVALID_REMAP_RULE: rcl_ret_t = 1001;
pub const RCL_RET_WRONG_LEXEME: rcl_ret_t = 1002;
pub const RCL_RET_INVALID_ROS_ARGS: rcl_ret_t = 1003;
pub const RCL_RET_INVALID_PARAM_RULE: rcl_ret_t = 1010;
pub const RCL_RET_INVALID_LOG_LEVEL_RULE: rcl_ret_t = 1020;
pub const RCL_RET_EVENT_INVALID: rcl_ret_t = 2000;
pub const RCL_RET_EVENT_TAKE_FAILED: rcl_ret_t = 2001;
pub const RCL_RET_LIFECYCLE_STATE_REGISTERED: rcl_ret_t = 3000;
pub const RCL_RET_LIFECYCLE_STATE_NOT_REGISTERED: rcl_ret_t = 3001;
pub const RCL_RET_ACTION_NAME_INVALID: rcl_ret_t = 4000;
pub const RCL_RET_ACTION_NOT_TERMINATED_YET: rcl_ret_t = 4001;
pub const RCL_RET_ACTION_GOAL_ACCEPTED: rcl_ret_t = 4100;
pub const RCL_RET_ACTION_GOAL_REJECTED: rcl_ret_t = 4101;
pub const RCL_RET_ACTION_CLIENT_INVALID: rcl_ret_t = 4102;
pub const RCL_RET_ACTION_CLIENT_TAKE_FAILED: rcl_ret_t = 4103;
pub const RCL_RET_ACTION_SERVER_INVALID: rcl_ret_t = 4200;
pub const RCL_RET_ACTION_SERVER_TAKE_FAILED: rcl_ret_t = 4201;
pub const RCL_RET_ACTION_GOAL_HANDLE_INVALID: rcl_ret_t = 4300;
pub const RCL_RET_ACTION_GOAL_EVENT_INVALID: rcl_ret_t = 4301;
pub const RCL_ENCLAVE_NAME_VALID: c_int = RMW_NAMESPACE_VALID;
pub const RCL_ENCLAVE_NAME_INVALID_IS_EMPTY_STRING: c_int = RMW_NAMESPACE_INVALID_IS_EMPTY_STRING;
pub const RCL_ENCLAVE_NAME_INVALID_NOT_ABSOLUTE: c_int = RMW_NAMESPACE_INVALID_NOT_ABSOLUTE;
pub const RCL_ENCLAVE_NAME_INVALID_ENDS_WITH_FORWARD_SLASH: c_int =
    RMW_NAMESPACE_INVALID_ENDS_WITH_FORWARD_SLASH;
pub const RCL_ENCLAVE_NAME_INVALID_CONTAINS_UNALLOWED_CHARACTERS: c_int =
    RMW_NAMESPACE_INVALID_CONTAINS_UNALLOWED_CHARACTERS;
pub const RCL_ENCLAVE_NAME_INVALID_CONTAINS_REPEATED_FORWARD_SLASH: c_int =
    RMW_NAMESPACE_INVALID_CONTAINS_REPEATED_FORWARD_SLASH;
pub const RCL_ENCLAVE_NAME_INVALID_NAME_TOKEN_STARTS_WITH_NUMBER: c_int =
    RMW_NAMESPACE_INVALID_NAME_TOKEN_STARTS_WITH_NUMBER;
pub const RCL_ENCLAVE_NAME_INVALID_TOO_LONG: c_int = RMW_NAMESPACE_INVALID_TOO_LONG;
pub const RCL_ENCLAVE_NAME_MAX_LENGTH: usize = RMW_NODE_NAME_MAX_NAME_LENGTH;
pub const RCL_TOPIC_NAME_VALID: c_int = 0;
pub const RCL_TOPIC_NAME_INVALID_IS_EMPTY_STRING: c_int = 1;
pub const RCL_TOPIC_NAME_INVALID_ENDS_WITH_FORWARD_SLASH: c_int = 2;
pub const RCL_TOPIC_NAME_INVALID_CONTAINS_UNALLOWED_CHARACTERS: c_int = 3;
pub const RCL_TOPIC_NAME_INVALID_NAME_TOKEN_STARTS_WITH_NUMBER: c_int = 4;
pub const RCL_TOPIC_NAME_INVALID_UNMATCHED_CURLY_BRACE: c_int = 5;
pub const RCL_TOPIC_NAME_INVALID_MISPLACED_TILDE: c_int = 6;
pub const RCL_TOPIC_NAME_INVALID_TILDE_NOT_FOLLOWED_BY_FORWARD_SLASH: c_int = 7;
pub const RCL_TOPIC_NAME_INVALID_SUBSTITUTION_CONTAINS_UNALLOWED_CHARACTERS: c_int = 8;
pub const RCL_TOPIC_NAME_INVALID_SUBSTITUTION_STARTS_WITH_NUMBER: c_int = 9;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_wait_set_t {
    pub subscriptions: *mut *const rcl_subscription_t,
    pub size_of_subscriptions: usize,
    pub guard_conditions: *mut *const rcl_guard_condition_t,
    pub size_of_guard_conditions: usize,
    pub timers: *mut *const rcl_timer_t,
    pub size_of_timers: usize,
    pub clients: *mut *const rcl_client_t,
    pub size_of_clients: usize,
    pub services: *mut *const rcl_service_t,
    pub size_of_services: usize,
    pub events: *mut *const rcl_event_t,
    pub size_of_events: usize,
    pub r#impl: *mut rcl_wait_set_impl_t,
}

unsafe extern "C-unwind" {
    pub static RCL_DOMAIN_ID_ENV_VAR: *const c_char;
    pub static RCL_DISABLE_LOANED_MESSAGES_ENV_VAR: *const c_char;
    // arguments.h
    pub fn rcl_get_zero_initialized_arguments() -> rcl_arguments_t;
    pub fn rcl_parse_arguments(
        argc: c_int,
        argv: *const *const c_char,
        allocator: rcl_allocator_t,
        args_output: *mut rcl_arguments_t,
    ) -> rcl_ret_t;
    pub fn rcl_arguments_get_count_unparsed(args: *const rcl_arguments_t) -> c_int;
    pub fn rcl_arguments_get_unparsed(
        args: *const rcl_arguments_t,
        allocator: rcl_allocator_t,
        output_unparsed_indices: *mut *mut c_int,
    ) -> rcl_ret_t;
    pub fn rcl_arguments_get_count_unparsed_ros(args: *const rcl_arguments_t) -> c_int;
    pub fn rcl_arguments_get_unparsed_ros(
        args: *const rcl_arguments_t,
        allocator: rcl_allocator_t,
        output_unparsed_ros_indices: *mut *mut c_int,
    ) -> rcl_ret_t;
    pub fn rcl_arguments_get_param_files_count(args: *const rcl_arguments_t) -> c_int;
    pub fn rcl_arguments_get_param_files(
        arguments: *const rcl_arguments_t,
        allocator: rcl_allocator_t,
        parameter_files: *mut *mut *mut c_char,
    ) -> rcl_ret_t;
    pub fn rcl_arguments_get_param_overrides(
        arguments: *const rcl_arguments_t,
        parameter_overrides: *mut *mut rcl_params_t,
    ) -> rcl_ret_t;
    pub fn rcl_remove_ros_arguments(
        argv: *const *const c_char,
        args: *const rcl_arguments_t,
        allocator: rcl_allocator_t,
        nonros_argc: *mut c_int,
        nonros_argv: *mut *mut *const c_char,
    ) -> rcl_ret_t;
    pub fn rcl_arguments_get_log_levels(
        arguments: *const rcl_arguments_t,
        log_levels: *mut rcl_log_levels_t,
    ) -> rcl_ret_t;
    pub fn rcl_arguments_copy(
        args: *const rcl_arguments_t,
        args_out: *mut rcl_arguments_t,
    ) -> rcl_ret_t;
    pub fn rcl_arguments_fini(args: *mut rcl_arguments_t) -> rcl_ret_t;
    // client.h
    pub fn rcl_get_zero_initialized_client() -> rcl_client_t;
    pub fn rcl_client_init(
        client: *mut rcl_client_t,
        node: *const rcl_node_t,
        type_support: *const rosidl_service_type_support_t,
        service_name: *const c_char,
        options: *const rcl_client_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_client_fini(client: *mut rcl_client_t, node: *mut rcl_node_t) -> rcl_ret_t;
    pub fn rcl_client_get_default_options() -> rcl_client_options_t;
    pub fn rcl_send_request(
        client: *const rcl_client_t,
        ros_request: *const c_void,
        sequence_number: *mut i64,
    ) -> rcl_ret_t;
    pub fn rcl_take_response_with_info(
        client: *const rcl_client_t,
        request_header: *mut rmw_service_info_t,
        ros_response: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_take_response(
        client: *const rcl_client_t,
        request_header: *mut rmw_request_id_t,
        ros_response: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_client_get_service_name(client: *const rcl_client_t) -> *const c_char;
    pub fn rcl_client_get_options(client: *const rcl_client_t) -> *const rcl_client_options_t;
    pub fn rcl_client_get_rmw_handle(client: *const rcl_client_t) -> *mut rmw_client_t;
    pub fn rcl_client_is_valid(client: *const rcl_client_t) -> bool;
    pub fn rcl_client_request_publisher_get_actual_qos(
        client: *const rcl_client_t,
    ) -> *const rmw_qos_profile_t;
    pub fn rcl_client_response_subscription_get_actual_qos(
        client: *const rcl_client_t,
    ) -> *const rmw_qos_profile_t;
    pub fn rcl_client_set_on_new_response_callback(
        client: *const rcl_client_t,
        callback: rcl_event_callback_t,
        user_data: *const c_void,
    ) -> rcl_ret_t;
    pub fn rcl_client_configure_service_introspection(
        client: *mut rcl_client_t,
        node: *mut rcl_node_t,
        clock: *mut rcl_clock_t,
        type_support: *const rosidl_service_type_support_t,
        publisher_options: rcl_publisher_options_t,
        introspection_state: rcl_service_introspection_state_t,
    ) -> rcl_ret_t;
    // context.h
    pub fn rcl_get_zero_initialized_context() -> rcl_context_t;
    pub fn rcl_context_fini(context: *mut rcl_context_t) -> rcl_ret_t;
    pub fn rcl_context_get_init_options(context: *const rcl_context_t)
    -> *const rcl_init_options_t;
    pub fn rcl_context_get_instance_id(context: *const rcl_context_t) -> rcl_context_instance_id_t;
    pub fn rcl_context_get_domain_id(
        context: *mut rcl_context_t,
        domain_id: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_context_is_valid(context: *const rcl_context_t) -> bool;
    pub fn rcl_context_get_rmw_context(context: *mut rcl_context_t) -> *mut rmw_context_t;
    // discovery_options.h
    pub fn rcl_get_automatic_discovery_range(
        discovery_options: *mut rmw_discovery_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_automatic_discovery_range_to_string(
        automatic_discovery_range: rmw_automatic_discovery_range_t,
    ) -> *const c_char;
    pub fn rcl_get_discovery_static_peers(
        discovery_options: *mut rmw_discovery_options_t,
        allocator: *mut rcutils_allocator_t,
    ) -> rcl_ret_t;
    // domain_id.h
    pub fn rcl_get_default_domain_id(domain_id: *mut usize) -> rcl_ret_t;
    // dynamic_message_type_support.h
    pub fn rcl_dynamic_message_type_support_handle_init(
        serialization_lib_name: *const c_char,
        desc: *const rosidl_runtime_c__type_description__TypeDescription,
        allocator: *mut rcl_allocator_t,
        ts: *mut rosidl_message_type_support_t,
    ) -> rcl_ret_t;
    pub fn rcl_dynamic_message_type_support_handle_fini(
        ts: *mut rosidl_message_type_support_t,
    ) -> rcl_ret_t;
    // event.h
    pub fn rcl_get_zero_initialized_event() -> rcl_event_t;
    pub fn rcl_publisher_event_init(
        event: *mut rcl_event_t,
        publisher: *const rcl_publisher_t,
        event_type: rcl_publisher_event_type_t,
    ) -> rcl_ret_t;
    pub fn rcl_subscription_event_init(
        event: *mut rcl_event_t,
        subscription: *const rcl_subscription_t,
        event_type: rcl_subscription_event_type_t,
    ) -> rcl_ret_t;
    pub fn rcl_take_event(event: *const rcl_event_t, event_info: *mut c_void) -> rcl_ret_t;
    pub fn rcl_event_fini(event: *mut rcl_event_t) -> rcl_ret_t;
    pub fn rcl_event_get_rmw_handle(event: *const rcl_event_t) -> *mut rmw_event_t;
    pub fn rcl_event_is_valid(event: *const rcl_event_t) -> bool;
    pub fn rcl_event_set_callback(
        event: *const rcl_event_t,
        callback: rcl_event_callback_t,
        user_data: *const c_void,
    ) -> rcl_ret_t;
    // event_callback.h
    pub fn rcl_get_zero_initialized_event_callback_with_data() -> rcl_event_callback_with_data_t;
    // expand_topic_name.h
    pub fn rcl_expand_topic_name(
        input_topic_name: *const c_char,
        node_name: *const c_char,
        node_namespace: *const c_char,
        substitutions: *const rcutils_string_map_t,
        allocator: rcl_allocator_t,
        output_topic_name: *mut *mut c_char,
    ) -> rcl_ret_t;
    pub fn rcl_get_default_topic_name_substitutions(
        string_map: *mut rcutils_string_map_t,
    ) -> rcl_ret_t;
    // graph.h
    pub fn rcl_get_publisher_names_and_types_by_node(
        node: *const rcl_node_t,
        allocator: *mut rcl_allocator_t,
        no_demangle: bool,
        node_name: *const c_char,
        node_namespace: *const c_char,
        topic_names_and_types: *mut rcl_names_and_types_t,
    ) -> rcl_ret_t;
    pub fn rcl_get_subscriber_names_and_types_by_node(
        node: *const rcl_node_t,
        allocator: *mut rcl_allocator_t,
        no_demangle: bool,
        node_name: *const c_char,
        node_namespace: *const c_char,
        topic_names_and_types: *mut rcl_names_and_types_t,
    ) -> rcl_ret_t;
    pub fn rcl_get_service_names_and_types_by_node(
        node: *const rcl_node_t,
        allocator: *mut rcl_allocator_t,
        node_name: *const c_char,
        node_namespace: *const c_char,
        service_names_and_types: *mut rcl_names_and_types_t,
    ) -> rcl_ret_t;
    pub fn rcl_get_client_names_and_types_by_node(
        node: *const rcl_node_t,
        allocator: *mut rcl_allocator_t,
        node_name: *const c_char,
        node_namespace: *const c_char,
        service_names_and_types: *mut rcl_names_and_types_t,
    ) -> rcl_ret_t;
    pub fn rcl_get_topic_names_and_types(
        node: *const rcl_node_t,
        allocator: *mut rcl_allocator_t,
        no_demangle: bool,
        topic_names_and_types: *mut rcl_names_and_types_t,
    ) -> rcl_ret_t;
    pub fn rcl_get_service_names_and_types(
        node: *const rcl_node_t,
        allocator: *mut rcl_allocator_t,
        service_names_and_types: *mut rcl_names_and_types_t,
    ) -> rcl_ret_t;
    pub fn rcl_names_and_types_init(
        names_and_types: *mut rcl_names_and_types_t,
        size: usize,
        allocator: *mut rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_names_and_types_fini(names_and_types: *mut rcl_names_and_types_t) -> rcl_ret_t;
    pub fn rcl_get_node_names(
        node: *const rcl_node_t,
        allocator: rcl_allocator_t,
        node_names: *mut rcutils_string_array_t,
        node_namespaces: *mut rcutils_string_array_t,
    ) -> rcl_ret_t;
    pub fn rcl_get_node_names_with_enclaves(
        node: *const rcl_node_t,
        allocator: rcl_allocator_t,
        node_names: *mut rcutils_string_array_t,
        node_namespaces: *mut rcutils_string_array_t,
        enclaves: *mut rcutils_string_array_t,
    ) -> rcl_ret_t;
    pub fn rcl_count_publishers(
        node: *const rcl_node_t,
        topic_name: *const c_char,
        count: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_count_subscribers(
        node: *const rcl_node_t,
        topic_name: *const c_char,
        count: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_count_clients(
        node: *const rcl_node_t,
        service_name: *const c_char,
        count: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_count_services(
        node: *const rcl_node_t,
        service_name: *const c_char,
        count: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_wait_for_publishers(
        node: *const rcl_node_t,
        allocator: *mut rcl_allocator_t,
        topic_name: *const c_char,
        count: usize,
        timeout: rcutils_duration_value_t,
        success: *mut bool,
    ) -> rcl_ret_t;
    pub fn rcl_wait_for_subscribers(
        node: *const rcl_node_t,
        allocator: *mut rcl_allocator_t,
        topic_name: *const c_char,
        count: usize,
        timeout: rcutils_duration_value_t,
        success: *mut bool,
    ) -> rcl_ret_t;
    pub fn rcl_wait_for_clients(
        node: *const rcl_node_t,
        allocator: *mut rcl_allocator_t,
        service_name: *const c_char,
        count: usize,
        timeout: rcutils_duration_value_t,
        success: *mut bool,
    ) -> rcl_ret_t;
    pub fn rcl_wait_for_servers(
        node: *const rcl_node_t,
        allocator: *mut rcl_allocator_t,
        service_name: *const c_char,
        count: usize,
        timeout: rcutils_duration_value_t,
        success: *mut bool,
    ) -> rcl_ret_t;
    pub fn rcl_get_publishers_info_by_topic(
        node: *const rcl_node_t,
        allocator: *mut rcutils_allocator_t,
        topic_name: *const c_char,
        no_mangle: bool,
        publishers_info: *mut rcl_topic_endpoint_info_array_t,
    ) -> rcl_ret_t;
    pub fn rcl_get_subscriptions_info_by_topic(
        node: *const rcl_node_t,
        allocator: *mut rcutils_allocator_t,
        topic_name: *const c_char,
        no_mangle: bool,
        subscriptions_info: *mut rcl_topic_endpoint_info_array_t,
    ) -> rcl_ret_t;
    pub fn rcl_get_clients_info_by_service(
        node: *const rcl_node_t,
        allocator: *mut rcutils_allocator_t,
        service_name: *const c_char,
        no_mangle: bool,
        clients_info: *mut rcl_service_endpoint_info_array_t,
    ) -> rcl_ret_t;
    pub fn rcl_get_servers_info_by_service(
        node: *const rcl_node_t,
        allocator: *mut rcutils_allocator_t,
        service_name: *const c_char,
        no_mangle: bool,
        servers_info: *mut rcl_service_endpoint_info_array_t,
    ) -> rcl_ret_t;
    pub fn rcl_service_server_is_available(
        node: *const rcl_node_t,
        client: *const rcl_client_t,
        is_available: *mut bool,
    ) -> rcl_ret_t;
    // guard_condition.h
    pub fn rcl_get_zero_initialized_guard_condition() -> rcl_guard_condition_t;
    pub fn rcl_guard_condition_init(
        guard_condition: *mut rcl_guard_condition_t,
        context: *mut rcl_context_t,
        options: rcl_guard_condition_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_guard_condition_init_from_rmw(
        guard_condition: *mut rcl_guard_condition_t,
        rmw_guard_condition: *const rmw_guard_condition_t,
        context: *mut rcl_context_t,
        options: rcl_guard_condition_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_guard_condition_fini(guard_condition: *mut rcl_guard_condition_t) -> rcl_ret_t;
    pub fn rcl_guard_condition_get_default_options() -> rcl_guard_condition_options_t;
    pub fn rcl_trigger_guard_condition(guard_condition: *mut rcl_guard_condition_t) -> rcl_ret_t;
    pub fn rcl_guard_condition_get_options(
        guard_condition: *const rcl_guard_condition_t,
    ) -> *const rcl_guard_condition_options_t;
    pub fn rcl_guard_condition_get_rmw_handle(
        guard_condition: *const rcl_guard_condition_t,
    ) -> *mut rmw_guard_condition_t;
    // init.h
    pub fn rcl_init(
        argc: c_int,
        argv: *const *const c_char,
        options: *const rcl_init_options_t,
        context: *mut rcl_context_t,
    ) -> rcl_ret_t;
    pub fn rcl_shutdown(context: *mut rcl_context_t) -> rcl_ret_t;
    // init_options.h
    pub fn rcl_get_zero_initialized_init_options() -> rcl_init_options_t;
    pub fn rcl_init_options_init(
        init_options: *mut rcl_init_options_t,
        allocator: rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_init_options_copy(
        src: *const rcl_init_options_t,
        dst: *mut rcl_init_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_init_options_fini(init_options: *mut rcl_init_options_t) -> rcl_ret_t;
    pub fn rcl_init_options_get_domain_id(
        init_options: *const rcl_init_options_t,
        domain_id: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_init_options_set_domain_id(
        init_options: *mut rcl_init_options_t,
        domain_id: usize,
    ) -> rcl_ret_t;
    pub fn rcl_init_options_get_rmw_init_options(
        init_options: *mut rcl_init_options_t,
    ) -> *mut rmw_init_options_t;
    pub fn rcl_init_options_get_allocator(
        init_options: *const rcl_init_options_t,
    ) -> *const rcl_allocator_t;
    // lexer.h
    pub fn rcl_lexer_analyze(
        text: *const c_char,
        lexeme: *mut rcl_lexeme_t,
        length: *mut usize,
    ) -> rcl_ret_t;
    // lexer_lookahead.h
    pub fn rcl_get_zero_initialized_lexer_lookahead2() -> rcl_lexer_lookahead2_t;
    pub fn rcl_lexer_lookahead2_init(
        buffer: *mut rcl_lexer_lookahead2_t,
        text: *const c_char,
        allocator: rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_lexer_lookahead2_fini(buffer: *mut rcl_lexer_lookahead2_t) -> rcl_ret_t;
    pub fn rcl_lexer_lookahead2_peek(
        buffer: *mut rcl_lexer_lookahead2_t,
        next_type: *mut rcl_lexeme_t,
    ) -> rcl_ret_t;
    pub fn rcl_lexer_lookahead2_peek2(
        buffer: *mut rcl_lexer_lookahead2_t,
        next_type1: *mut rcl_lexeme_t,
        next_type2: *mut rcl_lexeme_t,
    ) -> rcl_ret_t;
    pub fn rcl_lexer_lookahead2_accept(
        buffer: *mut rcl_lexer_lookahead2_t,
        lexeme_text: *mut *const c_char,
        lexeme_text_length: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_lexer_lookahead2_expect(
        buffer: *mut rcl_lexer_lookahead2_t,
        r#type: rcl_lexeme_t,
        lexeme_text: *mut *const c_char,
        lexeme_text_length: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_lexer_lookahead2_get_text(buffer: *const rcl_lexer_lookahead2_t) -> *const c_char;
    // log_level.h
    pub fn rcl_get_zero_initialized_log_levels() -> rcl_log_levels_t;
    pub fn rcl_log_levels_init(
        log_levels: *mut rcl_log_levels_t,
        allocator: *const rcl_allocator_t,
        logger_count: usize,
    ) -> rcl_ret_t;
    pub fn rcl_log_levels_copy(
        src: *const rcl_log_levels_t,
        dst: *mut rcl_log_levels_t,
    ) -> rcl_ret_t;
    pub fn rcl_log_levels_fini(log_levels: *mut rcl_log_levels_t) -> rcl_ret_t;
    pub fn rcl_log_levels_shrink_to_size(log_levels: *mut rcl_log_levels_t) -> rcl_ret_t;
    pub fn rcl_log_levels_add_logger_setting(
        log_levels: *mut rcl_log_levels_t,
        logger_name: *const c_char,
        log_level: rcl_log_severity_t,
    ) -> rcl_ret_t;
    // logging.h
    pub fn rcl_logging_configure(
        global_args: *const rcl_arguments_t,
        allocator: *const rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_logging_configure_with_output_handler(
        global_args: *const rcl_arguments_t,
        allocator: *const rcl_allocator_t,
        output_handler: rcutils_logging_output_handler_t,
    ) -> rcl_ret_t;
    pub fn rcl_logging_fini() -> rcl_ret_t;
    pub fn rcl_logging_rosout_enabled() -> bool;
    pub fn rcl_logging_multiple_output_handler(
        location: *const rcutils_log_location_t,
        severity: c_int,
        name: *const c_char,
        timestamp: rcutils_time_point_value_t,
        format: *const c_char,
        args: *mut VaList<'_>,
    );
    // logging_rosout.h
    pub fn rcl_logging_rosout_init(allocator: *const rcl_allocator_t) -> rcl_ret_t;
    pub fn rcl_logging_rosout_fini() -> rcl_ret_t;
    pub fn rcl_logging_rosout_init_publisher_for_node(node: *mut rcl_node_t) -> rcl_ret_t;
    pub fn rcl_logging_rosout_fini_publisher_for_node(node: *mut rcl_node_t) -> rcl_ret_t;
    pub fn rcl_logging_rosout_output_handler(
        location: *const rcutils_log_location_t,
        severity: c_int,
        name: *const c_char,
        timestamp: rcutils_time_point_value_t,
        format: *const c_char,
        args: *mut VaList<'_>,
    );
    pub fn rcl_logging_rosout_add_sublogger(
        logger_name: *const c_char,
        sublogger_name: *const c_char,
    ) -> rcl_ret_t;
    pub fn rcl_logging_rosout_remove_sublogger(
        logger_name: *const c_char,
        sublogger_name: *const c_char,
    ) -> rcl_ret_t;
    // network_flow_endpoints.h
    pub fn rcl_publisher_get_network_flow_endpoints(
        publisher: *const rcl_publisher_t,
        allocator: *mut rcutils_allocator_t,
        network_flow_endpoint_array: *mut rcl_network_flow_endpoint_array_t,
    ) -> rcl_ret_t;
    pub fn rcl_subscription_get_network_flow_endpoints(
        subscription: *const rcl_subscription_t,
        allocator: *mut rcutils_allocator_t,
        network_flow_endpoint_array: *mut rcl_network_flow_endpoint_array_t,
    ) -> rcl_ret_t;
    // node.h
    pub fn rcl_get_zero_initialized_node() -> rcl_node_t;
    pub fn rcl_node_init(
        node: *mut rcl_node_t,
        name: *const c_char,
        namespace: *const c_char,
        context: *mut rcl_context_t,
        options: *const rcl_node_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_node_fini(node: *mut rcl_node_t) -> rcl_ret_t;
    pub fn rcl_node_is_valid(node: *const rcl_node_t) -> bool;
    pub fn rcl_node_is_valid_except_context(node: *const rcl_node_t) -> bool;
    pub fn rcl_node_get_name(node: *const rcl_node_t) -> *const c_char;
    pub fn rcl_node_get_namespace(node: *const rcl_node_t) -> *const c_char;
    pub fn rcl_node_get_fully_qualified_name(node: *const rcl_node_t) -> *const c_char;
    pub fn rcl_node_get_options(node: *const rcl_node_t) -> *const rcl_node_options_t;
    pub fn rcl_node_get_domain_id(node: *const rcl_node_t, domain_id: *mut usize) -> rcl_ret_t;
    pub fn rcl_node_get_rmw_handle(node: *const rcl_node_t) -> *mut rmw_node_t;
    pub fn rcl_node_get_rcl_instance_id(node: *const rcl_node_t) -> u64;
    pub fn rcl_node_get_graph_guard_condition(
        node: *const rcl_node_t,
    ) -> *const rcl_guard_condition_t;
    pub fn rcl_node_get_logger_name(node: *const rcl_node_t) -> *const c_char;
    pub fn rcl_node_resolve_name(
        node: *const rcl_node_t,
        input_name: *const c_char,
        allocator: rcl_allocator_t,
        is_service: bool,
        only_expand: bool,
        output_name: *mut *mut c_char,
    ) -> rcl_ret_t;
    pub fn rcl_get_disable_loaned_message(disable_loaned_message: *mut bool) -> rcl_ret_t;
    pub fn rcl_node_type_description_service_init(
        service: *mut rcl_service_t,
        node: *const rcl_node_t,
    ) -> rcl_ret_t;
    pub fn rcl_node_type_description_service_handle_request(
        node: *mut rcl_node_t,
        request_header: *const rmw_request_id_t,
        request: *const type_description_interfaces__srv__GetTypeDescription_Request,
        response: *mut type_description_interfaces__srv__GetTypeDescription_Response,
    );
    // node_options.h
    pub fn rcl_node_get_default_options() -> rcl_node_options_t;
    pub fn rcl_node_options_copy(
        options: *const rcl_node_options_t,
        options_out: *mut rcl_node_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_node_options_fini(options: *mut rcl_node_options_t) -> rcl_ret_t;
    // node_type_cache.h
    pub fn rcl_node_type_cache_init(node: *mut rcl_node_t) -> rcl_ret_t;
    pub fn rcl_node_type_cache_fini(node: *mut rcl_node_t) -> rcl_ret_t;
    pub fn rcl_node_type_cache_register_type(
        node: *const rcl_node_t,
        type_hash: *const rosidl_type_hash_t,
        type_description: *const rosidl_runtime_c__type_description__TypeDescription,
        type_description_sources: *const rosidl_runtime_c__type_description__TypeSource__Sequence,
    ) -> rcl_ret_t;
    pub fn rcl_node_type_cache_unregister_type(
        node: *const rcl_node_t,
        type_hash: *const rosidl_type_hash_t,
    ) -> rcl_ret_t;
    pub fn rcl_node_type_cache_get_type_info(
        node: *const rcl_node_t,
        type_hash: *const rosidl_type_hash_t,
        type_info: *mut rcl_type_info_t,
    ) -> rcl_ret_t;
    // publisher.h
    pub fn rcl_get_zero_initialized_publisher() -> rcl_publisher_t;
    pub fn rcl_publisher_init(
        publisher: *mut rcl_publisher_t,
        node: *const rcl_node_t,
        type_support: *const rosidl_message_type_support_t,
        topic_name: *const c_char,
        options: *const rcl_publisher_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_publisher_fini(publisher: *mut rcl_publisher_t, node: *mut rcl_node_t) -> rcl_ret_t;
    pub fn rcl_publisher_get_default_options() -> rcl_publisher_options_t;
    pub fn rcl_borrow_loaned_message(
        publisher: *const rcl_publisher_t,
        type_support: *const rosidl_message_type_support_t,
        ros_message: *mut *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_return_loaned_message_from_publisher(
        publisher: *const rcl_publisher_t,
        loaned_message: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_publish(
        publisher: *const rcl_publisher_t,
        ros_message: *const c_void,
        allocation: *mut rmw_publisher_allocation_t,
    ) -> rcl_ret_t;
    pub fn rcl_publish_serialized_message(
        publisher: *const rcl_publisher_t,
        serialized_message: *const rcl_serialized_message_t,
        allocation: *mut rmw_publisher_allocation_t,
    ) -> rcl_ret_t;
    pub fn rcl_publish_loaned_message(
        publisher: *const rcl_publisher_t,
        ros_message: *mut c_void,
        allocation: *mut rmw_publisher_allocation_t,
    ) -> rcl_ret_t;
    pub fn rcl_publisher_assert_liveliness(publisher: *const rcl_publisher_t) -> rcl_ret_t;
    pub fn rcl_publisher_wait_for_all_acked(
        publisher: *const rcl_publisher_t,
        timeout: rcl_duration_value_t,
    ) -> rcl_ret_t;
    pub fn rcl_publisher_get_topic_name(publisher: *const rcl_publisher_t) -> *const c_char;
    pub fn rcl_publisher_get_options(
        publisher: *const rcl_publisher_t,
    ) -> *const rcl_publisher_options_t;
    pub fn rcl_publisher_get_rmw_handle(publisher: *const rcl_publisher_t) -> *mut rmw_publisher_t;
    pub fn rcl_publisher_get_context(publisher: *const rcl_publisher_t) -> *mut rcl_context_t;
    pub fn rcl_publisher_is_valid(publisher: *const rcl_publisher_t) -> bool;
    pub fn rcl_publisher_is_valid_except_context(publisher: *const rcl_publisher_t) -> bool;
    pub fn rcl_publisher_get_subscription_count(
        publisher: *const rcl_publisher_t,
        subscription_count: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_publisher_get_actual_qos(
        publisher: *const rcl_publisher_t,
    ) -> *const rmw_qos_profile_t;
    pub fn rcl_publisher_can_loan_messages(publisher: *const rcl_publisher_t) -> bool;
    // remap.h
    pub fn rcl_get_zero_initialized_remap() -> rcl_remap_t;
    pub fn rcl_remap_topic_name(
        local_arguments: *const rcl_arguments_t,
        global_arguments: *const rcl_arguments_t,
        topic_name: *const c_char,
        node_name: *const c_char,
        node_namespace: *const c_char,
        allocator: rcl_allocator_t,
        output_name: *mut *mut c_char,
    ) -> rcl_ret_t;
    pub fn rcl_remap_service_name(
        local_arguments: *const rcl_arguments_t,
        global_arguments: *const rcl_arguments_t,
        service_name: *const c_char,
        node_name: *const c_char,
        node_namespace: *const c_char,
        allocator: rcl_allocator_t,
        output_name: *mut *mut c_char,
    ) -> rcl_ret_t;
    pub fn rcl_remap_node_name(
        local_arguments: *const rcl_arguments_t,
        global_arguments: *const rcl_arguments_t,
        node_name: *const c_char,
        allocator: rcl_allocator_t,
        output_name: *mut *mut c_char,
    ) -> rcl_ret_t;
    pub fn rcl_remap_node_namespace(
        local_arguments: *const rcl_arguments_t,
        global_arguments: *const rcl_arguments_t,
        node_name: *const c_char,
        allocator: rcl_allocator_t,
        output_namespace: *mut *mut c_char,
    ) -> rcl_ret_t;
    pub fn rcl_remap_copy(rule: *const rcl_remap_t, rule_out: *mut rcl_remap_t) -> rcl_ret_t;
    pub fn rcl_remap_fini(remap: *mut rcl_remap_t) -> rcl_ret_t;
    // rmw_implementation_identifier_check.h
    pub fn rcl_rmw_implementation_identifier_check() -> rcl_ret_t;
    // security.h
    pub fn rcl_get_security_options_from_environment(
        name: *const c_char,
        allocator: *const rcutils_allocator_t,
        security_options: *mut rmw_security_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_security_enabled(use_security: *mut bool) -> rcl_ret_t;
    pub fn rcl_get_enforcement_policy(policy: *mut rmw_security_enforcement_policy_t) -> rcl_ret_t;
    pub fn rcl_get_secure_root(
        name: *const c_char,
        allocator: *const rcl_allocator_t,
    ) -> *mut c_char;
    // service.h
    pub fn rcl_get_zero_initialized_service() -> rcl_service_t;
    pub fn rcl_service_init(
        service: *mut rcl_service_t,
        node: *const rcl_node_t,
        type_support: *const rosidl_service_type_support_t,
        service_name: *const c_char,
        options: *const rcl_service_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_service_fini(service: *mut rcl_service_t, node: *mut rcl_node_t) -> rcl_ret_t;
    pub fn rcl_service_get_default_options() -> rcl_service_options_t;
    pub fn rcl_take_request_with_info(
        service: *const rcl_service_t,
        request_header: *mut rmw_service_info_t,
        ros_request: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_take_request(
        service: *const rcl_service_t,
        request_header: *mut rmw_request_id_t,
        ros_request: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_send_response(
        service: *const rcl_service_t,
        response_header: *mut rmw_request_id_t,
        ros_response: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_service_get_service_name(service: *const rcl_service_t) -> *const c_char;
    pub fn rcl_service_get_options(service: *const rcl_service_t) -> *const rcl_service_options_t;
    pub fn rcl_service_get_rmw_handle(service: *const rcl_service_t) -> *mut rmw_service_t;
    pub fn rcl_service_is_valid(service: *const rcl_service_t) -> bool;
    pub fn rcl_service_request_subscription_get_actual_qos(
        service: *const rcl_service_t,
    ) -> *const rmw_qos_profile_t;
    pub fn rcl_service_response_publisher_get_actual_qos(
        service: *const rcl_service_t,
    ) -> *const rmw_qos_profile_t;
    pub fn rcl_service_set_on_new_request_callback(
        service: *const rcl_service_t,
        callback: rcl_event_callback_t,
        user_data: *const c_void,
    ) -> rcl_ret_t;
    pub fn rcl_service_configure_service_introspection(
        service: *mut rcl_service_t,
        node: *mut rcl_node_t,
        clock: *mut rcl_clock_t,
        type_support: *const rosidl_service_type_support_t,
        publisher_options: rcl_publisher_options_t,
        introspection_state: rcl_service_introspection_state_t,
    ) -> rcl_ret_t;
    // subscription.h
    pub fn rcl_get_zero_initialized_subscription() -> rcl_subscription_t;
    pub fn rcl_subscription_init(
        subscription: *mut rcl_subscription_t,
        node: *const rcl_node_t,
        type_support: *const rosidl_message_type_support_t,
        topic_name: *const c_char,
        options: *const rcl_subscription_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_subscription_fini(
        subscription: *mut rcl_subscription_t,
        node: *mut rcl_node_t,
    ) -> rcl_ret_t;
    pub fn rcl_subscription_get_default_options() -> rcl_subscription_options_t;
    pub fn rcl_subscription_options_fini(option: *mut rcl_subscription_options_t) -> rcl_ret_t;
    pub fn rcl_subscription_options_set_content_filter_options(
        filter_expression: *const c_char,
        expression_parameters_argc: usize,
        expression_parameter_argv: *mut *const c_char,
        options: *mut rcl_subscription_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_subscription_options_set_acceptable_buffer_backends(
        acceptable_buffer_backends: *const c_char,
        options: *mut rcl_subscription_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_get_zero_initialized_subscription_content_filter_options()
    -> rcl_subscription_content_filter_options_t;
    pub fn rcl_subscription_content_filter_options_init(
        subscription: *const rcl_subscription_t,
        filter_expression: *const c_char,
        expression_parameters_argc: usize,
        expression_parameter_argv: *mut *const c_char,
        options: *mut rcl_subscription_content_filter_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_subscription_content_filter_options_set(
        subscription: *const rcl_subscription_t,
        filter_expression: *const c_char,
        expression_parameters_argc: usize,
        expression_parameter_argv: *mut *const c_char,
        options: *mut rcl_subscription_content_filter_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_subscription_content_filter_options_fini(
        subscription: *const rcl_subscription_t,
        options: *mut rcl_subscription_content_filter_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_subscription_is_cft_enabled(subscription: *const rcl_subscription_t) -> bool;
    pub fn rcl_subscription_set_content_filter(
        subscription: *const rcl_subscription_t,
        options: *const rcl_subscription_content_filter_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_subscription_get_content_filter(
        subscription: *const rcl_subscription_t,
        options: *mut rcl_subscription_content_filter_options_t,
    ) -> rcl_ret_t;
    pub fn rcl_take(
        subscription: *const rcl_subscription_t,
        ros_message: *mut c_void,
        message_info: *mut rmw_message_info_t,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rcl_ret_t;
    pub fn rcl_take_sequence(
        subscription: *const rcl_subscription_t,
        count: usize,
        message_sequence: *mut rmw_message_sequence_t,
        message_info_sequence: *mut rmw_message_info_sequence_t,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rcl_ret_t;
    pub fn rcl_take_serialized_message(
        subscription: *const rcl_subscription_t,
        serialized_message: *mut rcl_serialized_message_t,
        message_info: *mut rmw_message_info_t,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rcl_ret_t;
    pub fn rcl_take_dynamic_message(
        subscription: *const rcl_subscription_t,
        dynamic_message: *mut rosidl_dynamic_typesupport_dynamic_data_t,
        message_info: *mut rmw_message_info_t,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rcl_ret_t;
    pub fn rcl_take_loaned_message(
        subscription: *const rcl_subscription_t,
        loaned_message: *mut *mut c_void,
        message_info: *mut rmw_message_info_t,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rcl_ret_t;
    pub fn rcl_return_loaned_message_from_subscription(
        subscription: *const rcl_subscription_t,
        loaned_message: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_subscription_get_topic_name(
        subscription: *const rcl_subscription_t,
    ) -> *const c_char;
    pub fn rcl_subscription_get_options(
        subscription: *const rcl_subscription_t,
    ) -> *const rcl_subscription_options_t;
    pub fn rcl_subscription_get_rmw_handle(
        subscription: *const rcl_subscription_t,
    ) -> *mut rmw_subscription_t;
    pub fn rcl_subscription_is_valid(subscription: *const rcl_subscription_t) -> bool;
    pub fn rcl_subscription_get_publisher_count(
        subscription: *const rcl_subscription_t,
        publisher_count: *mut usize,
    ) -> rmw_ret_t;
    pub fn rcl_subscription_get_actual_qos(
        subscription: *const rcl_subscription_t,
    ) -> *const rmw_qos_profile_t;
    pub fn rcl_subscription_can_loan_messages(subscription: *const rcl_subscription_t) -> bool;
    pub fn rcl_subscription_set_on_new_message_callback(
        subscription: *const rcl_subscription_t,
        callback: rcl_event_callback_t,
        user_data: *const c_void,
    ) -> rcl_ret_t;
    pub fn rcl_subscription_is_cft_supported(subscription: *const rcl_subscription_t) -> bool;
    // time.h
    pub fn rcl_clock_time_started(clock: *mut rcl_clock_t) -> bool;
    pub fn rcl_clock_valid(clock: *mut rcl_clock_t) -> bool;
    pub fn rcl_clock_init(
        clock_type: rcl_clock_type_t,
        clock: *mut rcl_clock_t,
        allocator: *mut rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_clock_fini(clock: *mut rcl_clock_t) -> rcl_ret_t;
    pub fn rcl_ros_clock_init(
        clock: *mut rcl_clock_t,
        allocator: *mut rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_ros_clock_fini(clock: *mut rcl_clock_t) -> rcl_ret_t;
    pub fn rcl_steady_clock_init(
        clock: *mut rcl_clock_t,
        allocator: *mut rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_steady_clock_fini(clock: *mut rcl_clock_t) -> rcl_ret_t;
    pub fn rcl_system_clock_init(
        clock: *mut rcl_clock_t,
        allocator: *mut rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_system_clock_fini(clock: *mut rcl_clock_t) -> rcl_ret_t;
    pub fn rcl_difference_times(
        start: *const rcl_time_point_t,
        finish: *const rcl_time_point_t,
        delta: *mut rcl_duration_t,
    ) -> rcl_ret_t;
    pub fn rcl_clock_get_now(
        clock: *mut rcl_clock_t,
        time_point_value: *mut rcl_time_point_value_t,
    ) -> rcl_ret_t;
    pub fn rcl_enable_ros_time_override(clock: *mut rcl_clock_t) -> rcl_ret_t;
    pub fn rcl_disable_ros_time_override(clock: *mut rcl_clock_t) -> rcl_ret_t;
    pub fn rcl_is_enabled_ros_time_override(
        clock: *mut rcl_clock_t,
        is_enabled: *mut bool,
    ) -> rcl_ret_t;
    pub fn rcl_set_ros_time_override(
        clock: *mut rcl_clock_t,
        time_value: rcl_time_point_value_t,
    ) -> rcl_ret_t;
    pub fn rcl_clock_add_jump_callback(
        clock: *mut rcl_clock_t,
        threshold: rcl_jump_threshold_t,
        callback: rcl_jump_callback_t,
        user_data: *mut c_void,
    ) -> rcl_ret_t;
    pub fn rcl_clock_remove_jump_callback(
        clock: *mut rcl_clock_t,
        callback: rcl_jump_callback_t,
        user_data: *mut c_void,
    ) -> rcl_ret_t;
    // timer.h
    pub fn rcl_get_zero_initialized_timer() -> rcl_timer_t;
    pub fn rcl_timer_init2(
        timer: *mut rcl_timer_t,
        clock: *mut rcl_clock_t,
        context: *mut rcl_context_t,
        period: i64,
        callback: rcl_timer_callback_t,
        allocator: rcl_allocator_t,
        autostart: bool,
    ) -> rcl_ret_t;
    pub fn rcl_timer_fini(timer: *mut rcl_timer_t) -> rcl_ret_t;
    pub fn rcl_timer_call(timer: *mut rcl_timer_t) -> rcl_ret_t;
    pub fn rcl_timer_call_with_info(
        timer: *mut rcl_timer_t,
        call_info: *mut rcl_timer_call_info_t,
    ) -> rcl_ret_t;
    pub fn rcl_timer_clock(timer: *const rcl_timer_t, clock: *mut *mut rcl_clock_t) -> rcl_ret_t;
    pub fn rcl_timer_is_ready(timer: *const rcl_timer_t, is_ready: *mut bool) -> rcl_ret_t;
    pub fn rcl_timer_get_time_until_next_call(
        timer: *const rcl_timer_t,
        time_until_next_call: *mut i64,
    ) -> rcl_ret_t;
    pub fn rcl_timer_get_next_call_time(
        timer: *const rcl_timer_t,
        next_call_time: *mut i64,
    ) -> rcl_ret_t;
    pub fn rcl_timer_get_time_since_last_call(
        timer: *const rcl_timer_t,
        time_since_last_call: *mut i64,
    ) -> rcl_ret_t;
    pub fn rcl_timer_get_period(timer: *const rcl_timer_t, period: *mut i64) -> rcl_ret_t;
    pub fn rcl_timer_exchange_period(
        timer: *const rcl_timer_t,
        new_period: i64,
        old_period: *mut i64,
    ) -> rcl_ret_t;
    pub fn rcl_timer_get_callback(timer: *const rcl_timer_t) -> rcl_timer_callback_t;
    pub fn rcl_timer_get_callback_data(timer: *const rcl_timer_t) -> usize;
    pub fn rcl_timer_exchange_callback(
        timer: *mut rcl_timer_t,
        new_callback: rcl_timer_callback_t,
    ) -> rcl_timer_callback_t;
    pub fn rcl_timer_exchange_callback_data(timer: *mut rcl_timer_t, data: usize) -> usize;
    pub fn rcl_timer_cancel(timer: *mut rcl_timer_t) -> rcl_ret_t;
    pub fn rcl_timer_is_canceled(timer: *const rcl_timer_t, is_canceled: *mut bool) -> rcl_ret_t;
    pub fn rcl_timer_reset(timer: *mut rcl_timer_t) -> rcl_ret_t;
    pub fn rcl_timer_get_allocator(timer: *const rcl_timer_t) -> *const rcl_allocator_t;
    pub fn rcl_timer_get_guard_condition(timer: *const rcl_timer_t) -> *mut rcl_guard_condition_t;
    pub fn rcl_timer_set_on_reset_callback(
        timer: *const rcl_timer_t,
        on_reset_callback: rcl_event_callback_t,
        user_data: *const c_void,
    ) -> rcl_ret_t;
    pub fn rcl_timer_set_on_schedule_change_callback(
        timer: *const rcl_timer_t,
        on_schedule_change_callback: rcl_event_callback_t,
        user_data: *const c_void,
    ) -> rcl_ret_t;
    // type_description_conversions.h
    pub fn rcl_convert_type_description_runtime_to_msg(
        runtime_description: *const rosidl_runtime_c__type_description__TypeDescription,
    ) -> *mut type_description_interfaces__msg__TypeDescription;
    pub fn rcl_convert_type_description_msg_to_runtime(
        description_msg: *const type_description_interfaces__msg__TypeDescription,
    ) -> *mut rosidl_runtime_c__type_description__TypeDescription;
    pub fn rcl_convert_type_source_sequence_runtime_to_msg(
        runtime_type_sources: *const rosidl_runtime_c__type_description__TypeSource__Sequence,
    ) -> *mut type_description_interfaces__msg__TypeSource__Sequence;
    pub fn rcl_convert_type_source_sequence_msg_to_runtime(
        type_sources_msg: *const type_description_interfaces__msg__TypeSource__Sequence,
    ) -> *mut rosidl_runtime_c__type_description__TypeSource__Sequence;
    // type_hash.h
    pub fn rcl_type_description_to_hashable_json(
        type_description: *const type_description_interfaces__msg__TypeDescription,
        output_repr: *mut rcutils_char_array_t,
    ) -> rcl_ret_t;
    pub fn rcl_calculate_type_hash(
        type_description: *const type_description_interfaces__msg__TypeDescription,
        out_type_hash: *mut rosidl_type_hash_t,
    ) -> rcl_ret_t;
    // validate_enclave_name.h
    pub fn rcl_validate_enclave_name(
        enclave: *const c_char,
        validation_result: *mut c_int,
        invalid_index: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_validate_enclave_name_with_size(
        enclave: *const c_char,
        enclave_length: usize,
        validation_result: *mut c_int,
        invalid_index: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_enclave_name_validation_result_string(validation_result: c_int) -> *const c_char;
    // validate_topic_name.h
    pub fn rcl_validate_topic_name(
        topic_name: *const c_char,
        validation_result: *mut c_int,
        invalid_index: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_validate_topic_name_with_size(
        topic_name: *const c_char,
        topic_name_length: usize,
        validation_result: *mut c_int,
        invalid_index: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_topic_name_validation_result_string(validation_result: c_int) -> *const c_char;
    // wait.h
    pub fn rcl_get_zero_initialized_wait_set() -> rcl_wait_set_t;
    pub fn rcl_wait_set_init(
        wait_set: *mut rcl_wait_set_t,
        number_of_subscriptions: usize,
        number_of_guard_conditions: usize,
        number_of_timers: usize,
        number_of_clients: usize,
        number_of_services: usize,
        number_of_events: usize,
        context: *mut rcl_context_t,
        allocator: rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_wait_set_fini(wait_set: *mut rcl_wait_set_t) -> rcl_ret_t;
    pub fn rcl_wait_set_get_allocator(
        wait_set: *const rcl_wait_set_t,
        allocator: *mut rcl_allocator_t,
    ) -> rcl_ret_t;
    pub fn rcl_wait_set_add_subscription(
        wait_set: *mut rcl_wait_set_t,
        subscription: *const rcl_subscription_t,
        index: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_wait_set_clear(wait_set: *mut rcl_wait_set_t) -> rcl_ret_t;
    pub fn rcl_wait_set_resize(
        wait_set: *mut rcl_wait_set_t,
        subscriptions_size: usize,
        guard_conditions_size: usize,
        timers_size: usize,
        clients_size: usize,
        services_size: usize,
        events_size: usize,
    ) -> rcl_ret_t;
    pub fn rcl_wait_set_add_guard_condition(
        wait_set: *mut rcl_wait_set_t,
        guard_condition: *const rcl_guard_condition_t,
        index: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_wait_set_add_timer(
        wait_set: *mut rcl_wait_set_t,
        timer: *const rcl_timer_t,
        index: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_wait_set_add_client(
        wait_set: *mut rcl_wait_set_t,
        client: *const rcl_client_t,
        index: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_wait_set_add_service(
        wait_set: *mut rcl_wait_set_t,
        service: *const rcl_service_t,
        index: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_wait_set_add_event(
        wait_set: *mut rcl_wait_set_t,
        event: *const rcl_event_t,
        index: *mut usize,
    ) -> rcl_ret_t;
    pub fn rcl_wait(wait_set: *mut rcl_wait_set_t, timeout: i64) -> rcl_ret_t;
    pub fn rcl_wait_set_is_valid(wait_set: *const rcl_wait_set_t) -> bool;
}
