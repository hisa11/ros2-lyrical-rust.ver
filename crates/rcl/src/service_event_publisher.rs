//! サービスの観測（`src/rcl/service_event_publisher.h`）。要求と応答を1つのトピックに流す。
use core::ffi::{c_char, c_void};
use core::ptr::{copy_nonoverlapping, null, null_mut};
use ros2_abi::interfaces::*;
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rosidl::*;
use ros2_abi::{can_return_with, check_allocator, check_arg, check_null_msg, set_error};

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_get_zero_initialized_service_event_publisher()
-> rcl_service_event_publisher_t {
    // SAFETY: 全メンバーが整数・bool・生ポインタ・Option<fn>なので、全ビット0が有効な値になる。
    unsafe { core::mem::zeroed() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_event_publisher_is_valid(
    service_event_publisher: *const rcl_service_event_publisher_t,
) -> bool {
    check_null_msg!(service_event_publisher, c"service_event_publisher is invalid", false);
    check_null_msg!(
        (*service_event_publisher).service_type_support,
        c"service_event_publisher's service type support is invalid",
        false
    );
    if !rcl_clock_valid((*service_event_publisher).clock) {
        set_error!(c"service_event_publisher's clock is invalid");
        return false;
    }
    true
}

unsafe fn create_publisher(
    event_publisher: *mut rcl_service_event_publisher_t,
    node: *const rcl_node_t,
) -> rcl_ret_t {
    let allocator = &raw const (*event_publisher).publisher_options.allocator;
    let publisher: *mut rcl_publisher_t = (*allocator).alloc(size_of::<rcl_publisher_t>()).cast();
    check_null_msg!(
        publisher,
        c"allocate service_event_publisher failed in enable",
        RCL_RET_BAD_ALLOC
    );
    publisher.write(rcl_get_zero_initialized_publisher());
    let ret = rcl_publisher_init(
        publisher,
        node,
        (*(*event_publisher).service_type_support).event_typesupport,
        (*event_publisher).service_event_topic_name,
        &raw const (*event_publisher).publisher_options,
    );
    if ret != RCL_RET_OK {
        (*allocator).free(publisher.cast());
        return ret;
    }
    (*event_publisher).publisher = publisher;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_event_publisher_init(
    service_event_publisher: *mut rcl_service_event_publisher_t,
    node: *const rcl_node_t,
    clock: *mut rcl_clock_t,
    publisher_options: rcl_publisher_options_t,
    service_name: *const c_char,
    service_type_support: *const rosidl_service_type_support_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_return_with!(RCL_RET_ALREADY_INIT);
    can_return_with!(RCL_RET_NODE_INVALID);
    can_return_with!(RCL_RET_BAD_ALLOC);
    can_return_with!(RCL_RET_ERROR);
    can_return_with!(RCL_RET_TOPIC_NAME_INVALID);
    can_return_with!(RCL_RET_PUBLISHER_INVALID);

    check_arg!(service_event_publisher, RCL_RET_INVALID_ARGUMENT);
    check_arg!(node, RCL_RET_INVALID_ARGUMENT);
    check_arg!(service_name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(service_type_support, RCL_RET_INVALID_ARGUMENT);
    let allocator = &publisher_options.allocator;
    check_allocator!(allocator, c"allocator is invalid", RCL_RET_ERROR);
    if !rcl_node_is_valid(node) {
        return RCL_RET_NODE_INVALID;
    }
    if !rcl_clock_valid(clock) {
        rcutils_reset_error();
        set_error!(c"clock is invalid");
        return RCL_RET_ERROR;
    }
    debug!(
        rcl_service_event_publisher_init,
        c"Initializing service introspection for service name '%s'", service_name
    );

    let name_length = libc::strlen(service_name);
    let suffix = RCL_SERVICE_INTROSPECTION_TOPIC_POSTFIX.to_bytes_with_nul();
    let topic_name: *mut c_char = allocator.alloc(name_length + suffix.len()).cast();
    (*service_event_publisher).service_event_topic_name = topic_name;
    check_null_msg!(
        topic_name,
        c"allocating memory for service introspection topic name failed",
        RCL_RET_BAD_ALLOC
    );
    copy_nonoverlapping(service_name, topic_name, name_length);
    copy_nonoverlapping(suffix.as_ptr().cast(), topic_name.add(name_length), suffix.len());

    (*service_event_publisher).service_type_support = service_type_support;
    (*service_event_publisher).clock = clock;
    (*service_event_publisher).publisher_options = publisher_options;
    let ret = create_publisher(service_event_publisher, node);
    if ret != RCL_RET_OK {
        allocator.free(topic_name.cast());
        (*service_event_publisher).service_event_topic_name = null_mut();
        return ret;
    }
    debug!(
        rcl_service_event_publisher_init,
        c"Service introspection for service '%s' initialized", service_name
    );
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_event_publisher_fini(
    service_event_publisher: *mut rcl_service_event_publisher_t,
    node: *mut rcl_node_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_return_with!(RCL_RET_ALREADY_SHUTDOWN);
    can_return_with!(RCL_RET_NODE_INVALID);
    can_return_with!(RCL_RET_PUBLISHER_INVALID);
    can_return_with!(RCL_RET_ERROR);
    can_return_with!(RCL_RET_BAD_ALLOC);

    if !rcl_service_event_publisher_is_valid(service_event_publisher) {
        return RCL_RET_ERROR;
    }
    if !rcl_node_is_valid_except_context(node) {
        return RCL_RET_NODE_INVALID;
    }
    let allocator = (*service_event_publisher).publisher_options.allocator;
    check_allocator!(&allocator, c"allocator is invalid", RCL_RET_ERROR);
    let mut ret = RCL_RET_OK;
    let publisher = (*service_event_publisher).publisher;
    if !publisher.is_null() {
        ret = rcl_publisher_fini(publisher, node);
        allocator.free(publisher.cast());
        (*service_event_publisher).publisher = null_mut();
    }
    // 呼び出し側は戻り値によらず構造体ごと解放するので、失敗しても名前まで解放しておく。
    allocator.free((*service_event_publisher).service_event_topic_name.cast());
    (*service_event_publisher).service_event_topic_name = null_mut();
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_send_service_event_message(
    service_event_publisher: *const rcl_service_event_publisher_t,
    event_type: u8,
    ros_response_request: *const c_void,
    sequence_number: i64,
    guid: *const u8,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_return_with!(RCL_RET_PUBLISHER_INVALID);
    can_return_with!(RCL_RET_ERROR);
    can_return_with!(RCL_RET_BAD_ALLOC);

    check_arg!(ros_response_request, RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(guid, c"guid is NULL", RCL_RET_INVALID_ARGUMENT);
    if !rcl_service_event_publisher_is_valid(service_event_publisher) {
        return RCL_RET_ERROR;
    }
    let event_publisher = &*service_event_publisher;
    if event_publisher.introspection_state == RCL_SERVICE_INTROSPECTION_OFF {
        return RCL_RET_ERROR;
    }
    let mut allocator = event_publisher.publisher_options.allocator;
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    if !rcl_publisher_is_valid(event_publisher.publisher) {
        return RCL_RET_PUBLISHER_INVALID;
    }
    let mut now = 0;
    if rcl_clock_get_now(event_publisher.clock, &mut now) != RCL_RET_OK {
        return RCL_RET_ERROR;
    }

    let content = match event_publisher.introspection_state {
        RCL_SERVICE_INTROSPECTION_METADATA => null(),
        _ => ros_response_request,
    };
    let (request, response) = match event_type {
        service_msgs__msg__ServiceEventInfo__REQUEST_RECEIVED
        | service_msgs__msg__ServiceEventInfo__REQUEST_SENT => (content, null()),
        service_msgs__msg__ServiceEventInfo__RESPONSE_RECEIVED
        | service_msgs__msg__ServiceEventInfo__RESPONSE_SENT => (null(), content),
        _ => {
            rcutils_reset_error();
            set_error!(c"unsupported event type");
            return RCL_RET_ERROR;
        }
    };
    let info = rosidl_service_introspection_info_t {
        event_type,
        stamp_sec: (now / 1_000_000_000) as i32,
        stamp_nanosec: (now % 1_000_000_000) as u32,
        client_gid: guid.cast::<[u8; 16]>().read(),
        sequence_number,
    };
    let type_support = &*event_publisher.service_type_support;
    let message = type_support
        .event_message_create_handle_function
        .map_or(null_mut(), |create| create(&info, &mut allocator, request, response));
    check_null_msg!(message, c"service_introspection_message is NULL", RCL_RET_ERROR);
    let message = EventMessage {
        message,
        destroy: type_support.event_message_destroy_handle_function,
        allocator,
    };
    rcl_publish(event_publisher.publisher, message.message, null_mut())
}

/// 送るイベント。送信の途中で RMW の例外が通り抜けても解放する。
struct EventMessage {
    message: *mut c_void,
    destroy: rosidl_event_message_destroy_handle_function_function,
    allocator: rcutils_allocator_t,
}

impl Drop for EventMessage {
    fn drop(&mut self) {
        if let Some(destroy) = self.destroy {
            // SAFETY: 同じ型の作る側の関数が、同じアロケータで作ったもの。
            unsafe { destroy(self.message, &mut self.allocator) };
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_event_publisher_change_state(
    service_event_publisher: *mut rcl_service_event_publisher_t,
    introspection_state: rcl_service_introspection_state_t,
) -> rcl_ret_t {
    if !rcl_service_event_publisher_is_valid(service_event_publisher) {
        return RCL_RET_ERROR;
    }
    (*service_event_publisher).introspection_state = introspection_state;
    RCL_RET_OK
}
