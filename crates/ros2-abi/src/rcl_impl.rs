//! librcl の非公開の構造体（`src/rcl/*_impl.h`）
//!
//! 上流のテストが一部を直接のぞくので、並びを上流に合わせる。librcl 以外からは使わない。
//!
//! c-include: target/upstream/rcl/rcl/src
//! c-headers: ./rcl/arguments_impl.h ./rcl/client_impl.h ./rcl/context_impl.h ./rcl/event_impl.h
//! c-headers: ./rcl/guard_condition_impl.h ./rcl/init_options_impl.h ./rcl/node_impl.h ./rcl/publisher_impl.h
//! c-headers: ./rcl/remap_impl.h ./rcl/service_impl.h ./rcl/subscription_impl.h ./rcl/timer_impl.h
//! c-headers: ./rcl/service_event_publisher.h
use core::ffi::{c_char, c_int, c_uint, c_void};
use core::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicUsize, Ordering};

use crate::rcl::*;
use crate::rcl_yaml_param_parser::rcl_params_t;
use crate::rcutils::*;
use crate::rmw::*;
use crate::rosidl::*;

/// c-name: struct rcl_arguments_impl_s
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_arguments_impl_t {
    pub unparsed_ros_args: *mut c_int,
    pub num_unparsed_ros_args: c_int,
    pub unparsed_args: *mut c_int,
    pub num_unparsed_args: c_int,
    pub parameter_overrides: *mut rcl_params_t,
    pub parameter_files: *mut *mut c_char,
    pub num_param_files_args: c_int,
    pub remap_rules: *mut rcl_remap_t,
    pub num_remap_rules: c_int,
    pub log_levels: rcl_log_levels_t,
    pub external_log_file_name_prefix: *mut c_char,
    pub external_log_config_file: *mut c_char,
    pub log_stdout_disabled: bool,
    pub log_rosout_disabled: bool,
    pub log_ext_lib_disabled: bool,
    pub enclave: *mut c_char,
    pub allocator: rcl_allocator_t,
}

/// 直前にこのエンティティを調べた `rcl_wait` の番号。上流の構造体の末尾にある詰め物の中に置くので、
/// 大きさと他のメンバーの位置は変わらない。
///
/// 上流は `in_use_by_waitset` を `rcl_wait` のたびに全部 false にしてから true にし直すため、同じ
/// エンティティを別の wait set で並行に待つと、重複していないのに重複と判定することがある。
#[repr(transparent)]
#[derive(Default)]
pub struct WaitMark(AtomicU32);

impl WaitMark {
    /// 今回の番号を記録する。すでに同じ番号だったら true。
    #[inline]
    pub fn mark(&self, wait: u32) -> bool {
        // 他のスレッドと競合しても見逃すだけで、別の `rcl_wait` の番号とは一致しない。
        let seen = self.0.load(Ordering::Relaxed) == wait;
        self.0.store(wait, Ordering::Relaxed);
        seen
    }
}

/// c-name: struct rcl_client_impl_s
#[repr(C)]
pub struct rcl_client_impl_t {
    pub options: rcl_client_options_t,
    pub actual_request_publisher_qos: rmw_qos_profile_t,
    pub actual_response_subscription_qos: rmw_qos_profile_t,
    pub rmw_handle: *mut rmw_client_t,
    pub sequence_number: AtomicI64,
    pub service_event_publisher: *mut rcl_service_event_publisher_t,
    pub remapped_service_name: *mut c_char,
    pub type_hash: rosidl_type_hash_t,
    pub in_use_by_waitset: bool,
    pub wait_mark: WaitMark,
}

/// c-name: struct rcl_context_impl_s
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_context_impl_t {
    pub allocator: rcl_allocator_t,
    pub init_options: rcl_init_options_t,
    pub argc: i64,
    pub argv: *mut *mut c_char,
    pub rmw_context: rmw_context_t,
}

