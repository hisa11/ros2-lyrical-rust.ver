//! `rcl/subscription.h`
use core::ffi::{c_char, c_void};
use core::ptr::{null, null_mut};
use ros2_abi::interfaces::*;
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::rosidl::*;
use ros2_abi::{
    can_return_with, check_allocator, check_arg, check_null_msg, set_error, write_stderr,
    write_stderr_fmt,
};

use crate::util::{or_placeholder, print_error_line, resolve_failure, type_info, yes_no};

const MAX_FILTER_PARAMETERS: usize = 100;

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_get_zero_initialized_subscription() -> rcl_subscription_t {
    rcl_subscription_t { r#impl: null_mut() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_init(
    subscription: *mut rcl_subscription_t,
    node: *const rcl_node_t,
    type_support: *const rosidl_message_type_support_t,
    topic_name: *const c_char,
    options: *const rcl_subscription_options_t,
) -> rcl_ret_t {
    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    let allocator = &(*options).allocator;
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(subscription, RCL_RET_INVALID_ARGUMENT);
    if !rcl_node_is_valid(node) {
        return RCL_RET_NODE_INVALID;
    }
    check_arg!(type_support, RCL_RET_INVALID_ARGUMENT);
    check_arg!(topic_name, RCL_RET_INVALID_ARGUMENT);
    debug!(rcl_subscription_init, c"Initializing subscription for topic name '%s'", topic_name);
    if !(*subscription).r#impl.is_null() {
        set_error!(c"subscription already initialized, or memory was uninitialized");
        return RCL_RET_ALREADY_INIT;
    }

    let mut resolved = null_mut();
    let ret = rcl_node_resolve_name(node, topic_name, *allocator, false, false, &mut resolved);
    let ret = if ret == RCL_RET_OK {
        create(subscription, node, type_support, resolved, &*options)
    } else {
        resolve_failure(ret, RCL_RET_TOPIC_NAME_INVALID)
    };
    allocator.free(resolved.cast());
    ret
}

