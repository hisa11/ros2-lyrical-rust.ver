//! `rmw/*.h`
//!
//! 前半の extern は librmw.so、後半は librmw_implementation.so（と各RMW）が公開する。
//!
//! c-headers: rmw/allocators.h rmw/convert_rcutils_ret_to_rmw_ret.h rmw/discovery_options.h rmw/domain_id.h
//! c-headers: rmw/dynamic_message_type_support.h rmw/enclave.h rmw/error_handling.h rmw/event.h
//! c-headers: rmw/event_callback_type.h rmw/events_statuses/events_statuses.h rmw/features.h
//! c-headers: rmw/get_network_flow_endpoints.h rmw/get_node_info_and_types.h rmw/get_service_endpoint_info.h
//! c-headers: rmw/get_service_names_and_types.h rmw/get_topic_endpoint_info.h rmw/get_topic_names_and_types.h
//! c-headers: rmw/init.h rmw/init_options.h rmw/message_sequence.h rmw/names_and_types.h
//! c-headers: rmw/network_flow_endpoint.h rmw/network_flow_endpoint_array.h rmw/publisher_options.h
//! c-headers: rmw/qos_policy_kind.h rmw/qos_profiles.h rmw/qos_string_conversions.h rmw/ret_types.h rmw/rmw.h
//! c-headers: rmw/sanity_checks.h rmw/security_options.h rmw/serialized_message.h rmw/service_endpoint_info.h
//! c-headers: rmw/service_endpoint_info_array.h rmw/subscription_content_filter_options.h
//! c-headers: rmw/subscription_options.h rmw/time.h rmw/topic_endpoint_info.h rmw/topic_endpoint_info_array.h
//! c-headers: rmw/types.h rmw/validate_full_topic_name.h rmw/validate_namespace.h rmw/validate_node_name.h
use core::ffi::{c_char, c_int, c_uint, c_void};
use core::ptr::null_mut;

use crate::rcutils::{
    rcutils_allocator_t, rcutils_duration_value_t, rcutils_error_state_t, rcutils_error_string_t,
    rcutils_ret_t, rcutils_string_array_t, rcutils_time_point_value_t, rcutils_uint8_array_t,
};
use crate::rosidl::{
    rosidl_message_type_support_t, rosidl_runtime_c__Sequence__bound,
    rosidl_service_type_support_t, rosidl_type_hash_t,
};

/// ヘッダの `rmw_get_zero_initialized_*` が返す値（全メンバーが0かNULL）。
macro_rules! zero_initialized {
    ($($name:ident)*) => {$(
        impl $name {
            // SAFETY: メンバーは整数・bool・生ポインタ・Option<fn>だけで、全ビット0が有効な値になる。
            pub const ZERO: Self = unsafe { core::mem::zeroed() };
        }
    )*};
}

// ---- rmw/ret_types.h ----

pub type rmw_ret_t = i32;
pub const RMW_RET_OK: rmw_ret_t = 0;
pub const RMW_RET_ERROR: rmw_ret_t = 1;
pub const RMW_RET_TIMEOUT: rmw_ret_t = 2;
pub const RMW_RET_UNSUPPORTED: rmw_ret_t = 3;
pub const RMW_RET_BAD_ALLOC: rmw_ret_t = 10;
pub const RMW_RET_INVALID_ARGUMENT: rmw_ret_t = 11;
pub const RMW_RET_INCORRECT_RMW_IMPLEMENTATION: rmw_ret_t = 12;
pub const RMW_RET_NODE_NAME_NON_EXISTENT: rmw_ret_t = 203;

// ---- rmw/error_handling.h ----

pub type rmw_error_string_t = rcutils_error_string_t;
pub type rmw_error_state_t = rcutils_error_state_t;

// ---- rmw/serialized_message.h ----

pub type rmw_serialized_message_t = rcutils_uint8_array_t;

// ---- rmw/time.h ----

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct rmw_time_t {
    pub sec: u64,
    pub nsec: u64,
}

pub type rmw_time_point_value_t = rcutils_time_point_value_t;
pub type rmw_duration_t = rcutils_duration_value_t;

pub const RMW_DURATION_INFINITE: rmw_time_t = rmw_time_t { sec: 9223372036, nsec: 854775807 };
pub const RMW_DURATION_UNSPECIFIED: rmw_time_t = rmw_time_t { sec: 0, nsec: 0 };

// ---- rmw/domain_id.h ----

pub const RMW_DEFAULT_DOMAIN_ID: usize = usize::MAX;

// ---- rmw/discovery_options.h ----

pub type rmw_automatic_discovery_range_t = c_uint;
pub const RMW_AUTOMATIC_DISCOVERY_RANGE_NOT_SET: rmw_automatic_discovery_range_t = 0;
pub const RMW_AUTOMATIC_DISCOVERY_RANGE_OFF: rmw_automatic_discovery_range_t = 1;
pub const RMW_AUTOMATIC_DISCOVERY_RANGE_LOCALHOST: rmw_automatic_discovery_range_t = 2;
pub const RMW_AUTOMATIC_DISCOVERY_RANGE_SUBNET: rmw_automatic_discovery_range_t = 3;
pub const RMW_AUTOMATIC_DISCOVERY_RANGE_SYSTEM_DEFAULT: rmw_automatic_discovery_range_t = 4;

