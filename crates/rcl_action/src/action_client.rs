//! `rcl_action/action_client.h` と `rcl_action/wait.h` のクライアント側
use core::ffi::{CStr, c_char, c_void};
use core::ptr::{null, null_mut};
use std::io::Write;

use ros2_abi::libc;
use ros2_abi::rcl::*;
use ros2_abi::rcl_action::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::rosidl::*;
use ros2_abi::{check_allocator, check_arg, check_null_msg, set_error};

use crate::util::{Buffer, create_endpoint, register_type, resolve_failure};

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_action_get_zero_initialized_client() -> rcl_action_client_t {
    rcl_action_client_t { r#impl: null_mut() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_client_init(
    action_client: *mut rcl_action_client_t,
    node: *mut rcl_node_t,
    type_support: *const rosidl_action_type_support_t,
    action_name: *const c_char,
    options: *const rcl_action_client_options_t,
) -> rcl_ret_t {
    check_arg!(action_client, RCL_RET_INVALID_ARGUMENT);
    if !rcl_node_is_valid(node) {
        return RCL_RET_NODE_INVALID;
    }
    check_arg!(type_support, RCL_RET_INVALID_ARGUMENT);
    check_arg!(action_name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    let allocator = (*options).allocator;
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    debug!(rcl_action_client_init, c"Initializing client for action name '%s'", action_name);
    if !(*action_client).r#impl.is_null() {
        set_error!(c"action client already initialized, or memory was uninitialized");
        return RCL_RET_ALREADY_INIT;
    }

    let client: *mut rcl_action_client_impl_t =
        allocator.alloc(size_of::<rcl_action_client_impl_t>()).cast();
    check_null_msg!(client, c"allocating memory failed", RCL_RET_BAD_ALLOC);
    client.write(rcl_action_client_impl_t {
        goal_client: rcl_get_zero_initialized_client(),
        cancel_client: rcl_get_zero_initialized_client(),
        result_client: rcl_get_zero_initialized_client(),
        feedback_subscription: rcl_get_zero_initialized_subscription(),
        status_subscription: rcl_get_zero_initialized_subscription(),
        options: *options,
        remapped_action_name: null_mut(),
        wait_set_goal_client_index: 0,
        wait_set_cancel_client_index: 0,
        wait_set_result_client_index: 0,
        wait_set_feedback_subscription_index: 0,
        wait_set_status_subscription_index: 0,
        type_hash: rosidl_type_hash_t::ZERO,
        disable_feedback_sub_cft: false,
    });
    (*action_client).r#impl = client;

    let ret = initialize(client, node, type_support, action_name);
    if ret != RCL_RET_OK {
        if finalize(action_client, node) != RCL_RET_OK {
            set_error!(c"failed to cleanup action client");
            return RCL_RET_ERROR;
        }
        return ret;
    }
    debug!(rcl_action_client_init, c"Action client initialized");
    RCL_RET_OK
}

unsafe fn initialize(
    client: *mut rcl_action_client_impl_t,
    node: *mut rcl_node_t,
    type_support: *const rosidl_action_type_support_t,
    action_name: *const c_char,
) -> rcl_ret_t {
    let options = &(*client).options;
    let allocator = options.allocator;
    let resolved = &raw mut (*client).remapped_action_name;
    let ret = rcl_node_resolve_name(node, action_name, allocator, false, false, resolved);
    if ret != RCL_RET_OK {
        return resolve_failure(ret);
    }
    let action_name = *resolved;
    debug!(rcl_action_client_init, c"Remapped and expanded action name '%s'", action_name);

    macro_rules! init_endpoint {
        ($init:ident($endpoint:ident, $type_support:ident, $options:expr), $name:ident, $what:literal) => {
            try_ret!(create_endpoint(
                action_name,
                &allocator,
                $name,
                message!("failed to get ", $what, " name"),
                |name| {
                    let endpoint = &raw mut (*client).$endpoint;
                    $init(endpoint, node, (*type_support).$type_support, name, &$options)
                },
            ))
        };
    }
    let service_client = |qos| rcl_client_options_t { qos, allocator };
    let subscription = |qos| rcl_subscription_options_t {
        qos,
        allocator,
        ..rcl_subscription_get_default_options()
    };
    init_endpoint!(
        rcl_client_init(
            goal_client,
            goal_service_type_support,
            service_client(options.goal_service_qos)
        ),
        rcl_action_get_goal_service_name,
        "goal service"
    );
    init_endpoint!(
        rcl_client_init(
            cancel_client,
            cancel_service_type_support,
            service_client(options.cancel_service_qos)
        ),
        rcl_action_get_cancel_service_name,
        "cancel service"
    );
    init_endpoint!(
        rcl_client_init(
            result_client,
            result_service_type_support,
            service_client(options.result_service_qos)
        ),
        rcl_action_get_result_service_name,
        "result service"
    );
    init_endpoint!(
        rcl_subscription_init(
            feedback_subscription,
            feedback_message_type_support,
            subscription(options.feedback_topic_qos)
        ),
        rcl_action_get_feedback_topic_name,
        "feedback topic"
    );
    init_endpoint!(
        rcl_subscription_init(
            status_subscription,
            status_message_type_support,
            subscription(options.status_topic_qos)
        ),
        rcl_action_get_status_topic_name,
        "status topic"
    );
    register_type(node, type_support, &raw mut (*client).type_hash)
}

unsafe fn finalize(action_client: *mut rcl_action_client_t, node: *mut rcl_node_t) -> rcl_ret_t {
    let client = (*action_client).r#impl;
    let mut ret = RCL_RET_OK;
    let mut note = |result| {
        if result != RCL_RET_OK {
            ret = RCL_RET_ERROR;
        }
    };
    note(rcl_client_fini(&raw mut (*client).goal_client, node));
    note(rcl_client_fini(&raw mut (*client).cancel_client, node));
    note(rcl_client_fini(&raw mut (*client).result_client, node));
    note(rcl_subscription_fini(&raw mut (*client).feedback_subscription, node));
    note(rcl_subscription_fini(&raw mut (*client).status_subscription, node));
    if (*client).type_hash.version != ROSIDL_TYPE_HASH_VERSION_UNSET {
        note(rcl_node_type_cache_unregister_type(node, &raw const (*client).type_hash));
    }
    let allocator = (*client).options.allocator;
    allocator.free((*client).remapped_action_name.cast());
    allocator.free(client.cast());
    (*action_client).r#impl = null_mut();
    debug!(_rcl_action_client_fini_impl, c"Action client finalized");
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_client_fini(
    action_client: *mut rcl_action_client_t,
    node: *mut rcl_node_t,
) -> rcl_ret_t {
    debug!(rcl_action_client_fini, c"Finalizing action client");
    if !rcl_action_client_is_valid(action_client) {
        return RCL_RET_ACTION_CLIENT_INVALID;
    }
    if !rcl_node_is_valid_except_context(node) {
        return RCL_RET_NODE_INVALID;
    }
    finalize(action_client, node)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_client_get_default_options()
-> rcl_action_client_options_t {
    rcl_action_client_options_t {
        goal_service_qos: rmw_qos_profile_services_default,
        result_service_qos: rmw_qos_profile_services_default,
        cancel_service_qos: rmw_qos_profile_services_default,
        feedback_topic_qos: rmw_qos_profile_default,
        status_topic_qos: rcl_action_qos_profile_status_default,
        allocator: rcutils_get_default_allocator(),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_server_is_available(
    node: *const rcl_node_t,
    client: *const rcl_action_client_t,
    is_available: *mut bool,
) -> rcl_ret_t {
    if !rcl_node_is_valid(node) {
        return RCL_RET_NODE_INVALID;
    }
    if !rcl_action_client_is_valid(client) {
        return RCL_RET_ACTION_CLIENT_INVALID;
    }
    check_arg!(is_available, RCL_RET_INVALID_ARGUMENT);
    let client = (*client).r#impl;
    *is_available = true;
    for service_client in [
        &raw const (*client).goal_client,
        &raw const (*client).cancel_client,
        &raw const (*client).result_client,
    ] {
        let mut available = false;
        try_ret!(rcl_service_server_is_available(node, service_client, &mut available));
        *is_available &= available;
    }
    for subscription in
        [&raw const (*client).feedback_subscription, &raw const (*client).status_subscription]
    {
        let mut publishers = 0;
        try_ret!(rcl_subscription_get_publisher_count(subscription, &mut publishers));
        *is_available &= publishers != 0;
    }
    RCL_RET_OK
}

macro_rules! send_request {
    ($function:ident, $client:ident, $kind:literal, $request:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $function(
            action_client: *const rcl_action_client_t,
            $request: *const c_void,
            sequence_number: *mut i64,
        ) -> rcl_ret_t {
            debug!($function, message!("Sending action ", $kind, " request"));
            if !rcl_action_client_is_valid(action_client) {
                return RCL_RET_ACTION_CLIENT_INVALID;
            }
            check_arg!($request, RCL_RET_INVALID_ARGUMENT);
            check_arg!(sequence_number, RCL_RET_INVALID_ARGUMENT);
            let client = &raw const (*(*action_client).r#impl).$client;
            if rcl_send_request(client, $request, sequence_number) != RCL_RET_OK {
                return RCL_RET_ERROR;
            }
            debug!($function, message!("Action ", $kind, " request sent"));
            RCL_RET_OK
        }
    };
}

macro_rules! take_response {
    ($function:ident, $client:ident, $kind:literal, $response:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $function(
            action_client: *const rcl_action_client_t,
            response_header: *mut rmw_request_id_t,
            $response: *mut c_void,
        ) -> rcl_ret_t {
            debug!($function, message!("Taking action ", $kind, " response"));
            if !rcl_action_client_is_valid(action_client) {
                return RCL_RET_ACTION_CLIENT_INVALID;
            }
            check_arg!(response_header, RCL_RET_INVALID_ARGUMENT);
            check_arg!($response, RCL_RET_INVALID_ARGUMENT);
            let client = &raw const (*(*action_client).r#impl).$client;
            match rcl_take_response(client, response_header, $response) {
                RCL_RET_OK => {}
                RCL_RET_BAD_ALLOC => return RCL_RET_BAD_ALLOC,
                RCL_RET_CLIENT_TAKE_FAILED => return RCL_RET_ACTION_CLIENT_TAKE_FAILED,
                _ => return RCL_RET_ERROR,
            }
            debug!($function, message!("Action ", $kind, " response taken"));
            RCL_RET_OK
        }
    };
}

macro_rules! take_message {
    ($function:ident, $subscription:ident, $kind:literal, $message:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $function(
            action_client: *const rcl_action_client_t,
            $message: *mut c_void,
        ) -> rcl_ret_t {
            debug!($function, message!("Taking action ", $kind));
            if !rcl_action_client_is_valid(action_client) {
                return RCL_RET_ACTION_CLIENT_INVALID;
            }
            check_arg!($message, RCL_RET_INVALID_ARGUMENT);
            let subscription = &raw const (*(*action_client).r#impl).$subscription;
            let mut message_info = rmw_message_info_t::ZERO;
            match rcl_take(subscription, $message, &mut message_info, null_mut()) {
                RCL_RET_OK => {}
                RCL_RET_BAD_ALLOC => return RCL_RET_BAD_ALLOC,
                RCL_RET_SUBSCRIPTION_TAKE_FAILED => return RCL_RET_ACTION_CLIENT_TAKE_FAILED,
                _ => return RCL_RET_ERROR,
            }
            debug!($function, message!("Action ", $kind, " taken"));
            RCL_RET_OK
        }
    };
}

send_request!(rcl_action_send_goal_request, goal_client, "goal", ros_goal_request);
send_request!(rcl_action_send_cancel_request, cancel_client, "cancel", ros_cancel_request);
send_request!(rcl_action_send_result_request, result_client, "result", ros_result_request);
take_response!(rcl_action_take_goal_response, goal_client, "goal", ros_goal_response);
take_response!(rcl_action_take_cancel_response, cancel_client, "cancel", ros_cancel_response);
take_response!(rcl_action_take_result_response, result_client, "result", ros_result_response);
take_message!(rcl_action_take_feedback, feedback_subscription, "feedback", ros_feedback);
take_message!(rcl_action_take_status, status_subscription, "status", ros_status);

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_client_get_action_name(
    action_client: *const rcl_action_client_t,
) -> *const c_char {
    if !rcl_action_client_is_valid(action_client) {
        return null();
    }
    (*(*action_client).r#impl).remapped_action_name
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_client_get_options(
    action_client: *const rcl_action_client_t,
) -> *const rcl_action_client_options_t {
    if !rcl_action_client_is_valid(action_client) {
        return null();
    }
    &raw const (*(*action_client).r#impl).options
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_client_is_valid(
    action_client: *const rcl_action_client_t,
) -> bool {
    check_null_msg!(action_client, c"action client pointer is invalid", false);
    let client = (*action_client).r#impl;
    check_null_msg!(client, c"action client implementation is invalid", false);
    check_entity!(rcl_client_is_valid, (*client).goal_client, c"goal client is invalid");
    check_entity!(rcl_client_is_valid, (*client).cancel_client, c"cancel client is invalid");
    check_entity!(rcl_client_is_valid, (*client).result_client, c"result client is invalid");
    check_entity!(
        rcl_subscription_is_valid,
        (*client).feedback_subscription,
        c"feedback subscription is invalid"
    );
    check_entity!(
        rcl_subscription_is_valid,
        (*client).status_subscription,
        c"status subscription is invalid"
    );
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_wait_set_add_action_client(
    wait_set: *mut rcl_wait_set_t,
    action_client: *const rcl_action_client_t,
    client_index: *mut usize,
    subscription_index: *mut usize,
) -> rcl_ret_t {
    check_arg!(wait_set, RCL_RET_WAIT_SET_INVALID);
    if !rcl_action_client_is_valid(action_client) {
        return RCL_RET_ACTION_CLIENT_INVALID;
    }
    let client = (*action_client).r#impl;
    macro_rules! add {
        ($add:ident, $entity:ident, $index:ident) => {
            try_ret!($add(wait_set, &raw const (*client).$entity, &raw mut (*client).$index))
        };
    }
    add!(rcl_wait_set_add_client, goal_client, wait_set_goal_client_index);
    add!(rcl_wait_set_add_client, cancel_client, wait_set_cancel_client_index);
    add!(rcl_wait_set_add_client, result_client, wait_set_result_client_index);
    add!(
        rcl_wait_set_add_subscription,
        feedback_subscription,
        wait_set_feedback_subscription_index
    );
    add!(rcl_wait_set_add_subscription, status_subscription, wait_set_status_subscription_index);
    if !client_index.is_null() {
        *client_index = (*client).wait_set_goal_client_index;
    }
    if !subscription_index.is_null() {
        *subscription_index = (*client).wait_set_feedback_subscription_index;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_client_wait_set_get_num_entities(
    action_client: *const rcl_action_client_t,
    num_subscriptions: *mut usize,
    num_guard_conditions: *mut usize,
    num_timers: *mut usize,
    num_clients: *mut usize,
    num_services: *mut usize,
) -> rcl_ret_t {
    if !rcl_action_client_is_valid(action_client) {
        return RCL_RET_ACTION_CLIENT_INVALID;
    }
    check_arg!(num_subscriptions, RCL_RET_INVALID_ARGUMENT);
    check_arg!(num_guard_conditions, RCL_RET_INVALID_ARGUMENT);
    check_arg!(num_timers, RCL_RET_INVALID_ARGUMENT);
    check_arg!(num_clients, RCL_RET_INVALID_ARGUMENT);
    check_arg!(num_services, RCL_RET_INVALID_ARGUMENT);
    *num_subscriptions = 2;
    *num_guard_conditions = 0;
    *num_timers = 0;
    *num_clients = 3;
    *num_services = 0;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_client_wait_set_get_entities_ready(
    wait_set: *const rcl_wait_set_t,
    action_client: *const rcl_action_client_t,
    is_feedback_ready: *mut bool,
    is_status_ready: *mut bool,
    is_goal_response_ready: *mut bool,
    is_cancel_response_ready: *mut bool,
    is_result_response_ready: *mut bool,
) -> rcl_ret_t {
    check_arg!(wait_set, RCL_RET_WAIT_SET_INVALID);
    if !rcl_action_client_is_valid(action_client) {
        return RCL_RET_ACTION_CLIENT_INVALID;
    }
    check_arg!(is_feedback_ready, RCL_RET_INVALID_ARGUMENT);
    check_arg!(is_status_ready, RCL_RET_INVALID_ARGUMENT);
    check_arg!(is_goal_response_ready, RCL_RET_INVALID_ARGUMENT);
    check_arg!(is_cancel_response_ready, RCL_RET_INVALID_ARGUMENT);
    check_arg!(is_result_response_ready, RCL_RET_INVALID_ARGUMENT);

    let client = (*action_client).r#impl;
    let wait_set = &*wait_set;
    macro_rules! entry {
        ($entities:ident, $count:ident, $index:ident, $what:literal) => {{
            let index = (*client).$index;
            if index >= wait_set.$count {
                set_error!(message!("wait set index for ", $what, " is out of bounds"));
                return RCL_RET_ERROR;
            }
            *wait_set.$entities.add(index)
        }};
    }
    let feedback_subscription = entry!(
        subscriptions,
        size_of_subscriptions,
        wait_set_feedback_subscription_index,
        "feedback subscription"
    );
    let status_subscription = entry!(
        subscriptions,
        size_of_subscriptions,
        wait_set_status_subscription_index,
        "status subscription"
    );
    let goal_client = entry!(clients, size_of_clients, wait_set_goal_client_index, "goal client");
    let cancel_client =
        entry!(clients, size_of_clients, wait_set_cancel_client_index, "cancel client");
    let result_client =
        entry!(clients, size_of_clients, wait_set_result_client_index, "result client");
    *is_feedback_ready = feedback_subscription == &raw const (*client).feedback_subscription;
    *is_status_ready = status_subscription == &raw const (*client).status_subscription;
    *is_goal_response_ready = goal_client == &raw const (*client).goal_client;
    *is_cancel_response_ready = cancel_client == &raw const (*client).cancel_client;
    *is_result_response_ready = result_client == &raw const (*client).result_client;
    RCL_RET_OK
}

macro_rules! set_callback {
    ($function:ident, $set:ident, $entity:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $function(
            action_client: *const rcl_action_client_t,
            callback: rcl_event_callback_t,
            user_data: *const c_void,
        ) -> rcl_ret_t {
            if !rcl_action_client_is_valid(action_client) {
                return RCL_RET_ACTION_CLIENT_INVALID;
            }
            $set(&raw const (*(*action_client).r#impl).$entity, callback, user_data)
        }
    };
}

set_callback!(
    rcl_action_client_set_goal_client_callback,
    rcl_client_set_on_new_response_callback,
    goal_client
);
set_callback!(
    rcl_action_client_set_cancel_client_callback,
    rcl_client_set_on_new_response_callback,
    cancel_client
);
set_callback!(
    rcl_action_client_set_result_client_callback,
    rcl_client_set_on_new_response_callback,
    result_client
);
set_callback!(
    rcl_action_client_set_feedback_subscription_callback,
    rcl_subscription_set_on_new_message_callback,
    feedback_subscription
);
set_callback!(
    rcl_action_client_set_status_subscription_callback,
    rcl_subscription_set_on_new_message_callback,
    status_subscription
);

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_client_configure_action_introspection(
    action_client: *mut rcl_action_client_t,
    node: *mut rcl_node_t,
    clock: *mut rcl_clock_t,
    type_support: *const rosidl_action_type_support_t,
    publisher_options: rcl_publisher_options_t,
    introspection_state: rcl_service_introspection_state_t,
) -> rcl_ret_t {
    if !rcl_action_client_is_valid(action_client) {
        return RCL_RET_ACTION_CLIENT_INVALID;
    }
    check_arg!(node, RCL_RET_INVALID_ARGUMENT);
    check_arg!(clock, RCL_RET_INVALID_ARGUMENT);
    check_arg!(type_support, RCL_RET_INVALID_ARGUMENT);
    let client = (*action_client).r#impl;
    for (service_client, service_type) in [
        (&raw mut (*client).goal_client, (*type_support).goal_service_type_support),
        (&raw mut (*client).cancel_client, (*type_support).cancel_service_type_support),
        (&raw mut (*client).result_client, (*type_support).result_service_type_support),
    ] {
        if rcl_client_configure_service_introspection(
            service_client,
            node,
            clock,
            service_type,
            publisher_options,
            introspection_state,
        ) != RCL_RET_OK
        {
            return RCL_RET_ERROR;
        }
    }
    RCL_RET_OK
}

/// DDS の絞り込みの式が受け付ける引数の数。
const MAX_PARAMETERS: usize = 100;

/// 10進3桁とNUL
type DecimalByte = [u8; 4];

/// ゴールIDの各バイトを、絞り込みの式の引数に使う10進の文字列にする。
unsafe fn goal_id_strings(
    allocator: &rcl_allocator_t,
    goal_id: *const u8,
) -> Option<Buffer<DecimalByte>> {
    let Some(strings) = Buffer::<DecimalByte>::new(allocator, UUID_SIZE) else {
        set_error!(c"allocating memory failed");
        return None;
    };
    for index in 0..UUID_SIZE {
        let byte = *goal_id.add(index);
        let digit = |value: u8| b'0' + value % 10;
        let text = match byte {
            0..10 => [digit(byte), 0, 0, 0],
            10..100 => [digit(byte / 10), digit(byte), 0, 0],
            100.. => [digit(byte / 100), digit(byte / 10), digit(byte), 0],
        };
        strings.pointer.add(index).write(text);
    }
    Some(strings)
}

/// `goal_id.uuid[0] = %0 AND ... ) OR (goal_id.uuid[0] = %16 ...` を作る。引数16個でゴール1つを表す。
unsafe fn filter_expression(
    allocator: &rcl_allocator_t,
    num_parameters: usize,
) -> Result<Buffer<u8>, rcl_ret_t> {
    if num_parameters == 0 || !num_parameters.is_multiple_of(UUID_SIZE) {
        return Err(RCL_RET_INVALID_ARGUMENT);
    }
    // 1項は区切りも含めて最長で28文字
    let capacity = num_parameters * 30;
    let Some(expression) = Buffer::<u8>::new(allocator, capacity) else {
        set_error!(c"allocating memory failed");
        return Err(RCL_RET_BAD_ALLOC);
    };
    expression.pointer.write_bytes(0, capacity);
    // 最後の1バイトはNULのまま残す。
    let mut out = core::slice::from_raw_parts_mut(expression.pointer, capacity - 1);
    let several = num_parameters > UUID_SIZE;
    let written = (0..num_parameters)
        .try_for_each(|parameter| {
            let byte = parameter % UUID_SIZE;
            let separator = match (parameter, byte) {
                (0, _) if several => "(",
                (0, _) => "",
                (_, 0) => ") OR (",
                _ => " AND ",
            };
            write!(out, "{separator}goal_id.uuid[{byte}] = %{parameter}")
        })
        .and_then(|()| write!(out, "{}", if several { ")" } else { "" }));
    match written {
        Ok(()) => Ok(expression),
        Err(_) => Err(RCL_RET_ERROR),
    }
}

/// `subscription` の絞り込みを差し替える。`expression` が空なら絞り込みをやめる。
unsafe fn set_filter(
    subscription: *const rcl_subscription_t,
    expression: *const c_char,
    num_parameters: usize,
    parameters: *mut *const c_char,
    init_failure: &CStr,
    set_failure: &CStr,
) -> rcl_ret_t {
    let mut options = rcl_get_zero_initialized_subscription_content_filter_options();
    let ret = rcl_subscription_content_filter_options_init(
        subscription,
        expression,
        num_parameters,
        parameters,
        &mut options,
    );
    if ret != RCL_RET_OK {
        set_error!(init_failure);
        return ret;
    }
    let ret = rcl_subscription_set_content_filter(subscription, &options);
    if ret != RCL_RET_OK {
        set_error!(set_failure);
    }
    release_filter_options(subscription, &mut options);
    ret
}

unsafe fn release_filter_options(
    subscription: *const rcl_subscription_t,
    options: &mut rcl_subscription_content_filter_options_t,
) {
    if rcl_subscription_content_filter_options_fini(subscription, options) != RCL_RET_OK {
        set_error!(c"Failed to finalize cft options");
    }
}

const INIT_FAILURE: &CStr = c"Failed to initialize cft options";
const SET_FAILURE: &CStr = c"Failed to set cft expression parameters";

/// 絞り込みを外し、以後は使わない。外したままなら、フィードバックは全て届く。
unsafe fn disable_filter(client: *mut rcl_action_client_impl_t) {
    (*client).disable_feedback_sub_cft = true;
    set_filter(
        &raw const (*client).feedback_subscription,
        c"".as_ptr(),
        0,
        null_mut(),
        c"Failed to initialize cft options to clear existing filter",
        c"Failed to clear existing cft expression parameters",
    );
}

/// 絞り込みを変えてよい状態か。よければ `RCL_RET_OK`。
unsafe fn check_filter_request(
    action_client: *const rcl_action_client_t,
    goal_id_array: *const u8,
    array_size: usize,
) -> rcl_ret_t {
    if !rcl_action_client_is_valid(action_client) {
        return RCL_RET_ACTION_CLIENT_INVALID;
    }
    check_arg!(goal_id_array, RCL_RET_INVALID_ARGUMENT);
    if array_size != UUID_SIZE {
        set_error!(c"Goal id array size must be equal to UUID_SIZE.");
        return RCL_RET_INVALID_ARGUMENT;
    }
    let client = (*action_client).r#impl;
    if !rcl_subscription_is_cft_supported(&raw const (*client).feedback_subscription) {
        set_error!(c"RMW implementation does not support content filter.");
        return RCL_RET_UNSUPPORTED;
    }
    if (*client).disable_feedback_sub_cft {
        set_error!(c"Content filter has been disabled for feedback subscription.");
        return RCL_RET_ERROR;
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_client_configure_feedback_subscription_filter_add_goal_id(
    action_client: *const rcl_action_client_t,
    goal_id_array: *const u8,
    array_size: usize,
) -> rcl_ret_t {
    try_ret!(check_filter_request(action_client, goal_id_array, array_size));
    let client = (*action_client).r#impl;
    let subscription = &raw const (*client).feedback_subscription;
    let Some(goal_id) = goal_id_strings(&(*client).options.allocator, goal_id_array) else {
        return RCL_RET_ERROR;
    };
    let mut current = rcl_get_zero_initialized_subscription_content_filter_options();
    let mut ret = RCL_RET_OK;
    if rcl_subscription_is_cft_enabled(subscription) {
        ret = rcl_subscription_get_content_filter(subscription, &mut current);
        if ret != RCL_RET_OK {
            set_error!(c"Failed to get cft expression parameters");
        }
    }
    if ret == RCL_RET_OK {
        ret = add_goal_id(client, &current, &goal_id);
    }
    if ret != RCL_RET_OK {
        disable_filter(client);
    }
    release_filter_options(subscription, &mut current);
    ret
}

unsafe fn add_goal_id(
    client: *mut rcl_action_client_impl_t,
    current: &rcl_subscription_content_filter_options_t,
    goal_id: &Buffer<DecimalByte>,
) -> rcl_ret_t {
    let allocator = &(*client).options.allocator;
    let existing = &current.rmw_subscription_content_filter_options.expression_parameters;
    let count = existing.size + UUID_SIZE;
    if count > MAX_PARAMETERS {
        set_error!(c"Exceeded maximum number of filter expression parameters (100)");
        return RCL_RET_ERROR;
    }
    let Some(parameters) = Buffer::<*const c_char>::new(allocator, count) else {
        set_error!(c"Failed to allocate memory for expression parameters");
        return RCL_RET_BAD_ALLOC;
    };
    for index in 0..existing.size {
        *parameters.pointer.add(index) = *existing.data.add(index);
    }
    for index in 0..UUID_SIZE {
        *parameters.pointer.add(existing.size + index) = goal_id.pointer.add(index).cast();
    }
    let Ok(expression) = filter_expression(allocator, count) else {
        set_error!(c"Failed to generate new filter expression");
        // 絞り込みを設定済みのとき、上流はここで成功を返し、足せなかったゴールのフィードバックが届かなくなる。
        return RCL_RET_ERROR;
    };
    set_filter(
        &raw const (*client).feedback_subscription,
        expression.pointer.cast(),
        count,
        parameters.pointer,
        INIT_FAILURE,
        SET_FAILURE,
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_client_configure_feedback_subscription_filter_remove_goal_id(
    action_client: *const rcl_action_client_t,
    goal_id_array: *const u8,
    array_size: usize,
) -> rcl_ret_t {
    try_ret!(check_filter_request(action_client, goal_id_array, array_size));
    let client = (*action_client).r#impl;
    let subscription = &raw const (*client).feedback_subscription;
    if !rcl_subscription_is_cft_enabled(subscription) {
        return RCL_RET_OK;
    }
    let Some(goal_id) = goal_id_strings(&(*client).options.allocator, goal_id_array) else {
        return RCL_RET_ERROR;
    };
    let mut current = rcl_get_zero_initialized_subscription_content_filter_options();
    let ret = rcl_subscription_get_content_filter(subscription, &mut current);
    if ret != RCL_RET_OK {
        set_error!(c"Failed to get cft expression parameters");
        return ret;
    }
    let ret = remove_goal_id(client, &current, &goal_id);
    if ret != RCL_RET_OK {
        disable_filter(client);
    }
    release_filter_options(subscription, &mut current);
    ret
}

unsafe fn remove_goal_id(
    client: *mut rcl_action_client_impl_t,
    current: &rcl_subscription_content_filter_options_t,
    goal_id: &Buffer<DecimalByte>,
) -> rcl_ret_t {
    let subscription = &raw const (*client).feedback_subscription;
    let allocator = &(*client).options.allocator;
    let existing = &current.rmw_subscription_content_filter_options.expression_parameters;
    if !existing.size.is_multiple_of(UUID_SIZE) {
        set_error!(c"Expression parameters size is not divisible by goal ID array size");
        return RCL_RET_ERROR;
    }
    let is_goal = |start: &usize| unsafe {
        // SAFETY: `start` から16個は `existing` の範囲内で、どれもNUL終端の文字列を指す。
        (0..UUID_SIZE).all(|index| {
            let parameter = *existing.data.add(start + index);
            libc::strcmp(parameter, goal_id.pointer.add(index).cast()) == 0
        })
    };
    let Some(removed) = (0..existing.size).step_by(UUID_SIZE).find(is_goal) else {
        return RCL_RET_OK;
    };
    let count = existing.size - UUID_SIZE;
    if count == 0 {
        let everything = c"".as_ptr();
        return set_filter(subscription, everything, 0, null_mut(), INIT_FAILURE, SET_FAILURE);
    }
    let Some(parameters) = Buffer::<*const c_char>::new(allocator, count) else {
        set_error!(c"Failed to allocate memory for expression parameters");
        return RCL_RET_BAD_ALLOC;
    };
    for index in 0..count {
        let source = if index < removed { index } else { index + UUID_SIZE };
        *parameters.pointer.add(index) = *existing.data.add(source);
    }
    let expression = match filter_expression(allocator, count) {
        Ok(expression) => expression,
        Err(ret) => {
            set_error!(c"Failed to generate new filter expression");
            return ret;
        }
    };
    set_filter(
        subscription,
        expression.pointer.cast(),
        count,
        parameters.pointer,
        INIT_FAILURE,
        SET_FAILURE,
    )
}