/// c-name: struct rcl_event_impl_s
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_event_impl_t {
    pub rmw_handle: rmw_event_t,
    pub allocator: rcl_allocator_t,
}

/// c-name: struct rcl_guard_condition_impl_s
#[repr(C)]
pub struct rcl_guard_condition_impl_t {
    pub rmw_handle: *mut rmw_guard_condition_t,
    pub allocated_rmw_guard_condition: bool,
    pub options: rcl_guard_condition_options_t,
    pub in_use_by_waitset: bool,
    pub wait_mark: WaitMark,
}

/// c-name: struct rcl_init_options_impl_s
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_init_options_impl_t {
    pub allocator: rcl_allocator_t,
    pub rmw_init_options: rmw_init_options_t,
}

/// c-name: struct rcl_node_impl_s
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_node_impl_t {
    pub options: rcl_node_options_t,
    pub rmw_node_handle: *mut rmw_node_t,
    pub graph_guard_condition: *mut rcl_guard_condition_t,
    pub logger_name: *const c_char,
    pub fq_name: *const c_char,
    pub registered_types_by_type_hash: rcutils_hash_map_t,
}

/// c-name: struct rcl_publisher_impl_s
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_publisher_impl_t {
    pub options: rcl_publisher_options_t,
    pub actual_qos: rmw_qos_profile_t,
    pub context: *mut rcl_context_t,
    pub rmw_handle: *mut rmw_publisher_t,
    pub type_hash: rosidl_type_hash_t,
}

pub type rcl_remap_type_t = c_uint;
pub const RCL_UNKNOWN_REMAP: rcl_remap_type_t = 0;
pub const RCL_TOPIC_REMAP: rcl_remap_type_t = 1;
pub const RCL_SERVICE_REMAP: rcl_remap_type_t = 2;
pub const RCL_NODENAME_REMAP: rcl_remap_type_t = 4;
pub const RCL_NAMESPACE_REMAP: rcl_remap_type_t = 8;