pub const RMW_DISCOVERY_OPTIONS_STATIC_PEERS_MAX_LENGTH: usize = 256;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_peer_address_t {
    pub peer_address: [c_char; RMW_DISCOVERY_OPTIONS_STATIC_PEERS_MAX_LENGTH],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_discovery_options_t {
    pub automatic_discovery_range: rmw_automatic_discovery_range_t,
    pub static_peers: *mut rmw_peer_address_t,
    pub static_peers_count: usize,
    pub allocator: rcutils_allocator_t,
}

// ---- rmw/security_options.h ----

pub type rmw_security_enforcement_policy_t = c_uint;
pub const RMW_SECURITY_ENFORCEMENT_PERMISSIVE: rmw_security_enforcement_policy_t = 0;
pub const RMW_SECURITY_ENFORCEMENT_ENFORCE: rmw_security_enforcement_policy_t = 1;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_security_options_t {
    pub enforce_security: rmw_security_enforcement_policy_t,
    pub security_root_path: *mut c_char,
}

// ---- rmw/init_options.h, rmw/init.h ----

/// 中身はRMW実装ごとに違う。
///
/// c-name: none
#[repr(C)]
pub struct rmw_init_options_impl_t {
    _opaque: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_init_options_t {
    pub instance_id: u64,
    pub implementation_identifier: *const c_char,
    pub domain_id: usize,
    pub security_options: rmw_security_options_t,
    pub discovery_options: rmw_discovery_options_t,
    pub enclave: *mut c_char,
    pub allocator: rcutils_allocator_t,
    pub r#impl: *mut rmw_init_options_impl_t,
}

/// 中身はRMW実装ごとに違う。
///
/// c-name: none
#[repr(C)]
pub struct rmw_context_impl_t {
    _opaque: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_context_t {
    pub instance_id: u64,
    pub implementation_identifier: *const c_char,
    pub options: rmw_init_options_t,
    pub actual_domain_id: usize,
    pub r#impl: *mut rmw_context_impl_t,
}

// ---- rmw/subscription_content_filter_options.h ----

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_subscription_content_filter_options_t {
    pub filter_expression: *mut c_char,
    pub expression_parameters: rcutils_string_array_t,
}

// ---- rmw/types.h ----

pub const RMW_GID_STORAGE_SIZE: usize = 16;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_node_t {
    pub implementation_identifier: *const c_char,
    pub data: *mut c_void,
    pub name: *const c_char,
    pub namespace_: *const c_char,
    pub context: *mut rmw_context_t,
}

pub type rmw_endpoint_type_t = c_uint;
pub const RMW_ENDPOINT_INVALID: rmw_endpoint_type_t = 0;
pub const RMW_ENDPOINT_PUBLISHER: rmw_endpoint_type_t = 1;
pub const RMW_ENDPOINT_SUBSCRIPTION: rmw_endpoint_type_t = 2;
pub const RMW_ENDPOINT_CLIENT: rmw_endpoint_type_t = 3;
pub const RMW_ENDPOINT_SERVER: rmw_endpoint_type_t = 4;

pub type rmw_unique_network_flow_endpoints_requirement_t = c_uint;
pub const RMW_UNIQUE_NETWORK_FLOW_ENDPOINTS_NOT_REQUIRED:
    rmw_unique_network_flow_endpoints_requirement_t = 0;
pub const RMW_UNIQUE_NETWORK_FLOW_ENDPOINTS_STRICTLY_REQUIRED:
    rmw_unique_network_flow_endpoints_requirement_t = 1;
pub const RMW_UNIQUE_NETWORK_FLOW_ENDPOINTS_OPTIONALLY_REQUIRED:
    rmw_unique_network_flow_endpoints_requirement_t = 2;
pub const RMW_UNIQUE_NETWORK_FLOW_ENDPOINTS_SYSTEM_DEFAULT:
    rmw_unique_network_flow_endpoints_requirement_t = 3;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_publisher_options_t {
    pub rmw_specific_publisher_payload: *mut c_void,
    pub require_unique_network_flow_endpoints: rmw_unique_network_flow_endpoints_requirement_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_publisher_t {
    pub implementation_identifier: *const c_char,
    pub data: *mut c_void,
    pub topic_name: *const c_char,
    pub options: rmw_publisher_options_t,
    pub can_loan_messages: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_subscription_options_t {
    pub rmw_specific_subscription_payload: *mut c_void,
    pub ignore_local_publications: bool,
    pub require_unique_network_flow_endpoints: rmw_unique_network_flow_endpoints_requirement_t,
    pub content_filter_options: *mut rmw_subscription_content_filter_options_t,
    pub acceptable_buffer_backends: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_subscription_t {
    pub implementation_identifier: *const c_char,
    pub data: *mut c_void,
    pub topic_name: *const c_char,
    pub options: rmw_subscription_options_t,
    pub can_loan_messages: bool,
    pub is_cft_enabled: bool,
    pub is_cft_supported: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_service_t {
    pub implementation_identifier: *const c_char,
    pub data: *mut c_void,
    pub service_name: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_client_t {
    pub implementation_identifier: *const c_char,
    pub data: *mut c_void,
    pub service_name: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_guard_condition_t {
    pub implementation_identifier: *const c_char,
    pub data: *mut c_void,
    pub context: *mut rmw_context_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_publisher_allocation_t {
    pub implementation_identifier: *const c_char,
    pub data: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_subscription_allocation_t {
    pub implementation_identifier: *const c_char,
    pub data: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_subscriptions_t {
    pub subscriber_count: usize,
    pub subscribers: *mut *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_services_t {
    pub service_count: usize,
    pub services: *mut *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_clients_t {
    pub client_count: usize,
    pub clients: *mut *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_events_t {
    pub event_count: usize,
    pub events: *mut *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_guard_conditions_t {
    pub guard_condition_count: usize,
    pub guard_conditions: *mut *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_wait_set_t {
    pub implementation_identifier: *const c_char,
    pub guard_conditions: *mut rmw_guard_conditions_t,
    pub data: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_request_id_t {
    pub writer_guid: [u8; RMW_GID_STORAGE_SIZE],
    pub sequence_number: i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_service_info_t {
    pub source_timestamp: rmw_time_point_value_t,
    pub received_timestamp: rmw_time_point_value_t,
    pub request_id: rmw_request_id_t,
}

pub type rmw_qos_reliability_policy_t = c_uint;
pub const RMW_QOS_POLICY_RELIABILITY_SYSTEM_DEFAULT: rmw_qos_reliability_policy_t = 0;
pub const RMW_QOS_POLICY_RELIABILITY_RELIABLE: rmw_qos_reliability_policy_t = 1;
pub const RMW_QOS_POLICY_RELIABILITY_BEST_EFFORT: rmw_qos_reliability_policy_t = 2;
pub const RMW_QOS_POLICY_RELIABILITY_UNKNOWN: rmw_qos_reliability_policy_t = 3;
pub const RMW_QOS_POLICY_RELIABILITY_BEST_AVAILABLE: rmw_qos_reliability_policy_t = 4;

pub type rmw_qos_history_policy_t = c_uint;
pub const RMW_QOS_POLICY_HISTORY_SYSTEM_DEFAULT: rmw_qos_history_policy_t = 0;
pub const RMW_QOS_POLICY_HISTORY_KEEP_LAST: rmw_qos_history_policy_t = 1;
pub const RMW_QOS_POLICY_HISTORY_KEEP_ALL: rmw_qos_history_policy_t = 2;
pub const RMW_QOS_POLICY_HISTORY_UNKNOWN: rmw_qos_history_policy_t = 3;

pub type rmw_qos_durability_policy_t = c_uint;
pub const RMW_QOS_POLICY_DURABILITY_SYSTEM_DEFAULT: rmw_qos_durability_policy_t = 0;
pub const RMW_QOS_POLICY_DURABILITY_TRANSIENT_LOCAL: rmw_qos_durability_policy_t = 1;
pub const RMW_QOS_POLICY_DURABILITY_VOLATILE: rmw_qos_durability_policy_t = 2;
pub const RMW_QOS_POLICY_DURABILITY_UNKNOWN: rmw_qos_durability_policy_t = 3;
pub const RMW_QOS_POLICY_DURABILITY_BEST_AVAILABLE: rmw_qos_durability_policy_t = 4;

// 2 は廃止された MANUAL_BY_NODE で、欠番のまま。
pub type rmw_qos_liveliness_policy_t = c_uint;
pub const RMW_QOS_POLICY_LIVELINESS_SYSTEM_DEFAULT: rmw_qos_liveliness_policy_t = 0;
pub const RMW_QOS_POLICY_LIVELINESS_AUTOMATIC: rmw_qos_liveliness_policy_t = 1;
pub const RMW_QOS_POLICY_LIVELINESS_MANUAL_BY_TOPIC: rmw_qos_liveliness_policy_t = 3;
pub const RMW_QOS_POLICY_LIVELINESS_UNKNOWN: rmw_qos_liveliness_policy_t = 4;
pub const RMW_QOS_POLICY_LIVELINESS_BEST_AVAILABLE: rmw_qos_liveliness_policy_t = 5;

pub const RMW_QOS_DEADLINE_DEFAULT: rmw_time_t = RMW_DURATION_UNSPECIFIED;
pub const RMW_QOS_DEADLINE_BEST_AVAILABLE: rmw_time_t =
    rmw_time_t { sec: 9223372036, nsec: 854775806 };
pub const RMW_QOS_LIFESPAN_DEFAULT: rmw_time_t = RMW_DURATION_UNSPECIFIED;
pub const RMW_QOS_LIVELINESS_LEASE_DURATION_DEFAULT: rmw_time_t = RMW_DURATION_UNSPECIFIED;
pub const RMW_QOS_LIVELINESS_LEASE_DURATION_BEST_AVAILABLE: rmw_time_t =
    rmw_time_t { sec: 9223372036, nsec: 854775806 };

pub const RMW_QOS_POLICY_DEPTH_SYSTEM_DEFAULT: usize = 0;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct rmw_qos_profile_t {
    pub history: rmw_qos_history_policy_t,
    pub depth: usize,
    pub reliability: rmw_qos_reliability_policy_t,
    pub durability: rmw_qos_durability_policy_t,
    pub deadline: rmw_time_t,
    pub lifespan: rmw_time_t,
    pub liveliness: rmw_qos_liveliness_policy_t,
    pub liveliness_lease_duration: rmw_time_t,
    pub avoid_ros_namespace_conventions: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_gid_t {
    pub implementation_identifier: *const c_char,
    pub data: [u8; RMW_GID_STORAGE_SIZE],
}

pub const RMW_MESSAGE_INFO_SEQUENCE_NUMBER_UNSUPPORTED: u64 = u64::MAX;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_message_info_t {
    pub source_timestamp: rmw_time_point_value_t,
    pub received_timestamp: rmw_time_point_value_t,
    pub publication_sequence_number: u64,
    pub reception_sequence_number: u64,
    pub publisher_gid: rmw_gid_t,
    pub from_intra_process: bool,
}

pub type rmw_log_severity_t = c_uint;
pub const RMW_LOG_SEVERITY_DEBUG: rmw_log_severity_t = 10;
pub const RMW_LOG_SEVERITY_INFO: rmw_log_severity_t = 20;
pub const RMW_LOG_SEVERITY_WARN: rmw_log_severity_t = 30;
pub const RMW_LOG_SEVERITY_ERROR: rmw_log_severity_t = 40;
pub const RMW_LOG_SEVERITY_FATAL: rmw_log_severity_t = 50;

// ---- rmw/qos_policy_kind.h ----

pub type rmw_qos_policy_kind_t = c_uint;
pub const RMW_QOS_POLICY_INVALID: rmw_qos_policy_kind_t = 1 << 0;
pub const RMW_QOS_POLICY_DURABILITY: rmw_qos_policy_kind_t = 1 << 1;
pub const RMW_QOS_POLICY_DEADLINE: rmw_qos_policy_kind_t = 1 << 2;
pub const RMW_QOS_POLICY_LIVELINESS: rmw_qos_policy_kind_t = 1 << 3;
pub const RMW_QOS_POLICY_RELIABILITY: rmw_qos_policy_kind_t = 1 << 4;
pub const RMW_QOS_POLICY_HISTORY: rmw_qos_policy_kind_t = 1 << 5;
pub const RMW_QOS_POLICY_LIFESPAN: rmw_qos_policy_kind_t = 1 << 6;
pub const RMW_QOS_POLICY_DEPTH: rmw_qos_policy_kind_t = 1 << 7;
pub const RMW_QOS_POLICY_LIVELINESS_LEASE_DURATION: rmw_qos_policy_kind_t = 1 << 8;
pub const RMW_QOS_POLICY_AVOID_ROS_NAMESPACE_CONVENTIONS: rmw_qos_policy_kind_t = 1 << 9;

// ---- rmw/qos_profiles.h ----

pub const rmw_qos_profile_default: rmw_qos_profile_t = rmw_qos_profile_t {
    history: RMW_QOS_POLICY_HISTORY_KEEP_LAST,
    depth: 10,
    reliability: RMW_QOS_POLICY_RELIABILITY_RELIABLE,
    durability: RMW_QOS_POLICY_DURABILITY_VOLATILE,
    deadline: RMW_QOS_DEADLINE_DEFAULT,
    lifespan: RMW_QOS_LIFESPAN_DEFAULT,
    liveliness: RMW_QOS_POLICY_LIVELINESS_SYSTEM_DEFAULT,
    liveliness_lease_duration: RMW_QOS_LIVELINESS_LEASE_DURATION_DEFAULT,
    avoid_ros_namespace_conventions: false,
};
pub const rmw_qos_profile_sensor_data: rmw_qos_profile_t = rmw_qos_profile_t {
    depth: 5,
    reliability: RMW_QOS_POLICY_RELIABILITY_BEST_EFFORT,
    ..rmw_qos_profile_default
};
pub const rmw_qos_profile_parameters: rmw_qos_profile_t =
    rmw_qos_profile_t { depth: 1000, ..rmw_qos_profile_default };
pub const rmw_qos_profile_services_default: rmw_qos_profile_t = rmw_qos_profile_default;
pub const rmw_qos_profile_parameter_events: rmw_qos_profile_t =
    rmw_qos_profile_t { depth: 1000, ..rmw_qos_profile_default };
pub const rmw_qos_profile_rosout_default: rmw_qos_profile_t = rmw_qos_profile_t {
    depth: 1000,
    durability: RMW_QOS_POLICY_DURABILITY_TRANSIENT_LOCAL,
    lifespan: rmw_time_t { sec: 10, nsec: 0 },
    ..rmw_qos_profile_default
};
pub const rmw_qos_profile_system_default: rmw_qos_profile_t = rmw_qos_profile_t {
    history: RMW_QOS_POLICY_HISTORY_SYSTEM_DEFAULT,
    depth: RMW_QOS_POLICY_DEPTH_SYSTEM_DEFAULT,
    reliability: RMW_QOS_POLICY_RELIABILITY_SYSTEM_DEFAULT,
    durability: RMW_QOS_POLICY_DURABILITY_SYSTEM_DEFAULT,
    ..rmw_qos_profile_default
};
pub const rmw_qos_profile_best_available: rmw_qos_profile_t = rmw_qos_profile_t {
    reliability: RMW_QOS_POLICY_RELIABILITY_BEST_AVAILABLE,
    durability: RMW_QOS_POLICY_DURABILITY_BEST_AVAILABLE,
    deadline: RMW_QOS_DEADLINE_BEST_AVAILABLE,
    liveliness: RMW_QOS_POLICY_LIVELINESS_BEST_AVAILABLE,
    liveliness_lease_duration: RMW_QOS_LIVELINESS_LEASE_DURATION_BEST_AVAILABLE,
    ..rmw_qos_profile_default
};
pub const rmw_qos_profile_unknown: rmw_qos_profile_t = rmw_qos_profile_t {
    history: RMW_QOS_POLICY_HISTORY_UNKNOWN,
    depth: RMW_QOS_POLICY_DEPTH_SYSTEM_DEFAULT,
    reliability: RMW_QOS_POLICY_RELIABILITY_UNKNOWN,
    durability: RMW_QOS_POLICY_DURABILITY_UNKNOWN,
    liveliness: RMW_QOS_POLICY_LIVELINESS_UNKNOWN,
    ..rmw_qos_profile_default
};

pub type rmw_qos_compatibility_type_t = c_uint;
pub const RMW_QOS_COMPATIBILITY_OK: rmw_qos_compatibility_type_t = 0;
pub const RMW_QOS_COMPATIBILITY_WARNING: rmw_qos_compatibility_type_t = 1;
pub const RMW_QOS_COMPATIBILITY_ERROR: rmw_qos_compatibility_type_t = 2;

// ---- rmw/event.h, rmw/event_callback_type.h ----

pub type rmw_event_type_t = c_uint;
pub const RMW_EVENT_INVALID: rmw_event_type_t = 0;
pub const RMW_EVENT_LIVELINESS_CHANGED: rmw_event_type_t = 1;
pub const RMW_EVENT_REQUESTED_DEADLINE_MISSED: rmw_event_type_t = 2;
pub const RMW_EVENT_REQUESTED_QOS_INCOMPATIBLE: rmw_event_type_t = 3;
pub const RMW_EVENT_MESSAGE_LOST: rmw_event_type_t = 4;
pub const RMW_EVENT_SUBSCRIPTION_INCOMPATIBLE_TYPE: rmw_event_type_t = 5;
pub const RMW_EVENT_SUBSCRIPTION_MATCHED: rmw_event_type_t = 6;
pub const RMW_EVENT_LIVELINESS_LOST: rmw_event_type_t = 7;
pub const RMW_EVENT_OFFERED_DEADLINE_MISSED: rmw_event_type_t = 8;
pub const RMW_EVENT_OFFERED_QOS_INCOMPATIBLE: rmw_event_type_t = 9;
pub const RMW_EVENT_PUBLISHER_INCOMPATIBLE_TYPE: rmw_event_type_t = 10;
pub const RMW_EVENT_PUBLICATION_MATCHED: rmw_event_type_t = 11;
pub const RMW_EVENT_TYPE_MAX: rmw_event_type_t = 12;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_event_t {
    pub implementation_identifier: *const c_char,
    pub data: *mut c_void,
    pub event_type: rmw_event_type_t,
}

pub type rmw_event_callback_t =
    Option<unsafe extern "C" fn(user_data: *const c_void, number_of_events: usize)>;

// ---- rmw/events_statuses/*.h ----

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_qos_incompatible_event_status_t {
    pub total_count: i32,
    pub total_count_change: i32,
    pub last_policy_kind: rmw_qos_policy_kind_t,
}
pub type rmw_requested_qos_incompatible_event_status_t = rmw_qos_incompatible_event_status_t;
pub type rmw_offered_qos_incompatible_event_status_t = rmw_qos_incompatible_event_status_t;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_incompatible_type_status_t {
    pub total_count: i32,
    pub total_count_change: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_liveliness_changed_status_t {
    pub alive_count: i32,
    pub not_alive_count: i32,
    pub alive_count_change: i32,
    pub not_alive_count_change: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_liveliness_lost_status_t {
    pub total_count: i32,
    pub total_count_change: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_matched_status_t {
    pub total_count: usize,
    pub total_count_change: usize,
    pub current_count: usize,
    pub current_count_change: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_message_lost_status_t {
    pub total_count: usize,
    pub total_count_change: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_offered_deadline_missed_status_t {
    pub total_count: i32,
    pub total_count_change: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_requested_deadline_missed_status_t {
    pub total_count: i32,
    pub total_count_change: i32,
}

// ---- rmw/features.h ----

pub type rmw_feature_t = c_uint;
pub const RMW_FEATURE_MESSAGE_INFO_PUBLICATION_SEQUENCE_NUMBER: rmw_feature_t = 0;
pub const RMW_FEATURE_MESSAGE_INFO_RECEPTION_SEQUENCE_NUMBER: rmw_feature_t = 1;
pub const RMW_MIDDLEWARE_SUPPORTS_TYPE_DISCOVERY: rmw_feature_t = 2;
pub const RMW_MIDDLEWARE_CAN_TAKE_DYNAMIC_MESSAGE: rmw_feature_t = 3;

// ---- rmw/message_sequence.h ----

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_message_sequence_t {
    pub data: *mut *mut c_void,
    pub size: usize,
    pub capacity: usize,
    pub allocator: *mut rcutils_allocator_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_message_info_sequence_t {
    pub data: *mut rmw_message_info_t,
    pub size: usize,
    pub capacity: usize,
    pub allocator: *mut rcutils_allocator_t,
}

// ---- rmw/names_and_types.h ----

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_names_and_types_t {
    pub names: rcutils_string_array_t,
    pub types: *mut rcutils_string_array_t,
}

// ---- rmw/network_flow_endpoint.h, rmw/network_flow_endpoint_array.h ----

pub type rmw_transport_protocol_t = c_uint;
pub const RMW_TRANSPORT_PROTOCOL_UNKNOWN: rmw_transport_protocol_t = 0;
pub const RMW_TRANSPORT_PROTOCOL_UDP: rmw_transport_protocol_t = 1;
pub const RMW_TRANSPORT_PROTOCOL_TCP: rmw_transport_protocol_t = 2;
pub const RMW_TRANSPORT_PROTOCOL_COUNT: rmw_transport_protocol_t = 3;

pub type rmw_internet_protocol_t = c_uint;
pub const RMW_INTERNET_PROTOCOL_UNKNOWN: rmw_internet_protocol_t = 0;
pub const RMW_INTERNET_PROTOCOL_IPV4: rmw_internet_protocol_t = 1;
pub const RMW_INTERNET_PROTOCOL_IPV6: rmw_internet_protocol_t = 2;
pub const RMW_INTERNET_PROTOCOL_COUNT: rmw_internet_protocol_t = 3;

pub const RMW_INET_ADDRSTRLEN: usize = 48;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_network_flow_endpoint_t {
    pub transport_protocol: rmw_transport_protocol_t,
    pub internet_protocol: rmw_internet_protocol_t,
    pub transport_port: u16,
    pub flow_label: u32,
    pub dscp: u8,
    pub internet_address: [c_char; RMW_INET_ADDRSTRLEN],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_network_flow_endpoint_array_t {
    pub size: usize,
    pub network_flow_endpoint: *mut rmw_network_flow_endpoint_t,
    pub allocator: *mut rcutils_allocator_t,
}

// ---- rmw/topic_endpoint_info.h, rmw/topic_endpoint_info_array.h ----

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_topic_endpoint_info_t {
    pub node_name: *const c_char,
    pub node_namespace: *const c_char,
    pub topic_type: *const c_char,
    pub topic_type_hash: rosidl_type_hash_t,
    pub endpoint_type: rmw_endpoint_type_t,
    pub endpoint_gid: [u8; RMW_GID_STORAGE_SIZE],
    pub qos_profile: rmw_qos_profile_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_topic_endpoint_info_array_t {
    pub size: usize,
    pub info_array: *mut rmw_topic_endpoint_info_t,
}

// ---- rmw/service_endpoint_info.h, rmw/service_endpoint_info_array.h ----

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_service_endpoint_info_t {
    pub node_name: *const c_char,
    pub node_namespace: *const c_char,
    pub service_type: *const c_char,
    pub service_type_hash: rosidl_type_hash_t,
    pub endpoint_type: rmw_endpoint_type_t,
    pub endpoint_count: usize,
    pub endpoint_gids: *mut [u8; RMW_GID_STORAGE_SIZE],
    pub qos_profiles: *mut rmw_qos_profile_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rmw_service_endpoint_info_array_t {
    pub size: usize,
    pub info_array: *mut rmw_service_endpoint_info_t,
}

// ---- rmw/dynamic_message_type_support.h ----
// 型は rosidl_dynamic_typesupport のもの。rmwはポインタを素通しするだけなので中身を持たない。

/// c-name: none
#[repr(C)]
pub struct rosidl_dynamic_typesupport_dynamic_data_t {
    _opaque: [u8; 0],
}

/// c-name: none
#[repr(C)]
pub struct rosidl_dynamic_typesupport_serialization_support_t {
    _opaque: [u8; 0],
}

// ---- rmw/validate_*.h ----

pub const RMW_TOPIC_VALID: c_int = 0;
pub const RMW_TOPIC_INVALID_IS_EMPTY_STRING: c_int = 1;
pub const RMW_TOPIC_INVALID_NOT_ABSOLUTE: c_int = 2;
pub const RMW_TOPIC_INVALID_ENDS_WITH_FORWARD_SLASH: c_int = 3;
pub const RMW_TOPIC_INVALID_CONTAINS_UNALLOWED_CHARACTERS: c_int = 4;
pub const RMW_TOPIC_INVALID_CONTAINS_REPEATED_FORWARD_SLASH: c_int = 5;
pub const RMW_TOPIC_INVALID_NAME_TOKEN_STARTS_WITH_NUMBER: c_int = 6;
pub const RMW_TOPIC_INVALID_TOO_LONG: c_int = 7;
pub const RMW_TOPIC_MAX_NAME_LENGTH: usize = 255 - 8;

pub const RMW_NAMESPACE_VALID: c_int = 0;
pub const RMW_NAMESPACE_INVALID_IS_EMPTY_STRING: c_int = 1;
pub const RMW_NAMESPACE_INVALID_NOT_ABSOLUTE: c_int = 2;
pub const RMW_NAMESPACE_INVALID_ENDS_WITH_FORWARD_SLASH: c_int = 3;
pub const RMW_NAMESPACE_INVALID_CONTAINS_UNALLOWED_CHARACTERS: c_int = 4;
pub const RMW_NAMESPACE_INVALID_CONTAINS_REPEATED_FORWARD_SLASH: c_int = 5;
pub const RMW_NAMESPACE_INVALID_NAME_TOKEN_STARTS_WITH_NUMBER: c_int = 6;
pub const RMW_NAMESPACE_INVALID_TOO_LONG: c_int = 7;
pub const RMW_NAMESPACE_MAX_LENGTH: usize = RMW_TOPIC_MAX_NAME_LENGTH - 2;

pub const RMW_NODE_NAME_VALID: c_int = 0;
pub const RMW_NODE_NAME_INVALID_IS_EMPTY_STRING: c_int = 1;
pub const RMW_NODE_NAME_INVALID_CONTAINS_UNALLOWED_CHARACTERS: c_int = 2;
pub const RMW_NODE_NAME_INVALID_STARTS_WITH_NUMBER: c_int = 3;
pub const RMW_NODE_NAME_INVALID_TOO_LONG: c_int = 4;
pub const RMW_NODE_NAME_MAX_NAME_LENGTH: usize = 255;

zero_initialized! {
    rmw_peer_address_t rmw_discovery_options_t rmw_security_options_t rmw_init_options_t rmw_context_t
    rmw_subscription_content_filter_options_t rmw_node_t rmw_publisher_t rmw_subscription_t
    rmw_service_t rmw_client_t rmw_guard_condition_t rmw_publisher_allocation_t
    rmw_subscription_allocation_t rmw_subscriptions_t rmw_services_t rmw_clients_t rmw_events_t
    rmw_guard_conditions_t rmw_wait_set_t rmw_request_id_t rmw_service_info_t rmw_gid_t
    rmw_message_info_t rmw_event_t rmw_qos_incompatible_event_status_t rmw_incompatible_type_status_t
    rmw_liveliness_changed_status_t rmw_liveliness_lost_status_t rmw_matched_status_t
    rmw_message_lost_status_t rmw_offered_deadline_missed_status_t
    rmw_requested_deadline_missed_status_t rmw_message_sequence_t rmw_message_info_sequence_t
    rmw_names_and_types_t rmw_network_flow_endpoint_t rmw_network_flow_endpoint_array_t
    rmw_topic_endpoint_info_t rmw_topic_endpoint_info_array_t rmw_service_endpoint_info_t
    rmw_service_endpoint_info_array_t
}

/// `rmw_get_default_publisher_options`
impl Default for rmw_publisher_options_t {
    fn default() -> Self {
        Self {
            rmw_specific_publisher_payload: null_mut(),
            require_unique_network_flow_endpoints: RMW_UNIQUE_NETWORK_FLOW_ENDPOINTS_NOT_REQUIRED,
        }
    }
}

/// `rmw_get_default_subscription_options`
impl Default for rmw_subscription_options_t {
    fn default() -> Self {
        Self {
            rmw_specific_subscription_payload: null_mut(),
            ignore_local_publications: false,
            require_unique_network_flow_endpoints: RMW_UNIQUE_NETWORK_FLOW_ENDPOINTS_NOT_REQUIRED,
            content_filter_options: null_mut(),
            acceptable_buffer_backends: core::ptr::null(),
        }
    }
}

// librmw.so
unsafe extern "C" {
    // rmw/allocators.h
    pub fn rmw_allocate(size: usize) -> *mut c_void;
    pub fn rmw_free(pointer: *mut c_void);
    pub fn rmw_node_allocate() -> *mut rmw_node_t;
    pub fn rmw_node_free(node: *mut rmw_node_t);
    pub fn rmw_publisher_allocate() -> *mut rmw_publisher_t;
    pub fn rmw_publisher_free(publisher: *mut rmw_publisher_t);
    pub fn rmw_subscription_allocate() -> *mut rmw_subscription_t;
    pub fn rmw_subscription_free(subscription: *mut rmw_subscription_t);
    pub fn rmw_guard_condition_allocate() -> *mut rmw_guard_condition_t;
    pub fn rmw_guard_condition_free(guard_condition: *mut rmw_guard_condition_t);
    pub fn rmw_client_allocate() -> *mut rmw_client_t;
    pub fn rmw_client_free(client: *mut rmw_client_t);
    pub fn rmw_service_allocate() -> *mut rmw_service_t;
    pub fn rmw_service_free(service: *mut rmw_service_t);
    pub fn rmw_wait_set_allocate() -> *mut rmw_wait_set_t;
    pub fn rmw_wait_set_free(wait_set: *mut rmw_wait_set_t);

    // rmw/convert_rcutils_ret_to_rmw_ret.h
    pub fn rmw_convert_rcutils_ret_to_rmw_ret(rcutils_ret: rcutils_ret_t) -> rmw_ret_t;

    // rmw/discovery_options.h
    pub fn rmw_get_zero_initialized_discovery_options() -> rmw_discovery_options_t;
    pub fn rmw_discovery_options_init(
        discovery_options: *mut rmw_discovery_options_t,
        size: usize,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_discovery_options_equal(
        left: *const rmw_discovery_options_t,
        right: *const rmw_discovery_options_t,
        result: *mut bool,
    ) -> rmw_ret_t;
    pub fn rmw_discovery_options_copy(
        src: *const rmw_discovery_options_t,
        allocator: *mut rcutils_allocator_t,
        dst: *mut rmw_discovery_options_t,
    ) -> rmw_ret_t;
    pub fn rmw_discovery_options_fini(discovery_options: *mut rmw_discovery_options_t)
    -> rmw_ret_t;

    // rmw/enclave.h
    pub fn rmw_enclave_options_copy(
        src: *const c_char,
        allocator: *const rcutils_allocator_t,
        dst: *mut *mut c_char,
    ) -> rmw_ret_t;
    pub fn rmw_enclave_options_fini(
        enclave_options: *mut c_char,
        allocator: *const rcutils_allocator_t,
    ) -> rmw_ret_t;

    // rmw/event.h
    pub fn rmw_get_zero_initialized_event() -> rmw_event_t;
    pub fn rmw_event_fini(event: *mut rmw_event_t) -> rmw_ret_t;

    // rmw/init.h, rmw/init_options.h
    pub fn rmw_get_zero_initialized_context() -> rmw_context_t;
    pub fn rmw_get_zero_initialized_init_options() -> rmw_init_options_t;

    // rmw/message_sequence.h
    pub fn rmw_get_zero_initialized_message_sequence() -> rmw_message_sequence_t;
    pub fn rmw_message_sequence_init(
        sequence: *mut rmw_message_sequence_t,
        size: usize,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_message_sequence_fini(sequence: *mut rmw_message_sequence_t) -> rmw_ret_t;
    pub fn rmw_get_zero_initialized_message_info_sequence() -> rmw_message_info_sequence_t;
    pub fn rmw_message_info_sequence_init(
        sequence: *mut rmw_message_info_sequence_t,
        size: usize,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_message_info_sequence_fini(sequence: *mut rmw_message_info_sequence_t)
    -> rmw_ret_t;

    // rmw/names_and_types.h
    pub fn rmw_get_zero_initialized_names_and_types() -> rmw_names_and_types_t;
    pub fn rmw_names_and_types_check_zero(names_and_types: *mut rmw_names_and_types_t)
    -> rmw_ret_t;
    pub fn rmw_names_and_types_init(
        names_and_types: *mut rmw_names_and_types_t,
        size: usize,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_names_and_types_fini(names_and_types: *mut rmw_names_and_types_t) -> rmw_ret_t;

    // rmw/network_flow_endpoint.h
    pub fn rmw_get_zero_initialized_network_flow_endpoint() -> rmw_network_flow_endpoint_t;
    pub fn rmw_network_flow_endpoint_get_transport_protocol_string(
        transport_protocol: rmw_transport_protocol_t,
    ) -> *const c_char;
    pub fn rmw_network_flow_endpoint_get_internet_protocol_string(
        internet_protocol: rmw_internet_protocol_t,
    ) -> *const c_char;
    pub fn rmw_network_flow_endpoint_set_internet_address(
        network_flow_endpoint: *mut rmw_network_flow_endpoint_t,
        internet_address: *const c_char,
        size: usize,
    ) -> rmw_ret_t;

    // rmw/network_flow_endpoint_array.h
    pub fn rmw_get_zero_initialized_network_flow_endpoint_array()
    -> rmw_network_flow_endpoint_array_t;
    pub fn rmw_network_flow_endpoint_array_check_zero(
        network_flow_endpoint_array: *const rmw_network_flow_endpoint_array_t,
    ) -> rmw_ret_t;
    pub fn rmw_network_flow_endpoint_array_init(
        network_flow_endpoint_array: *mut rmw_network_flow_endpoint_array_t,
        size: usize,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_network_flow_endpoint_array_fini(
        network_flow_endpoint_array: *mut rmw_network_flow_endpoint_array_t,
    ) -> rmw_ret_t;

    // rmw/publisher_options.h, rmw/subscription_options.h
    pub fn rmw_get_default_publisher_options() -> rmw_publisher_options_t;
    pub fn rmw_get_default_subscription_options() -> rmw_subscription_options_t;

    // rmw/qos_string_conversions.h
    pub fn rmw_qos_policy_kind_to_str(kind: rmw_qos_policy_kind_t) -> *const c_char;
    pub fn rmw_qos_durability_policy_to_str(value: rmw_qos_durability_policy_t) -> *const c_char;
    pub fn rmw_qos_history_policy_to_str(value: rmw_qos_history_policy_t) -> *const c_char;
    pub fn rmw_qos_liveliness_policy_to_str(value: rmw_qos_liveliness_policy_t) -> *const c_char;
    pub fn rmw_qos_reliability_policy_to_str(value: rmw_qos_reliability_policy_t)
    -> *const c_char;
    pub fn rmw_qos_policy_kind_from_str(str: *const c_char) -> rmw_qos_policy_kind_t;
    pub fn rmw_qos_durability_policy_from_str(str: *const c_char) -> rmw_qos_durability_policy_t;
    pub fn rmw_qos_history_policy_from_str(str: *const c_char) -> rmw_qos_history_policy_t;
    pub fn rmw_qos_liveliness_policy_from_str(str: *const c_char) -> rmw_qos_liveliness_policy_t;
    pub fn rmw_qos_reliability_policy_from_str(str: *const c_char)
    -> rmw_qos_reliability_policy_t;

    // rmw/sanity_checks.h
    pub fn rmw_check_zero_rmw_string_array(array: *mut rcutils_string_array_t) -> rmw_ret_t;

    // rmw/security_options.h
    pub fn rmw_get_zero_initialized_security_options() -> rmw_security_options_t;
    pub fn rmw_get_default_security_options() -> rmw_security_options_t;
    pub fn rmw_security_options_copy(
        src: *const rmw_security_options_t,
        allocator: *const rcutils_allocator_t,
        dst: *mut rmw_security_options_t,
    ) -> rmw_ret_t;
    pub fn rmw_security_options_set_root_path(
        security_root_path: *const c_char,
        allocator: *const rcutils_allocator_t,
        security_options: *mut rmw_security_options_t,
    ) -> rmw_ret_t;
    pub fn rmw_security_options_fini(
        security_options: *mut rmw_security_options_t,
        allocator: *const rcutils_allocator_t,
    ) -> rmw_ret_t;

    // rmw/service_endpoint_info.h
    pub fn rmw_get_zero_initialized_service_endpoint_info() -> rmw_service_endpoint_info_t;
    pub fn rmw_service_endpoint_info_fini(
        service_endpoint_info: *mut rmw_service_endpoint_info_t,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_service_endpoint_info_set_service_type(
        service_endpoint_info: *mut rmw_service_endpoint_info_t,
        service_type: *const c_char,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_service_endpoint_info_set_service_type_hash(
        service_endpoint_info: *mut rmw_service_endpoint_info_t,
        type_hash: *const rosidl_type_hash_t,
    ) -> rmw_ret_t;
    pub fn rmw_service_endpoint_info_set_node_name(
        service_endpoint_info: *mut rmw_service_endpoint_info_t,
        node_name: *const c_char,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_service_endpoint_info_set_node_namespace(
        service_endpoint_info: *mut rmw_service_endpoint_info_t,
        node_namespace: *const c_char,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_service_endpoint_info_set_endpoint_type(
        service_endpoint_info: *mut rmw_service_endpoint_info_t,
        r#type: rmw_endpoint_type_t,
    ) -> rmw_ret_t;
    pub fn rmw_service_endpoint_info_set_endpoint_count(
        service_endpoint_info: *mut rmw_service_endpoint_info_t,
        endpoint_count: usize,
    ) -> rmw_ret_t;
    pub fn rmw_service_endpoint_info_set_gids(
        service_endpoint_info: *mut rmw_service_endpoint_info_t,
        gids: *const u8,
        endpoint_count: usize,
        size: usize,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_service_endpoint_info_set_qos_profiles(
        service_endpoint_info: *mut rmw_service_endpoint_info_t,
        qos_profiles: *const rmw_qos_profile_t,
        endpoint_count: usize,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;

    // rmw/service_endpoint_info_array.h
    pub fn rmw_get_zero_initialized_service_endpoint_info_array()
    -> rmw_service_endpoint_info_array_t;
    pub fn rmw_service_endpoint_info_array_check_zero(
        service_endpoint_info_array: *mut rmw_service_endpoint_info_array_t,
    ) -> rmw_ret_t;
    pub fn rmw_service_endpoint_info_array_init_with_size(
        service_endpoint_info_array: *mut rmw_service_endpoint_info_array_t,
        size: usize,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_service_endpoint_info_array_fini(
        service_endpoint_info_array: *mut rmw_service_endpoint_info_array_t,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;

    // rmw/subscription_content_filter_options.h
    pub fn rmw_get_zero_initialized_content_filter_options()
    -> rmw_subscription_content_filter_options_t;
    pub fn rmw_subscription_content_filter_options_init(
        filter_expression: *const c_char,
        expression_parameters_argc: usize,
        expression_parameter_argv: *mut *const c_char,
        allocator: *const rcutils_allocator_t,
        options: *mut rmw_subscription_content_filter_options_t,
    ) -> rmw_ret_t;
    pub fn rmw_subscription_content_filter_options_set(
        filter_expression: *const c_char,
        expression_parameters_argc: usize,
        expression_parameter_argv: *mut *const c_char,
        allocator: *const rcutils_allocator_t,
        options: *mut rmw_subscription_content_filter_options_t,
    ) -> rmw_ret_t;
    pub fn rmw_subscription_content_filter_options_copy(
        src: *const rmw_subscription_content_filter_options_t,
        allocator: *const rcutils_allocator_t,
        dst: *mut rmw_subscription_content_filter_options_t,
    ) -> rmw_ret_t;
    pub fn rmw_subscription_content_filter_options_fini(
        options: *mut rmw_subscription_content_filter_options_t,
        allocator: *const rcutils_allocator_t,
    ) -> rmw_ret_t;

    // rmw/time.h
    pub fn rmw_time_equal(left: rmw_time_t, right: rmw_time_t) -> bool;
    pub fn rmw_time_total_nsec(time: rmw_time_t) -> rmw_duration_t;
    pub fn rmw_time_from_nsec(nanoseconds: rmw_duration_t) -> rmw_time_t;
    pub fn rmw_time_normalize(time: rmw_time_t) -> rmw_time_t;

    // rmw/topic_endpoint_info.h
    pub fn rmw_get_zero_initialized_topic_endpoint_info() -> rmw_topic_endpoint_info_t;
    pub fn rmw_topic_endpoint_info_fini(
        topic_endpoint_info: *mut rmw_topic_endpoint_info_t,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_topic_endpoint_info_set_topic_type(
        topic_endpoint_info: *mut rmw_topic_endpoint_info_t,
        topic_type: *const c_char,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_topic_endpoint_info_set_topic_type_hash(
        topic_endpoint_info: *mut rmw_topic_endpoint_info_t,
        type_hash: *const rosidl_type_hash_t,
    ) -> rmw_ret_t;
    pub fn rmw_topic_endpoint_info_set_node_name(
        topic_endpoint_info: *mut rmw_topic_endpoint_info_t,
        node_name: *const c_char,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_topic_endpoint_info_set_node_namespace(
        topic_endpoint_info: *mut rmw_topic_endpoint_info_t,
        node_namespace: *const c_char,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_topic_endpoint_info_set_endpoint_type(
        topic_endpoint_info: *mut rmw_topic_endpoint_info_t,
        r#type: rmw_endpoint_type_t,
    ) -> rmw_ret_t;
    pub fn rmw_topic_endpoint_info_set_gid(
        topic_endpoint_info: *mut rmw_topic_endpoint_info_t,
        gid: *const u8,
        size: usize,
    ) -> rmw_ret_t;
    pub fn rmw_topic_endpoint_info_set_qos_profile(
        topic_endpoint_info: *mut rmw_topic_endpoint_info_t,
        qos_profile: *const rmw_qos_profile_t,
    ) -> rmw_ret_t;

    // rmw/topic_endpoint_info_array.h
    pub fn rmw_get_zero_initialized_topic_endpoint_info_array() -> rmw_topic_endpoint_info_array_t;
    pub fn rmw_topic_endpoint_info_array_check_zero(
        topic_endpoint_info_array: *mut rmw_topic_endpoint_info_array_t,
    ) -> rmw_ret_t;
    pub fn rmw_topic_endpoint_info_array_init_with_size(
        topic_endpoint_info_array: *mut rmw_topic_endpoint_info_array_t,
        size: usize,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_topic_endpoint_info_array_fini(
        topic_endpoint_info_array: *mut rmw_topic_endpoint_info_array_t,
        allocator: *mut rcutils_allocator_t,
    ) -> rmw_ret_t;

    // rmw/types.h
    pub fn rmw_get_zero_initialized_message_info() -> rmw_message_info_t;

    // rmw/validate_*.h
    pub fn rmw_validate_full_topic_name(
        topic_name: *const c_char,
        validation_result: *mut c_int,
        invalid_index: *mut usize,
    ) -> rmw_ret_t;
    pub fn rmw_validate_full_topic_name_with_size(
        topic_name: *const c_char,
        topic_name_length: usize,
        validation_result: *mut c_int,
        invalid_index: *mut usize,
    ) -> rmw_ret_t;
    pub fn rmw_full_topic_name_validation_result_string(validation_result: c_int)
    -> *const c_char;
    pub fn rmw_validate_namespace(
        namespace_: *const c_char,
        validation_result: *mut c_int,
        invalid_index: *mut usize,
    ) -> rmw_ret_t;
    pub fn rmw_validate_namespace_with_size(
        namespace_: *const c_char,
        namespace_length: usize,
        validation_result: *mut c_int,
        invalid_index: *mut usize,
    ) -> rmw_ret_t;
    pub fn rmw_namespace_validation_result_string(validation_result: c_int) -> *const c_char;
    pub fn rmw_validate_node_name(
        node_name: *const c_char,
        validation_result: *mut c_int,
        invalid_index: *mut usize,
    ) -> rmw_ret_t;
    pub fn rmw_validate_node_name_with_size(
        node_name: *const c_char,
        node_name_length: usize,
        validation_result: *mut c_int,
        invalid_index: *mut usize,
    ) -> rmw_ret_t;
    pub fn rmw_node_name_validation_result_string(validation_result: c_int) -> *const c_char;
}

// librmw_implementation.so（実体は RMW_IMPLEMENTATION で選ばれたRMW）
unsafe extern "C" {
    // rmw/init.h, rmw/init_options.h
    pub fn rmw_init_options_init(
        init_options: *mut rmw_init_options_t,
        allocator: rcutils_allocator_t,
    ) -> rmw_ret_t;
    pub fn rmw_init_options_copy(
        src: *const rmw_init_options_t,
        dst: *mut rmw_init_options_t,
    ) -> rmw_ret_t;
    pub fn rmw_init_options_fini(init_options: *mut rmw_init_options_t) -> rmw_ret_t;
    pub fn rmw_init(options: *const rmw_init_options_t, context: *mut rmw_context_t) -> rmw_ret_t;
    pub fn rmw_shutdown(context: *mut rmw_context_t) -> rmw_ret_t;
    pub fn rmw_context_fini(context: *mut rmw_context_t) -> rmw_ret_t;

    // rmw/rmw.h
    pub fn rmw_get_implementation_identifier() -> *const c_char;
    pub fn rmw_get_serialization_format() -> *const c_char;
    pub fn rmw_create_node(
        context: *mut rmw_context_t,
        name: *const c_char,
        namespace_: *const c_char,
    ) -> *mut rmw_node_t;
    pub fn rmw_destroy_node(node: *mut rmw_node_t) -> rmw_ret_t;
    pub fn rmw_node_get_graph_guard_condition(
        node: *const rmw_node_t,
    ) -> *const rmw_guard_condition_t;
    pub fn rmw_init_publisher_allocation(
        type_support: *const rosidl_message_type_support_t,
        message_bounds: *const rosidl_runtime_c__Sequence__bound,
        allocation: *mut rmw_publisher_allocation_t,
    ) -> rmw_ret_t;
    pub fn rmw_fini_publisher_allocation(allocation: *mut rmw_publisher_allocation_t)
    -> rmw_ret_t;
    pub fn rmw_create_publisher(
        node: *const rmw_node_t,
        type_support: *const rosidl_message_type_support_t,
        topic_name: *const c_char,
        qos_profile: *const rmw_qos_profile_t,
        publisher_options: *const rmw_publisher_options_t,
    ) -> *mut rmw_publisher_t;
    pub fn rmw_destroy_publisher(
        node: *mut rmw_node_t,
        publisher: *mut rmw_publisher_t,
    ) -> rmw_ret_t;
    pub fn rmw_borrow_loaned_message(
        publisher: *const rmw_publisher_t,
        type_support: *const rosidl_message_type_support_t,
        ros_message: *mut *mut c_void,
    ) -> rmw_ret_t;
    pub fn rmw_return_loaned_message_from_publisher(
        publisher: *const rmw_publisher_t,
        loaned_message: *mut c_void,
    ) -> rmw_ret_t;
    pub fn rmw_publish(
        publisher: *const rmw_publisher_t,
        ros_message: *const c_void,
        allocation: *mut rmw_publisher_allocation_t,
    ) -> rmw_ret_t;
    pub fn rmw_publish_loaned_message(
        publisher: *const rmw_publisher_t,
        ros_message: *mut c_void,
        allocation: *mut rmw_publisher_allocation_t,
    ) -> rmw_ret_t;
    pub fn rmw_publisher_count_matched_subscriptions(
        publisher: *const rmw_publisher_t,
        subscription_count: *mut usize,
    ) -> rmw_ret_t;
    pub fn rmw_publisher_get_actual_qos(
        publisher: *const rmw_publisher_t,
        qos: *mut rmw_qos_profile_t,
    ) -> rmw_ret_t;
    pub fn rmw_publish_serialized_message(
        publisher: *const rmw_publisher_t,
        serialized_message: *const rmw_serialized_message_t,
        allocation: *mut rmw_publisher_allocation_t,
    ) -> rmw_ret_t;
    pub fn rmw_get_serialized_message_size(
        type_support: *const rosidl_message_type_support_t,
        message_bounds: *const rosidl_runtime_c__Sequence__bound,
        size: *mut usize,
    ) -> rmw_ret_t;
    pub fn rmw_publisher_assert_liveliness(publisher: *const rmw_publisher_t) -> rmw_ret_t;
    pub fn rmw_publisher_wait_for_all_acked(
        publisher: *const rmw_publisher_t,
        wait_timeout: rmw_time_t,
    ) -> rmw_ret_t;
    pub fn rmw_serialize(
        ros_message: *const c_void,
        type_support: *const rosidl_message_type_support_t,
        serialized_message: *mut rmw_serialized_message_t,
    ) -> rmw_ret_t;
    pub fn rmw_deserialize(
        serialized_message: *const rmw_serialized_message_t,
        type_support: *const rosidl_message_type_support_t,
        ros_message: *mut c_void,
    ) -> rmw_ret_t;
    pub fn rmw_init_subscription_allocation(
        type_support: *const rosidl_message_type_support_t,
        message_bounds: *const rosidl_runtime_c__Sequence__bound,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    pub fn rmw_fini_subscription_allocation(
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    pub fn rmw_create_subscription(
        node: *const rmw_node_t,
        type_support: *const rosidl_message_type_support_t,
        topic_name: *const c_char,
        qos_policies: *const rmw_qos_profile_t,
        subscription_options: *const rmw_subscription_options_t,
    ) -> *mut rmw_subscription_t;
    pub fn rmw_destroy_subscription(
        node: *mut rmw_node_t,
        subscription: *mut rmw_subscription_t,
    ) -> rmw_ret_t;
    pub fn rmw_subscription_count_matched_publishers(
        subscription: *const rmw_subscription_t,
        publisher_count: *mut usize,
    ) -> rmw_ret_t;
    pub fn rmw_subscription_get_actual_qos(
        subscription: *const rmw_subscription_t,
        qos: *mut rmw_qos_profile_t,
    ) -> rmw_ret_t;
    pub fn rmw_subscription_set_content_filter(
        subscription: *mut rmw_subscription_t,
        options: *const rmw_subscription_content_filter_options_t,
    ) -> rmw_ret_t;
    pub fn rmw_subscription_get_content_filter(
        subscription: *const rmw_subscription_t,
        allocator: *mut rcutils_allocator_t,
        options: *mut rmw_subscription_content_filter_options_t,
    ) -> rmw_ret_t;
    pub fn rmw_take(
        subscription: *const rmw_subscription_t,
        ros_message: *mut c_void,
        taken: *mut bool,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    pub fn rmw_take_with_info(
        subscription: *const rmw_subscription_t,
        ros_message: *mut c_void,
        taken: *mut bool,
        message_info: *mut rmw_message_info_t,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    pub fn rmw_take_sequence(
        subscription: *const rmw_subscription_t,
        count: usize,
        message_sequence: *mut rmw_message_sequence_t,
        message_info_sequence: *mut rmw_message_info_sequence_t,
        taken: *mut usize,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    pub fn rmw_take_serialized_message(
        subscription: *const rmw_subscription_t,
        serialized_message: *mut rmw_serialized_message_t,
        taken: *mut bool,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    pub fn rmw_take_serialized_message_with_info(
        subscription: *const rmw_subscription_t,
        serialized_message: *mut rmw_serialized_message_t,
        taken: *mut bool,
        message_info: *mut rmw_message_info_t,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    pub fn rmw_take_loaned_message(
        subscription: *const rmw_subscription_t,
        loaned_message: *mut *mut c_void,
        taken: *mut bool,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    pub fn rmw_take_loaned_message_with_info(
        subscription: *const rmw_subscription_t,
        loaned_message: *mut *mut c_void,
        taken: *mut bool,
        message_info: *mut rmw_message_info_t,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    pub fn rmw_return_loaned_message_from_subscription(
        subscription: *const rmw_subscription_t,
        loaned_message: *mut c_void,
    ) -> rmw_ret_t;
    pub fn rmw_create_client(
        node: *const rmw_node_t,
        type_support: *const rosidl_service_type_support_t,
        service_name: *const c_char,
        qos_policies: *const rmw_qos_profile_t,
    ) -> *mut rmw_client_t;
    pub fn rmw_destroy_client(node: *mut rmw_node_t, client: *mut rmw_client_t) -> rmw_ret_t;
    pub fn rmw_send_request(
        client: *const rmw_client_t,
        ros_request: *const c_void,
        sequence_id: *mut i64,
    ) -> rmw_ret_t;
    pub fn rmw_take_response(
        client: *const rmw_client_t,
        request_header: *mut rmw_service_info_t,
        ros_response: *mut c_void,
        taken: *mut bool,
    ) -> rmw_ret_t;
    pub fn rmw_client_request_publisher_get_actual_qos(
        client: *const rmw_client_t,
        qos: *mut rmw_qos_profile_t,
    ) -> rmw_ret_t;
    pub fn rmw_client_response_subscription_get_actual_qos(
        client: *const rmw_client_t,
        qos: *mut rmw_qos_profile_t,
    ) -> rmw_ret_t;
    pub fn rmw_create_service(
        node: *const rmw_node_t,
        type_support: *const rosidl_service_type_support_t,
        service_name: *const c_char,
        qos_profile: *const rmw_qos_profile_t,
    ) -> *mut rmw_service_t;
    pub fn rmw_destroy_service(node: *mut rmw_node_t, service: *mut rmw_service_t) -> rmw_ret_t;
    pub fn rmw_take_request(
        service: *const rmw_service_t,
        request_header: *mut rmw_service_info_t,
        ros_request: *mut c_void,
        taken: *mut bool,
    ) -> rmw_ret_t;
    pub fn rmw_send_response(
        service: *const rmw_service_t,
        request_header: *mut rmw_request_id_t,
        ros_response: *mut c_void,
    ) -> rmw_ret_t;
    pub fn rmw_service_request_subscription_get_actual_qos(
        service: *const rmw_service_t,
        qos: *mut rmw_qos_profile_t,
    ) -> rmw_ret_t;
    pub fn rmw_service_response_publisher_get_actual_qos(
        service: *const rmw_service_t,
        qos: *mut rmw_qos_profile_t,
    ) -> rmw_ret_t;
    pub fn rmw_create_guard_condition(context: *mut rmw_context_t) -> *mut rmw_guard_condition_t;
    pub fn rmw_destroy_guard_condition(guard_condition: *mut rmw_guard_condition_t) -> rmw_ret_t;
    pub fn rmw_trigger_guard_condition(guard_condition: *const rmw_guard_condition_t)
    -> rmw_ret_t;
    pub fn rmw_create_wait_set(
        context: *mut rmw_context_t,
        max_conditions: usize,
    ) -> *mut rmw_wait_set_t;
    pub fn rmw_destroy_wait_set(wait_set: *mut rmw_wait_set_t) -> rmw_ret_t;
    pub fn rmw_wait(
        subscriptions: *mut rmw_subscriptions_t,
        guard_conditions: *mut rmw_guard_conditions_t,
        services: *mut rmw_services_t,
        clients: *mut rmw_clients_t,
        events: *mut rmw_events_t,
        wait_set: *mut rmw_wait_set_t,
        wait_timeout: *const rmw_time_t,
    ) -> rmw_ret_t;
    pub fn rmw_get_node_names(
        node: *const rmw_node_t,
        node_names: *mut rcutils_string_array_t,
        node_namespaces: *mut rcutils_string_array_t,
    ) -> rmw_ret_t;
    pub fn rmw_get_node_names_with_enclaves(
        node: *const rmw_node_t,
        node_names: *mut rcutils_string_array_t,
        node_namespaces: *mut rcutils_string_array_t,
        enclaves: *mut rcutils_string_array_t,
    ) -> rmw_ret_t;
    pub fn rmw_count_publishers(
        node: *const rmw_node_t,
        topic_name: *const c_char,
        count: *mut usize,
    ) -> rmw_ret_t;
    pub fn rmw_count_subscribers(
        node: *const rmw_node_t,
        topic_name: *const c_char,
        count: *mut usize,
    ) -> rmw_ret_t;
    pub fn rmw_count_clients(
        node: *const rmw_node_t,
        service_name: *const c_char,
        count: *mut usize,
    ) -> rmw_ret_t;
    pub fn rmw_count_services(
        node: *const rmw_node_t,
        service_name: *const c_char,
        count: *mut usize,
    ) -> rmw_ret_t;
    pub fn rmw_get_gid_for_publisher(
        publisher: *const rmw_publisher_t,
        gid: *mut rmw_gid_t,
    ) -> rmw_ret_t;
    pub fn rmw_get_gid_for_client(client: *const rmw_client_t, gid: *mut rmw_gid_t) -> rmw_ret_t;
    pub fn rmw_compare_gids_equal(
        gid1: *const rmw_gid_t,
        gid2: *const rmw_gid_t,
        result: *mut bool,
    ) -> rmw_ret_t;
    pub fn rmw_service_server_is_available(
        node: *const rmw_node_t,
        client: *const rmw_client_t,
        is_available: *mut bool,
    ) -> rmw_ret_t;
    pub fn rmw_set_log_severity(severity: rmw_log_severity_t) -> rmw_ret_t;
    pub fn rmw_subscription_set_on_new_message_callback(
        subscription: *mut rmw_subscription_t,
        callback: rmw_event_callback_t,
        user_data: *const c_void,
    ) -> rmw_ret_t;
    pub fn rmw_service_set_on_new_request_callback(
        service: *mut rmw_service_t,
        callback: rmw_event_callback_t,
        user_data: *const c_void,
    ) -> rmw_ret_t;
    pub fn rmw_client_set_on_new_response_callback(
        client: *mut rmw_client_t,
        callback: rmw_event_callback_t,
        user_data: *const c_void,
    ) -> rmw_ret_t;
    pub fn rmw_event_set_callback(
        event: *mut rmw_event_t,
        callback: rmw_event_callback_t,
        user_data: *const c_void,
    ) -> rmw_ret_t;

    // rmw/event.h
    pub fn rmw_publisher_event_init(
        rmw_event: *mut rmw_event_t,
        publisher: *const rmw_publisher_t,
        event_type: rmw_event_type_t,
    ) -> rmw_ret_t;
    pub fn rmw_subscription_event_init(
        rmw_event: *mut rmw_event_t,
        subscription: *const rmw_subscription_t,
        event_type: rmw_event_type_t,
    ) -> rmw_ret_t;
    pub fn rmw_take_event(
        event_handle: *const rmw_event_t,
        event_info: *mut c_void,
        taken: *mut bool,
    ) -> rmw_ret_t;
    pub fn rmw_event_type_is_supported(rmw_event_type: rmw_event_type_t) -> bool;

    // rmw/features.h
    pub fn rmw_feature_supported(feature: rmw_feature_t) -> bool;

    // rmw/qos_profiles.h
    pub fn rmw_qos_profile_check_compatible(
        publisher_profile: rmw_qos_profile_t,
        subscription_profile: rmw_qos_profile_t,
        compatibility: *mut rmw_qos_compatibility_type_t,
        reason: *mut c_char,
        reason_size: usize,
    ) -> rmw_ret_t;

    // rmw/get_*.h
    pub fn rmw_get_publisher_names_and_types_by_node(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        node_name: *const c_char,
        node_namespace: *const c_char,
        no_demangle: bool,
        topic_names_and_types: *mut rmw_names_and_types_t,
    ) -> rmw_ret_t;
    pub fn rmw_get_subscriber_names_and_types_by_node(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        node_name: *const c_char,
        node_namespace: *const c_char,
        no_demangle: bool,
        topic_names_and_types: *mut rmw_names_and_types_t,
    ) -> rmw_ret_t;
    pub fn rmw_get_service_names_and_types_by_node(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        node_name: *const c_char,
        node_namespace: *const c_char,
        service_names_and_types: *mut rmw_names_and_types_t,
    ) -> rmw_ret_t;
    pub fn rmw_get_client_names_and_types_by_node(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        node_name: *const c_char,
        node_namespace: *const c_char,
        service_names_and_types: *mut rmw_names_and_types_t,
    ) -> rmw_ret_t;
    pub fn rmw_get_topic_names_and_types(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        no_demangle: bool,
        topic_names_and_types: *mut rmw_names_and_types_t,
    ) -> rmw_ret_t;
    pub fn rmw_get_service_names_and_types(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        service_names_and_types: *mut rmw_names_and_types_t,
    ) -> rmw_ret_t;
    pub fn rmw_get_publishers_info_by_topic(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        topic_name: *const c_char,
        no_mangle: bool,
        publishers_info: *mut rmw_topic_endpoint_info_array_t,
    ) -> rmw_ret_t;
    pub fn rmw_get_subscriptions_info_by_topic(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        topic_name: *const c_char,
        no_mangle: bool,
        subscriptions_info: *mut rmw_topic_endpoint_info_array_t,
    ) -> rmw_ret_t;
    pub fn rmw_get_clients_info_by_service(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        service_name: *const c_char,
        no_mangle: bool,
        clients_info: *mut rmw_service_endpoint_info_array_t,
    ) -> rmw_ret_t;
    pub fn rmw_get_servers_info_by_service(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        service_name: *const c_char,
        no_mangle: bool,
        servers_info: *mut rmw_service_endpoint_info_array_t,
    ) -> rmw_ret_t;
    pub fn rmw_publisher_get_network_flow_endpoints(
        publisher: *const rmw_publisher_t,
        allocator: *mut rcutils_allocator_t,
        network_flow_endpoint_array: *mut rmw_network_flow_endpoint_array_t,
    ) -> rmw_ret_t;
    pub fn rmw_subscription_get_network_flow_endpoints(
        subscription: *const rmw_subscription_t,
        allocator: *mut rcutils_allocator_t,
        network_flow_endpoint_array: *mut rmw_network_flow_endpoint_array_t,
    ) -> rmw_ret_t;

    // rmw/dynamic_message_type_support.h
    pub fn rmw_take_dynamic_message(
        subscription: *const rmw_subscription_t,
        dynamic_message: *mut rosidl_dynamic_typesupport_dynamic_data_t,
        taken: *mut bool,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    pub fn rmw_take_dynamic_message_with_info(
        subscription: *const rmw_subscription_t,
        dynamic_message: *mut rosidl_dynamic_typesupport_dynamic_data_t,
        taken: *mut bool,
        message_info: *mut rmw_message_info_t,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    pub fn rmw_serialization_support_init(
        serialization_lib_name: *const c_char,
        allocator: *mut rcutils_allocator_t,
        serialization_support: *mut rosidl_dynamic_typesupport_serialization_support_t,
    ) -> rmw_ret_t;
}
