//! librcl が使うメッセージ型、トレース点、ログ出力先のインタフェース
//!
//! c-headers: rcl_interfaces/msg/log.h type_description_interfaces/srv/get_type_description.h
use core::ffi::{c_char, c_int, c_void};

use crate::rcutils::*;
use crate::rosidl::*;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct builtin_interfaces__msg__Time {
    pub sec: i32,
    pub nanosec: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rcl_interfaces__msg__Log {
    pub stamp: builtin_interfaces__msg__Time,
    pub level: u8,
    pub name: rosidl_runtime_c__String,
    pub msg: rosidl_runtime_c__String,
    pub file: rosidl_runtime_c__String,
    pub function: rosidl_runtime_c__String,
    pub line: u32,
}

// `type_description_interfaces` のメッセージは rosidl_runtime_c の同名の型と定義が同じ。
// 確保と解放の関数は別なので、型は共用しても混ぜて渡さない。
pub type type_description_interfaces__msg__FieldType =
    rosidl_runtime_c__type_description__FieldType;
pub type type_description_interfaces__msg__Field = rosidl_runtime_c__type_description__Field;
pub type type_description_interfaces__msg__Field__Sequence =
    rosidl_runtime_c__type_description__Field__Sequence;
pub type type_description_interfaces__msg__IndividualTypeDescription =
    rosidl_runtime_c__type_description__IndividualTypeDescription;
pub type type_description_interfaces__msg__IndividualTypeDescription__Sequence =
    rosidl_runtime_c__type_description__IndividualTypeDescription__Sequence;
pub type type_description_interfaces__msg__TypeDescription =
    rosidl_runtime_c__type_description__TypeDescription;
pub type type_description_interfaces__msg__TypeSource =
    rosidl_runtime_c__type_description__TypeSource;
pub type type_description_interfaces__msg__TypeSource__Sequence =
    rosidl_runtime_c__type_description__TypeSource__Sequence;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct type_description_interfaces__msg__KeyValue {
    pub key: rosidl_runtime_c__String,
    pub value: rosidl_runtime_c__String,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct type_description_interfaces__msg__KeyValue__Sequence {
    pub data: *mut type_description_interfaces__msg__KeyValue,
    pub size: usize,
    pub capacity: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct type_description_interfaces__srv__GetTypeDescription_Request {
    pub type_name: rosidl_runtime_c__String,
    pub type_hash: rosidl_runtime_c__String,
    pub include_type_sources: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct type_description_interfaces__srv__GetTypeDescription_Response {
    pub successful: bool,
    pub failure_reason: rosidl_runtime_c__String,
    pub type_description: type_description_interfaces__msg__TypeDescription,
    pub type_sources: type_description_interfaces__msg__TypeSource__Sequence,
    pub extra_information: type_description_interfaces__msg__KeyValue__Sequence,
}

// `service_msgs/msg/ServiceEventInfo`
pub const service_msgs__msg__ServiceEventInfo__REQUEST_SENT: u8 = 0;
pub const service_msgs__msg__ServiceEventInfo__REQUEST_RECEIVED: u8 = 1;
pub const service_msgs__msg__ServiceEventInfo__RESPONSE_SENT: u8 = 2;
pub const service_msgs__msg__ServiceEventInfo__RESPONSE_RECEIVED: u8 = 3;

pub type rcl_logging_ret_t = c_int;
pub const RCL_LOGGING_RET_OK: rcl_logging_ret_t = 0;
pub const RCL_LOGGING_RET_ERROR: rcl_logging_ret_t = 2;
pub const RCL_LOGGING_RET_INVALID_ARGUMENT: rcl_logging_ret_t = 11;
pub const RCL_LOGGING_RET_CONFIG_FILE_DOESNT_EXIST: rcl_logging_ret_t = 21;
pub const RCL_LOGGING_RET_CONFIG_FILE_INVALID: rcl_logging_ret_t = 22;

unsafe extern "C-unwind" {
    // rcl_logging_interface
    pub fn rcl_logging_external_initialize(
        file_name_prefix: *const c_char,
        config_file: *const c_char,
        allocator: rcutils_allocator_t,
    ) -> rcl_logging_ret_t;
    pub fn rcl_logging_external_shutdown() -> rcl_logging_ret_t;
    pub fn rcl_logging_external_log(severity: c_int, name: *const c_char, msg: *const c_char);
    pub fn rcl_logging_external_set_logger_level(
        name: *const c_char,
        level: c_int,
    ) -> rcl_logging_ret_t;

    // tracetools
    pub fn ros_trace_rcl_init(context_handle: *const c_void);
    pub fn ros_trace_rcl_node_init(
        node_handle: *const c_void,
        rmw_handle: *const c_void,
        node_name: *const c_char,
        node_namespace: *const c_char,
    );
    pub fn ros_trace_rcl_publisher_init(
        publisher_handle: *const c_void,
        node_handle: *const c_void,
        rmw_publisher_handle: *const c_void,
        topic_name: *const c_char,
        queue_depth: usize,
    );
    pub fn ros_trace_rcl_publish(publisher_handle: *const c_void, message: *const c_void);
    pub fn ros_trace_rcl_subscription_init(
        subscription_handle: *const c_void,
        node_handle: *const c_void,
        rmw_subscription_handle: *const c_void,
        topic_name: *const c_char,
        queue_depth: usize,
    );
    pub fn ros_trace_rcl_take(message: *const c_void);
    pub fn ros_trace_rcl_service_init(
        service_handle: *const c_void,
        node_handle: *const c_void,
        rmw_service_handle: *const c_void,
        service_name: *const c_char,
    );
    pub fn ros_trace_rcl_client_init(
        client_handle: *const c_void,
        node_handle: *const c_void,
        rmw_client_handle: *const c_void,
        service_name: *const c_char,
    );
    pub fn ros_trace_rcl_timer_init(timer_handle: *const c_void, period: i64);

    // rosidl_dynamic_typesupport
    pub fn rosidl_dynamic_message_type_support_handle_init(
        serialization_support: *mut crate::rmw::rosidl_dynamic_typesupport_serialization_support_t,
        type_hash: *const rosidl_type_hash_t,
        type_description: *const rosidl_runtime_c__type_description__TypeDescription,
        type_description_sources: *const rosidl_runtime_c__type_description__TypeSource__Sequence,
        allocator: *mut rcutils_allocator_t,
        ts: *mut rosidl_message_type_support_t,
    ) -> rcutils_ret_t;
    pub fn rosidl_dynamic_message_type_support_handle_fini(
        ts: *mut rosidl_message_type_support_t,
    ) -> rcutils_ret_t;

    // 生成されたメッセージ
    pub fn rosidl_typesupport_c__get_message_type_support_handle__rcl_interfaces__msg__Log()
    -> *const rosidl_message_type_support_t;
    pub fn rosidl_typesupport_c__get_service_type_support_handle__type_description_interfaces__srv__GetTypeDescription()
    -> *const rosidl_service_type_support_t;
    pub fn type_description_interfaces__msg__Field__Sequence__init(
        array: *mut type_description_interfaces__msg__Field__Sequence,
        size: usize,
    ) -> bool;
    pub fn type_description_interfaces__msg__IndividualTypeDescription__Sequence__init(
        array: *mut type_description_interfaces__msg__IndividualTypeDescription__Sequence,
        size: usize,
    ) -> bool;
    pub fn type_description_interfaces__msg__IndividualTypeDescription__fini(
        msg: *mut type_description_interfaces__msg__IndividualTypeDescription,
    );
    pub fn type_description_interfaces__msg__TypeDescription__create()
    -> *mut type_description_interfaces__msg__TypeDescription;
    pub fn type_description_interfaces__msg__TypeDescription__destroy(
        msg: *mut type_description_interfaces__msg__TypeDescription,
    );
    pub fn type_description_interfaces__msg__TypeDescription__copy(
        input: *const type_description_interfaces__msg__TypeDescription,
        output: *mut type_description_interfaces__msg__TypeDescription,
    ) -> bool;
    pub fn type_description_interfaces__msg__TypeSource__Sequence__create(
        size: usize,
    ) -> *mut type_description_interfaces__msg__TypeSource__Sequence;
    pub fn type_description_interfaces__msg__TypeSource__Sequence__destroy(
        array: *mut type_description_interfaces__msg__TypeSource__Sequence,
    );
    pub fn type_description_interfaces__msg__TypeSource__Sequence__copy(
        input: *const type_description_interfaces__msg__TypeSource__Sequence,
        output: *mut type_description_interfaces__msg__TypeSource__Sequence,
    ) -> bool;
    pub fn type_description_interfaces__srv__GetTypeDescription_Response__init(
        msg: *mut type_description_interfaces__srv__GetTypeDescription_Response,
    ) -> bool;
}

unsafe extern "C-unwind" {
    pub fn rosidl_dynamic_typesupport_serialization_support_fini(
        serialization_support: *mut crate::rmw::rosidl_dynamic_typesupport_serialization_support_t,
    ) -> rcutils_ret_t;
}