/// c-name: struct rcl_remap_impl_s
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_remap_impl_t {
    pub r#type: rcl_remap_type_t,
    pub node_name: *mut c_char,
    pub r#match: *mut c_char,
    pub replacement: *mut c_char,
    pub allocator: rcl_allocator_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_service_event_publisher_t {
    pub publisher: *mut rcl_publisher_t,
    pub service_event_topic_name: *mut c_char,
    pub introspection_state: rcl_service_introspection_state_t,
    pub clock: *mut rcl_clock_t,
    pub publisher_options: rcl_publisher_options_t,
    pub service_type_support: *const rosidl_service_type_support_t,
}

/// c-name: struct rcl_service_impl_s
#[repr(C)]
pub struct rcl_service_impl_t {
    pub options: rcl_service_options_t,
    pub actual_request_subscription_qos: rmw_qos_profile_t,
    pub actual_response_publisher_qos: rmw_qos_profile_t,
    pub rmw_handle: *mut rmw_service_t,
    pub service_event_publisher: *mut rcl_service_event_publisher_t,
    pub remapped_service_name: *mut c_char,
    pub type_hash: rosidl_type_hash_t,
    pub in_use_by_waitset: bool,
    pub wait_mark: WaitMark,
}

/// c-name: struct rcl_subscription_impl_s
#[repr(C)]
pub struct rcl_subscription_impl_t {
    pub options: rcl_subscription_options_t,
    pub actual_qos: rmw_qos_profile_t,
    pub rmw_handle: *mut rmw_subscription_t,
    pub type_hash: rosidl_type_hash_t,
    pub in_use_by_waitset: bool,
    pub wait_mark: WaitMark,
}

/// c-name: struct rcl_timer_impl_s
#[repr(C)]
pub struct rcl_timer_impl_t {
    pub clock: *mut rcl_clock_t,
    pub context: *mut rcl_context_t,
    pub guard_condition: rcl_guard_condition_t,
    pub callback: AtomicUsize,
    pub callback_data: AtomicUsize,
    pub period: AtomicI64,
    pub last_call_time: AtomicI64,
    pub next_call_time: AtomicI64,
    pub time_credit: AtomicI64,
    pub canceled: AtomicBool,
    pub allocator: rcl_allocator_t,
    pub reset_callback_data: rcl_timer_on_reset_callback_data_t,
    pub on_schedule_change_callback: rcl_event_callback_t,
    pub on_schedule_change_user_data: *const c_void,
    pub in_use_by_waitset: bool,
    pub wait_mark: WaitMark,
}

/// c-name: none
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_wait_set_impl_t {
    pub subscription_index: usize,
    pub rmw_subscriptions: rmw_subscriptions_t,
    pub guard_condition_index: usize,
    pub rmw_guard_conditions: rmw_guard_conditions_t,
    pub client_index: usize,
    pub rmw_clients: rmw_clients_t,
    pub service_index: usize,
    pub rmw_services: rmw_services_t,
    pub event_index: usize,
    pub rmw_events: rmw_events_t,
    pub rmw_wait_set: *mut rmw_wait_set_t,
    pub timer_index: usize,
    pub context: *mut rcl_context_t,
    pub allocator: rcl_allocator_t,
}

/// c-name: none
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_lexer_lookahead2_impl_t {
    pub text: *const c_char,
    pub text_idx: usize,
    pub start: [usize; 2],
    pub end: [usize; 2],
    pub r#type: [rcl_lexeme_t; 2],
    pub allocator: rcl_allocator_t,
}

// 公開しない関数。定義側は `hidden!` で動的シンボル表から外す。
unsafe extern "C-unwind" {
    // common.h
    pub fn rcl_convert_rmw_ret_to_rcl_ret(rmw_ret: rmw_ret_t) -> rcl_ret_t;
    pub fn rcl_convert_rcutils_ret_to_rcl_ret(rcutils_ret: rcutils_ret_t) -> rcl_ret_t;
    // context_impl.h
    pub fn __cleanup_context(context: *mut rcl_context_t) -> rcl_ret_t;
    // remap_impl.h
    pub fn rcl_remap_name(
        local_arguments: *const rcl_arguments_t,
        global_arguments: *const rcl_arguments_t,
        type_bitmask: rcl_remap_type_t,
        name: *const c_char,
        node_name: *const c_char,
        node_namespace: *const c_char,
        substitutions: *const rcutils_string_map_t,
        allocator: rcl_allocator_t,
        output_name: *mut *mut c_char,
    ) -> rcl_ret_t;
    // service_event_publisher.h
    pub fn rcl_get_zero_initialized_service_event_publisher() -> rcl_service_event_publisher_t;
    pub fn rcl_service_event_publisher_init(
        service_event_publisher: *mut rcl_service_event_publisher_t,
        node: *const rcl_node_t,
        clock: *mut rcl_clock_t,
        publisher_options: rcl_publisher_options_t,
        service_name: *const c_char,
        service_type_support: *const rosidl_service_type_support_t,
    ) -> rcl_ret_t;
    pub fn rcl_service_event_publisher_fini(
        service_event_publisher: *mut rcl_service_event_publisher_t,
        node: *mut rcl_node_t,
    ) -> rcl_ret_t;
    pub fn rcl_service_event_publisher_is_valid(
        service_event_publisher: *const rcl_service_event_publisher_t,
    ) -> bool;
    pub fn rcl_send_service_event_message(
        service_event_publisher: *const rcl_service_event_publisher_t,
        event_type: u8,
        ros_response_request: *const c_void,
        sequence_number: i64,
        guid: *const u8,
    ) -> rcl_ret_t;
    pub fn rcl_service_event_publisher_change_state(
        service_event_publisher: *mut rcl_service_event_publisher_t,
        introspection_state: rcl_service_introspection_state_t,
    ) -> rcl_ret_t;
}