unsafe fn create(
    subscription: *mut rcl_subscription_t,
    node: *const rcl_node_t,
    type_support: *const rosidl_message_type_support_t,
    topic_name: *const c_char,
    options: &rcl_subscription_options_t,
) -> rcl_ret_t {
    debug!(rcl_subscription_init, c"Expanded and remapped topic name '%s'", topic_name);
    let allocator = &options.allocator;
    let implementation: *mut rcl_subscription_impl_t =
        allocator.zalloc(1, size_of::<rcl_subscription_impl_t>()).cast();
    check_null_msg!(implementation, c"allocating memory failed", RCL_RET_BAD_ALLOC);
    // `options` が指すフィルタ等の所有権はここで移る。失敗したときも下で解放する（上流と同じ）。
    (*implementation).options = *options;

    let rmw_handle = rmw_create_subscription(
        rcl_node_get_rmw_handle(node),
        type_support,
        topic_name,
        &options.qos,
        &options.rmw_subscription_options,
    );
    let type_hash = 'fail: {
        if rmw_handle.is_null() {
            forward_error!();
            break 'fail None;
        }
        let actual_qos = &raw mut (*implementation).actual_qos;
        if rmw_subscription_get_actual_qos(rmw_handle, actual_qos) != RMW_RET_OK {
            forward_error!();
            break 'fail None;
        }
        type_info!(type_support).register(node, c"Failed to register type for subscription")
    };
    let Some(type_hash) = type_hash else {
        if !rmw_handle.is_null()
            && rmw_destroy_subscription(rcl_node_get_rmw_handle(node), rmw_handle) != RMW_RET_OK
        {
            print_error_line();
        }
        if rcl_subscription_options_fini(&raw mut (*implementation).options) != RCL_RET_OK {
            print_error_line();
        }
        allocator.free(implementation.cast());
        return RCL_RET_ERROR;
    };

    // `rmw_subscription_get_actual_qos` はこの項目を返さない。
    (*implementation).actual_qos.avoid_ros_namespace_conventions =
        options.qos.avoid_ros_namespace_conventions;
    (*implementation).rmw_handle = rmw_handle;
    (*implementation).type_hash = type_hash;
    (*subscription).r#impl = implementation;
    debug!(rcl_subscription_init, c"Subscription initialized");
    ros_trace_rcl_subscription_init(
        subscription.cast(),
        node.cast(),
        rmw_handle.cast(),
        topic_name,
        options.qos.depth,
    );
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_fini(
    subscription: *mut rcl_subscription_t,
    node: *mut rcl_node_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_SUBSCRIPTION_INVALID);
    can_return_with!(RCL_RET_NODE_INVALID);
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_return_with!(RCL_RET_ERROR);

    debug!(rcl_subscription_fini, c"Finalizing subscription");
    check_arg!(subscription, RCL_RET_SUBSCRIPTION_INVALID);
    if !rcl_node_is_valid_except_context(node) {
        return RCL_RET_NODE_INVALID;
    }
    let mut result = RCL_RET_OK;
    let implementation = (*subscription).r#impl;
    if !implementation.is_null() {
        let allocator = (*implementation).options.allocator;
        let rmw_node = rcl_node_get_rmw_handle(node);
        if rmw_node.is_null() {
            return RCL_RET_INVALID_ARGUMENT;
        }
        if rmw_destroy_subscription(rmw_node, (*implementation).rmw_handle) != RMW_RET_OK {
            forward_error!();
            result = RCL_RET_ERROR;
        }
        if rcl_subscription_options_fini(&raw mut (*implementation).options) != RCL_RET_OK {
            print_error_line();
            result = RCL_RET_ERROR;
        }
        if (*implementation).type_hash.version != ROSIDL_TYPE_HASH_VERSION_UNSET
            && rcl_node_type_cache_unregister_type(node, &raw const (*implementation).type_hash)
                != RCL_RET_OK
        {
            print_error_line();
            result = RCL_RET_ERROR;
        }
        allocator.free(implementation.cast());
        (*subscription).r#impl = null_mut();
    }
    debug!(rcl_subscription_fini, c"Subscription finalized");
    result
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_get_default_options() -> rcl_subscription_options_t
{
    // publisher と違い、環境変数が "0" のときだけ貸し出しメッセージを有効にする。
    let mut value = null();
    let error = rcutils_get_env(RCL_DISABLE_LOANED_MESSAGES_ENV_VAR, &mut value);
    let disable_loaned_message = if error.is_null() {
        libc::strcmp(value, c"0".as_ptr()) != 0
    } else {
        write_stderr!(c"Failed to get disable_loaned_message: ");
        write_stderr_fmt!(
            c"Error getting env var: 'RCL_DISABLE_LOANED_MESSAGES_ENV_VAR': %s\n",
            error
        );
        true
    };
    rcl_subscription_options_t {
        qos: rmw_qos_profile_default,
        allocator: rcutils_get_default_allocator(),
        rmw_subscription_options: rmw_get_default_subscription_options(),
        disable_loaned_message,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_options_fini(
    option: *mut rcl_subscription_options_t,
) -> rcl_ret_t {
    check_arg!(option, RCL_RET_INVALID_ARGUMENT);
    let allocator = &(*option).allocator;
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    let options = &raw mut (*option).rmw_subscription_options;
    if !(*options).content_filter_options.is_null() {
        let ret = rmw_subscription_content_filter_options_fini(
            (*options).content_filter_options,
            allocator,
        );
        if ret != RMW_RET_OK {
            write_stderr!(c"Failed to fini content filter options.\n");
            return rcl_convert_rmw_ret_to_rcl_ret(ret);
        }
        allocator.free((*options).content_filter_options.cast());
        (*options).content_filter_options = null_mut();
    }
    allocator.free((*options).acceptable_buffer_backends.cast_mut().cast());
    (*options).acceptable_buffer_backends = null();
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_options_set_acceptable_buffer_backends(
    acceptable_buffer_backends: *const c_char,
    options: *mut rcl_subscription_options_t,
) -> rcl_ret_t {
    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    let allocator = &(*options).allocator;
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    let slot = &raw mut (*options).rmw_subscription_options.acceptable_buffer_backends;
    allocator.free((*slot).cast_mut().cast());
    *slot = null();
    if acceptable_buffer_backends.is_null() || *acceptable_buffer_backends == 0 {
        return RCL_RET_OK;
    }
    let copy = rcutils_strdup(acceptable_buffer_backends, *allocator);
    check_null_msg!(
        copy,
        c"failed to allocate acceptable_buffer_backends string",
        RCL_RET_BAD_ALLOC
    );
    *slot = copy;
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_options_set_content_filter_options(
    filter_expression: *const c_char,
    expression_parameters_argc: usize,
    expression_parameter_argv: *mut *const c_char,
    options: *mut rcl_subscription_options_t,
) -> rcl_ret_t {
    check_arg!(filter_expression, RCL_RET_INVALID_ARGUMENT);
    if expression_parameters_argc > MAX_FILTER_PARAMETERS {
        set_error!(c"The maximum of expression parameters argument number is 100");
        return RCL_RET_INVALID_ARGUMENT;
    }
    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    let allocator = &(*options).allocator;
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);

    // 新しい内容を別に作り、できてから入れ替える。失敗しても今の設定は変わらない。
    let slot = &raw mut (*options).rmw_subscription_options.content_filter_options;
    let mut updated = rmw_get_zero_initialized_content_filter_options();
    let ret = rmw_subscription_content_filter_options_set(
        filter_expression,
        expression_parameters_argc,
        expression_parameter_argv,
        allocator,
        &mut updated,
    );
    if ret != RMW_RET_OK {
        return rcl_convert_rmw_ret_to_rcl_ret(ret);
    }
    if (*slot).is_null() {
        *slot = allocator.alloc(size_of::<rmw_subscription_content_filter_options_t>()).cast();
        if (*slot).is_null() {
            // `updated` の解放に失敗しても、返すのは確保の失敗。
            let _ = rmw_subscription_content_filter_options_fini(&mut updated, allocator);
            set_error!(c"failed to allocate memory");
            return RCL_RET_BAD_ALLOC;
        }
        (*slot).write(updated);
        return RCL_RET_OK;
    }
    let mut previous = (*slot).replace(updated);
    rcl_convert_rmw_ret_to_rcl_ret(rmw_subscription_content_filter_options_fini(
        &mut previous,
        allocator,
    ))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_zero_initialized_subscription_content_filter_options()
-> rcl_subscription_content_filter_options_t {
    rcl_subscription_content_filter_options_t {
        rmw_subscription_content_filter_options: rmw_get_zero_initialized_content_filter_options(),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_content_filter_options_init(
    subscription: *const rcl_subscription_t,
    filter_expression: *const c_char,
    expression_parameters_argc: usize,
    expression_parameter_argv: *mut *const c_char,
    options: *mut rcl_subscription_content_filter_options_t,
) -> rcl_ret_t {
    if !rcl_subscription_is_valid(subscription) {
        return RCL_RET_SUBSCRIPTION_INVALID;
    }
    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    let allocator = &raw const (*(*subscription).r#impl).options.allocator;
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    if expression_parameters_argc > MAX_FILTER_PARAMETERS {
        set_error!(c"The maximum of expression parameters argument number is 100");
        return RCL_RET_INVALID_ARGUMENT;
    }
    rcl_convert_rmw_ret_to_rcl_ret(rmw_subscription_content_filter_options_init(
        filter_expression,
        expression_parameters_argc,
        expression_parameter_argv,
        allocator,
        &raw mut (*options).rmw_subscription_content_filter_options,
    ))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_content_filter_options_set(
    subscription: *const rcl_subscription_t,
    filter_expression: *const c_char,
    expression_parameters_argc: usize,
    expression_parameter_argv: *mut *const c_char,
    options: *mut rcl_subscription_content_filter_options_t,
) -> rcl_ret_t {
    if !rcl_subscription_is_valid(subscription) {
        return RCL_RET_SUBSCRIPTION_INVALID;
    }
    if expression_parameters_argc > MAX_FILTER_PARAMETERS {
        set_error!(c"The maximum of expression parameters argument number is 100");
        return RCL_RET_INVALID_ARGUMENT;
    }
    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    let allocator = &raw const (*(*subscription).r#impl).options.allocator;
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    rcl_convert_rmw_ret_to_rcl_ret(rmw_subscription_content_filter_options_set(
        filter_expression,
        expression_parameters_argc,
        expression_parameter_argv,
        allocator,
        &raw mut (*options).rmw_subscription_content_filter_options,
    ))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_content_filter_options_fini(
    subscription: *const rcl_subscription_t,
    options: *mut rcl_subscription_content_filter_options_t,
) -> rcl_ret_t {
    if !rcl_subscription_is_valid(subscription) {
        return RCL_RET_SUBSCRIPTION_INVALID;
    }
    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    let allocator = &raw const (*(*subscription).r#impl).options.allocator;
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    rcl_convert_rmw_ret_to_rcl_ret(rmw_subscription_content_filter_options_fini(
        &raw mut (*options).rmw_subscription_content_filter_options,
        allocator,
    ))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_is_cft_enabled(
    subscription: *const rcl_subscription_t,
) -> bool {
    rcl_subscription_is_valid(subscription)
        && (*(*(*subscription).r#impl).rmw_handle).is_cft_enabled
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_is_cft_supported(
    subscription: *const rcl_subscription_t,
) -> bool {
    rcl_subscription_is_valid(subscription)
        && (*(*(*subscription).r#impl).rmw_handle).is_cft_supported
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_set_content_filter(
    subscription: *const rcl_subscription_t,
    options: *const rcl_subscription_content_filter_options_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_SUBSCRIPTION_INVALID);
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    if !rcl_subscription_is_valid(subscription) {
        return RCL_RET_SUBSCRIPTION_INVALID;
    }
    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    let implementation = (*subscription).r#impl;
    let filter = &raw const (*options).rmw_subscription_content_filter_options;
    let ret = rmw_subscription_set_content_filter((*implementation).rmw_handle, filter);
    if ret != RMW_RET_OK {
        forward_error!();
        return rcl_convert_rmw_ret_to_rcl_ret(ret);
    }
    rcl_subscription_options_set_content_filter_options(
        (*filter).filter_expression,
        (*filter).expression_parameters.size,
        (*filter).expression_parameters.data.cast(),
        &raw mut (*implementation).options,
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_get_content_filter(
    subscription: *const rcl_subscription_t,
    options: *mut rcl_subscription_content_filter_options_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_SUBSCRIPTION_INVALID);
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    if !rcl_subscription_is_valid(subscription) {
        return RCL_RET_SUBSCRIPTION_INVALID;
    }
    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    let implementation = (*subscription).r#impl;
    let allocator = &raw mut (*implementation).options.allocator;
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    rcl_convert_rmw_ret_to_rcl_ret(rmw_subscription_get_content_filter(
        (*implementation).rmw_handle,
        allocator,
        &raw mut (*options).rmw_subscription_content_filter_options,
    ))
}

/// 1通ぶんの受け取り。`take` は rmw の関数を呼び、第1引数に「受け取れたか」を書く。
unsafe fn take_one(
    subscription: *const rcl_subscription_t,
    message_info: *mut rmw_message_info_t,
    take: impl FnOnce(*const rmw_subscription_t, *mut bool, *mut rmw_message_info_t) -> rmw_ret_t,
) -> Result<bool, rcl_ret_t> {
    let mut placeholder = rmw_message_info_t::ZERO;
    let message_info = or_placeholder(message_info, &mut placeholder);
    message_info.write(rmw_message_info_t::ZERO);
    let mut taken = false;
    let ret = take((*(*subscription).r#impl).rmw_handle, &mut taken, message_info);
    if ret != RMW_RET_OK {
        forward_error!();
        return Err(rcl_convert_rmw_ret_to_rcl_ret(ret));
    }
    Ok(taken)
}

fn take_result(taken: bool) -> rcl_ret_t {
    if taken { RCL_RET_OK } else { RCL_RET_SUBSCRIPTION_TAKE_FAILED }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_take(
    subscription: *const rcl_subscription_t,
    ros_message: *mut c_void,
    message_info: *mut rmw_message_info_t,
    allocation: *mut rmw_subscription_allocation_t,
) -> rcl_ret_t {
    debug!(rcl_take, c"Subscription taking message");
    if !rcl_subscription_is_valid(subscription) {
        return RCL_RET_SUBSCRIPTION_INVALID;
    }
    check_arg!(ros_message, RCL_RET_INVALID_ARGUMENT);
    let taken = take_one(subscription, message_info, |handle, taken, info| {
        rmw_take_with_info(handle, ros_message, taken, info, allocation)
    });
    match taken {
        Ok(taken) => {
            debug!(rcl_take, c"Subscription take succeeded: %s", yes_no(taken));
            ros_trace_rcl_take(ros_message);
            take_result(taken)
        }
        Err(ret) => ret,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_take_sequence(
    subscription: *const rcl_subscription_t,
    count: usize,
    message_sequence: *mut rmw_message_sequence_t,
    message_info_sequence: *mut rmw_message_info_sequence_t,
    allocation: *mut rmw_subscription_allocation_t,
) -> rcl_ret_t {
    debug!(rcl_take_sequence, c"Subscription taking %zu messages", count);
    if !rcl_subscription_is_valid(subscription) {
        return RCL_RET_SUBSCRIPTION_INVALID;
    }
    check_arg!(message_sequence, RCL_RET_INVALID_ARGUMENT);
    check_arg!(message_info_sequence, RCL_RET_INVALID_ARGUMENT);
    if (*message_sequence).capacity < count {
        set_error!(c"Insufficient message sequence capacity for requested count");
        return RCL_RET_INVALID_ARGUMENT;
    }
    if (*message_info_sequence).capacity < count {
        set_error!(c"Insufficient message info sequence capacity for requested count");
        return RCL_RET_INVALID_ARGUMENT;
    }
    (*message_sequence).size = 0;
    (*message_info_sequence).size = 0;
    let mut taken = 0;
    let ret = rmw_take_sequence(
        (*(*subscription).r#impl).rmw_handle,
        count,
        message_sequence,
        message_info_sequence,
        &mut taken,
        allocation,
    );
    if ret != RMW_RET_OK {
        forward_error!();
        return rcl_convert_rmw_ret_to_rcl_ret(ret);
    }
    debug!(rcl_take_sequence, c"Subscription took %zu messages", taken);
    take_result(taken != 0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_take_serialized_message(
    subscription: *const rcl_subscription_t,
    serialized_message: *mut rcl_serialized_message_t,
    message_info: *mut rmw_message_info_t,
    allocation: *mut rmw_subscription_allocation_t,
) -> rcl_ret_t {
    debug!(rcl_take_serialized_message, c"Subscription taking serialized message");
    if !rcl_subscription_is_valid(subscription) {
        return RCL_RET_SUBSCRIPTION_INVALID;
    }
    check_arg!(serialized_message, RCL_RET_INVALID_ARGUMENT);
    let taken = take_one(subscription, message_info, |handle, taken, info| {
        rmw_take_serialized_message_with_info(handle, serialized_message, taken, info, allocation)
    });
    match taken {
        Ok(taken) => {
            debug!(
                rcl_take_serialized_message,
                c"Subscription serialized take succeeded: %s",
                yes_no(taken)
            );
            ros_trace_rcl_take(serialized_message.cast());
            take_result(taken)
        }
        Err(ret) => ret,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_take_dynamic_message(
    subscription: *const rcl_subscription_t,
    dynamic_message: *mut rosidl_dynamic_typesupport_dynamic_data_t,
    message_info: *mut rmw_message_info_t,
    allocation: *mut rmw_subscription_allocation_t,
) -> rcl_ret_t {
    debug!(rcl_take_dynamic_message, c"Subscription taking dynamic message");
    if !rcl_subscription_is_valid(subscription) {
        return RCL_RET_SUBSCRIPTION_INVALID;
    }
    check_arg!(dynamic_message, RCL_RET_INVALID_ARGUMENT);
    let taken = take_one(subscription, message_info, |handle, taken, info| {
        rmw_take_dynamic_message_with_info(handle, dynamic_message, taken, info, allocation)
    });
    match taken {
        Ok(taken) => {
            debug!(
                rcl_take_dynamic_message,
                c"Subscription dynamic take succeeded: %s",
                yes_no(taken)
            );
            take_result(taken)
        }
        Err(ret) => ret,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_take_loaned_message(
    subscription: *const rcl_subscription_t,
    loaned_message: *mut *mut c_void,
    message_info: *mut rmw_message_info_t,
    allocation: *mut rmw_subscription_allocation_t,
) -> rcl_ret_t {
    debug!(rcl_take_loaned_message, c"Subscription taking loaned message");
    if !rcl_subscription_is_valid(subscription) {
        return RCL_RET_SUBSCRIPTION_INVALID;
    }
    check_arg!(loaned_message, RCL_RET_INVALID_ARGUMENT);
    if !(*loaned_message).is_null() {
        set_error!(c"loaned message is already initialized");
        return RCL_RET_INVALID_ARGUMENT;
    }
    let taken = take_one(subscription, message_info, |handle, taken, info| {
        rmw_take_loaned_message_with_info(handle, loaned_message, taken, info, allocation)
    });
    match taken {
        Ok(taken) => {
            debug!(
                rcl_take_loaned_message,
                c"Subscription loaned take succeeded: %s",
                yes_no(taken)
            );
            ros_trace_rcl_take(*loaned_message);
            take_result(taken)
        }
        Err(ret) => ret,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_return_loaned_message_from_subscription(
    subscription: *const rcl_subscription_t,
    loaned_message: *mut c_void,
) -> rcl_ret_t {
    debug!(rcl_return_loaned_message_from_subscription, c"Subscription releasing loaned message");
    if !rcl_subscription_is_valid(subscription) {
        return RCL_RET_SUBSCRIPTION_INVALID;
    }
    check_arg!(loaned_message, RCL_RET_INVALID_ARGUMENT);
    rcl_convert_rmw_ret_to_rcl_ret(rmw_return_loaned_message_from_subscription(
        (*(*subscription).r#impl).rmw_handle,
        loaned_message,
    ))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_get_topic_name(
    subscription: *const rcl_subscription_t,
) -> *const c_char {
    if !rcl_subscription_is_valid(subscription) {
        return null();
    }
    (*(*(*subscription).r#impl).rmw_handle).topic_name
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_get_options(
    subscription: *const rcl_subscription_t,
) -> *const rcl_subscription_options_t {
    if !rcl_subscription_is_valid(subscription) {
        return null();
    }
    &raw const (*(*subscription).r#impl).options
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_get_rmw_handle(
    subscription: *const rcl_subscription_t,
) -> *mut rmw_subscription_t {
    if !rcl_subscription_is_valid(subscription) {
        return null_mut();
    }
    (*(*subscription).r#impl).rmw_handle
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_is_valid(
    subscription: *const rcl_subscription_t,
) -> bool {
    check_null_msg!(subscription, c"subscription pointer is invalid", false);
    let implementation = (*subscription).r#impl;
    check_null_msg!(implementation, c"subscription's implementation is invalid", false);
    check_null_msg!((*implementation).rmw_handle, c"subscription's rmw handle is invalid", false);
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_get_publisher_count(
    subscription: *const rcl_subscription_t,
    publisher_count: *mut usize,
) -> rmw_ret_t {
    can_return_with!(RCL_RET_SUBSCRIPTION_INVALID);
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    if !rcl_subscription_is_valid(subscription) {
        return RCL_RET_SUBSCRIPTION_INVALID;
    }
    check_arg!(publisher_count, RCL_RET_INVALID_ARGUMENT);
    let ret = rmw_subscription_count_matched_publishers(
        (*(*subscription).r#impl).rmw_handle,
        publisher_count,
    );
    if ret != RMW_RET_OK {
        forward_error!();
    }
    rcl_convert_rmw_ret_to_rcl_ret(ret)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_get_actual_qos(
    subscription: *const rcl_subscription_t,
) -> *const rmw_qos_profile_t {
    if !rcl_subscription_is_valid(subscription) {
        return null();
    }
    &raw const (*(*subscription).r#impl).actual_qos
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_can_loan_messages(
    subscription: *const rcl_subscription_t,
) -> bool {
    if !rcl_subscription_is_valid(subscription) {
        return false;
    }
    let implementation = (*subscription).r#impl;
    !(*implementation).options.disable_loaned_message
        && (*(*implementation).rmw_handle).can_loan_messages
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_subscription_set_on_new_message_callback(
    subscription: *const rcl_subscription_t,
    callback: rcl_event_callback_t,
    user_data: *const c_void,
) -> rcl_ret_t {
    if !rcl_subscription_is_valid(subscription) {
        return RCL_RET_INVALID_ARGUMENT;
    }
    rmw_subscription_set_on_new_message_callback(
        (*(*subscription).r#impl).rmw_handle,
        callback,
        user_data,
    )
}
