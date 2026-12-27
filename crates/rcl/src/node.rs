//! `rcl/node.h`
use core::ffi::{CStr, c_char};
use core::mem::MaybeUninit;
use core::ptr::{null, null_mut};
use ros2_abi::interfaces::*;
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::rosidl::*;
use ros2_abi::{check_allocator, check_arg, check_null_msg, set_error, set_error_fmt};

use crate::util::{OwnedString, expect_error_is_set, lock_type_cache};

const DISABLE_LOANED_MESSAGES: &CStr = c"ROS_DISABLE_LOANED_MESSAGES";

/// `rcutils_format_string` の長さの上限。
const FORMAT_LIMIT: usize = 2048;

#[repr(transparent)]
pub struct StaticString(*const c_char);
// SAFETY: 書き換えられない文字列リテラルを指すだけ。
unsafe impl Sync for StaticString {}

// 配布版の `librcl.so` はこの変数を公開していないので、同じように隠す。
hidden!(RCL_DISABLE_LOANED_MESSAGES_ENV_VAR);

#[unsafe(no_mangle)]
pub static RCL_DISABLE_LOANED_MESSAGES_ENV_VAR: StaticString =
    StaticString(DISABLE_LOANED_MESSAGES.as_ptr());

/// 名前空間 `/a/b` のノード `c` のロガー名は `a.b.c`。
unsafe fn create_logger_name(
    node_name: *const c_char,
    node_namespace: *const c_char,
    allocator: rcl_allocator_t,
) -> *mut c_char {
    if CStr::from_ptr(node_namespace).count_bytes() == 1 {
        return rcutils_strdup(node_name, allocator);
    }
    let dotted = OwnedString {
        value: rcutils_repl_str(node_namespace.add(1), c"/".as_ptr(), c".".as_ptr(), &allocator),
        allocator,
    };
    if dotted.value.is_null() {
        return null_mut();
    }
    rcutils_format_string_limit(
        allocator,
        FORMAT_LIMIT,
        c"%s%s%s".as_ptr(),
        dotted.value,
        c".".as_ptr(),
        node_name,
    )
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_get_zero_initialized_node() -> rcl_node_t {
    rcl_node_t { context: null_mut(), r#impl: null_mut() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_init(
    node: *mut rcl_node_t,
    name: *const c_char,
    namespace_: *const c_char,
    context: *mut rcl_context_t,
    options: *const rcl_node_options_t,
) -> rcl_ret_t {
    check_arg!(options, RCL_RET_INVALID_ARGUMENT);
    let allocator = (*options).allocator;
    check_allocator!(&allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(namespace_, RCL_RET_INVALID_ARGUMENT);
    check_arg!(node, RCL_RET_INVALID_ARGUMENT);
    debug!(rcl_node_init, c"Initializing node '%s' in namespace '%s'", name, namespace_);
    if !(*node).r#impl.is_null() {
        set_error!(c"node already initialized, or struct memory was unintialized");
        return RCL_RET_ALREADY_INIT;
    }
    check_null_msg!(context, c"given context in options is NULL", RCL_RET_INVALID_ARGUMENT);
    if !rcl_context_is_valid(context) {
        set_error!(
            c"the given context is not valid, either rcl_init() was not called or rcl_shutdown() was called."
        );
        return RCL_RET_NOT_INIT;
    }

    let mut validation_result = 0;
    let ret = rmw_validate_node_name(name, &mut validation_result, null_mut());
    if ret != RMW_RET_OK {
        forward_error!();
        return ret;
    }
    if validation_result != RMW_NODE_NAME_VALID {
        set_error!(CStr::from_ptr(rmw_node_name_validation_result_string(validation_result)));
        return RCL_RET_NODE_INVALID_NAME;
    }

    let mut namespace = OwnedString::empty(allocator);
    namespace.value = match *namespace_ as u8 {
        0 => rcutils_strdup(c"/".as_ptr(), allocator),
        b'/' => rcutils_strdup(namespace_, allocator),
        _ => rcutils_format_string_limit(allocator, FORMAT_LIMIT, c"/%s".as_ptr(), namespace_),
    };
    check_null_msg!(namespace.value, c"failed to format node namespace string", RCL_RET_BAD_ALLOC);

    if let Err(ret) = initialize(node, name, namespace, context, options) {
        if !(*node).r#impl.is_null() {
            discard((*node).r#impl, node, allocator);
        }
        *node = rcl_get_zero_initialized_node();
        return ret;
    }

    debug!(rcl_node_init, c"Node initialized");
    ros_trace_rcl_node_init(
        node.cast_const().cast(),
        rcl_node_get_rmw_handle(node).cast_const().cast(),
        rcl_node_get_name(node),
        rcl_node_get_namespace(node),
    );
    RCL_RET_OK
}

fn check(ret: rcl_ret_t) -> Result<(), rcl_ret_t> {
    if ret == RCL_RET_OK { Ok(()) } else { Err(ret) }
}

/// 失敗したときは、そこまでに作ったものを `node->impl` に残して返す。
unsafe fn initialize(
    node: *mut rcl_node_t,
    mut name: *const c_char,
    mut namespace: OwnedString,
    context: *mut rcl_context_t,
    options: *const rcl_node_options_t,
) -> Result<(), rcl_ret_t> {
    let allocator = (*options).allocator;
    let mut validation_result = 0;
    let ret = rmw_validate_namespace(namespace.value, &mut validation_result, null_mut());
    if ret != RMW_RET_OK {
        forward_error!();
        return Err(ret);
    }
    if validation_result != RMW_NAMESPACE_VALID {
        set_error_fmt!(
            c"%s, result: %d",
            rmw_namespace_validation_result_string(validation_result),
            validation_result,
        );
        return Err(RCL_RET_NODE_INVALID_NAMESPACE);
    }

    let implementation: *mut rcl_node_impl_t =
        allocator.zalloc(1, size_of::<rcl_node_impl_t>()).cast();
    check_null_msg!(implementation, c"allocating memory failed", Err(RCL_RET_BAD_ALLOC));
    (*node).r#impl = implementation;
    (*implementation).options = rcl_node_get_default_options();
    (*implementation).registered_types_by_type_hash = rcutils_get_zero_initialized_hash_map();
    (*node).context = context;
    check(rcl_node_options_copy(options, &raw mut (*implementation).options))?;

    let local_arguments = &raw const (*implementation).options.arguments;
    let global_arguments = if (*implementation).options.use_global_arguments {
        &raw const (*context).global_arguments
    } else {
        null()
    };
    let mut remapped_name = OwnedString::empty(allocator);
    check(rcl_remap_node_name(
        local_arguments,
        global_arguments,
        name,
        allocator,
        &mut remapped_name.value,
    ))?;
    if !remapped_name.value.is_null() {
        name = remapped_name.value;
    }
    let mut remapped_namespace = OwnedString::empty(allocator);
    check(rcl_remap_node_namespace(
        local_arguments,
        global_arguments,
        name,
        allocator,
        &mut remapped_namespace.value,
    ))?;
    if !remapped_namespace.value.is_null() {
        namespace = remapped_namespace;
    }

    let bytes = CStr::from_ptr(namespace.value).to_bytes();
    let format = if bytes.ends_with(b"/") { c"%s%s" } else { c"%s/%s" };
    (*implementation).fq_name = rcutils_format_string_limit(
        allocator,
        FORMAT_LIMIT,
        format.as_ptr(),
        namespace.value,
        name,
    );
    check_null_msg!(
        (*implementation).fq_name,
        c"creating fully qualified name failed",
        Err(RCL_RET_BAD_ALLOC)
    );
    (*implementation).logger_name = create_logger_name(name, namespace.value, allocator);
    check_null_msg!(
        (*implementation).logger_name,
        c"creating logger name failed",
        Err(RCL_RET_ERROR)
    );

    let rmw_context = &raw mut (*(*context).r#impl).rmw_context;
    debug!(rcl_node_init, c"Using domain ID of '%zu'", (*rmw_context).actual_domain_id);
    let rmw_node = rmw_create_node(rmw_context, name, namespace.value);
    if rmw_node.is_null() {
        expect_error_is_set(RCL_RET_ERROR);
        return Err(RCL_RET_ERROR);
    }
    (*implementation).rmw_node_handle = rmw_node;

    let rmw_guard_condition = rmw_node_get_graph_guard_condition(rmw_node);
    if rmw_guard_condition.is_null() {
        expect_error_is_set(RCL_RET_ERROR);
        return Err(RCL_RET_ERROR);
    }
    let guard_condition: *mut rcl_guard_condition_t =
        allocator.alloc(size_of::<rcl_guard_condition_t>()).cast();
    check_null_msg!(guard_condition, c"allocating memory failed", Err(RCL_RET_BAD_ALLOC));
    guard_condition.write(rcl_get_zero_initialized_guard_condition());
    (*implementation).graph_guard_condition = guard_condition;
    let mut guard_condition_options = rcl_guard_condition_get_default_options();
    guard_condition_options.allocator = allocator;
    check(rcl_guard_condition_init_from_rmw(
        guard_condition,
        rmw_guard_condition,
        context,
        guard_condition_options,
    ))?;

    // このノードに作る端点の型をすべて記録できるよう、最初の端点より前に用意する。
    check(rcl_node_type_cache_init(node))
}

/// 作りかけの `impl` を片付ける。ここでの失敗はログに出すだけで、最初の失敗を呼び出し側へ返す。
unsafe fn discard(
    implementation: *mut rcl_node_impl_t,
    node: *mut rcl_node_t,
    allocator: rcl_allocator_t,
) {
    macro_rules! report {
        ($failed:expr, $format:expr) => {
            if $failed {
                let error = rcutils_get_error_string();
                log!(rcl_node_init, RCUTILS_LOG_SEVERITY_ERROR, $format, error.str.as_ptr());
            }
        };
    }
    if !(*implementation).registered_types_by_type_hash.r#impl.is_null() {
        report!(
            rcl_node_type_cache_fini(node) != RCL_RET_OK,
            c"Failed to fini type cache for node: %s"
        );
    }
    let guard_condition = (*implementation).graph_guard_condition;
    if !guard_condition.is_null() {
        report!(
            rcl_guard_condition_fini(guard_condition) != RCL_RET_OK,
            c"failed to fini guard condition in error recovery: %s"
        );
        allocator.free(guard_condition.cast());
    }
    if !(*implementation).rmw_node_handle.is_null() {
        report!(
            rmw_destroy_node((*implementation).rmw_node_handle) != RMW_RET_OK,
            c"failed to fini rmw node in error recovery: %s"
        );
    }
    allocator.free((*implementation).logger_name.cast_mut().cast());
    allocator.free((*implementation).fq_name.cast_mut().cast());
    report!(
        rcl_node_options_fini(&raw mut (*implementation).options) != RCL_RET_OK,
        c"failed to fini node options: %s"
    );
    allocator.free(implementation.cast());
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_fini(node: *mut rcl_node_t) -> rcl_ret_t {
    debug!(rcl_node_fini, c"Finalizing node");
    check_arg!(node, RCL_RET_NODE_INVALID);
    let implementation = (*node).r#impl;
    if implementation.is_null() {
        return RCL_RET_OK;
    }
    let allocator = (*implementation).options.allocator;
    let mut result = RCL_RET_OK;
    if rcl_node_type_cache_fini(node) != RCL_RET_OK {
        set_error!(c"Unable to fini type cache for node.");
        result = RCL_RET_ERROR;
    }
    if rmw_destroy_node((*implementation).rmw_node_handle) != RMW_RET_OK {
        forward_error!();
        result = RCL_RET_ERROR;
    }
    if rcl_guard_condition_fini((*implementation).graph_guard_condition) != RCL_RET_OK {
        forward_error!();
        result = RCL_RET_ERROR;
    }
    allocator.free((*implementation).graph_guard_condition.cast());
    allocator.free((*implementation).logger_name.cast_mut().cast());
    allocator.free((*implementation).fq_name.cast_mut().cast());
    if !(*implementation).options.arguments.r#impl.is_null() {
        // 失敗しても `impl` は手放す。残すと、もう一度呼ばれたときに解放済みの中身へ触る。
        let ret = rcl_arguments_fini(&raw mut (*implementation).options.arguments);
        if ret != RCL_RET_OK {
            result = ret;
        }
    }
    allocator.free(implementation.cast());
    (*node).r#impl = null_mut();
    debug!(rcl_node_fini, c"Node finalized");
    result
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_is_valid_except_context(node: *const rcl_node_t) -> bool {
    check_null_msg!(node, c"rcl node pointer is invalid", false);
    check_null_msg!((*node).r#impl, c"rcl node implementation is invalid", false);
    check_null_msg!((*(*node).r#impl).rmw_node_handle, c"rcl node's rmw handle is invalid", false);
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_is_valid(node: *const rcl_node_t) -> bool {
    if !rcl_node_is_valid_except_context(node) {
        return false;
    }
    if !rcl_context_is_valid((*node).context) {
        set_error!(c"rcl node's context is invalid");
        return false;
    }
    true
}

/// コンテキストの終了後も使える取り出し関数のための `node->impl`。
unsafe fn valid_impl(node: *const rcl_node_t) -> Option<*mut rcl_node_impl_t> {
    rcl_node_is_valid_except_context(node).then(|| (*node).r#impl)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_get_name(node: *const rcl_node_t) -> *const c_char {
    valid_impl(node).map_or(null(), |implementation| (*(*implementation).rmw_node_handle).name)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_get_namespace(node: *const rcl_node_t) -> *const c_char {
    valid_impl(node)
        .map_or(null(), |implementation| (*(*implementation).rmw_node_handle).namespace_)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_get_fully_qualified_name(
    node: *const rcl_node_t,
) -> *const c_char {
    valid_impl(node).map_or(null(), |implementation| (*implementation).fq_name)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_get_options(
    node: *const rcl_node_t,
) -> *const rcl_node_options_t {
    valid_impl(node).map_or(null(), |implementation| &raw const (*implementation).options)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_get_domain_id(
    node: *const rcl_node_t,
    domain_id: *mut usize,
) -> rcl_ret_t {
    if !rcl_node_is_valid(node) {
        return RCL_RET_NODE_INVALID;
    }
    check_arg!(domain_id, RCL_RET_INVALID_ARGUMENT);
    rcl_context_get_domain_id((*node).context, domain_id)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_get_rmw_handle(
    node: *const rcl_node_t,
) -> *mut rmw_node_t {
    valid_impl(node).map_or(null_mut(), |implementation| (*implementation).rmw_node_handle)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_get_rcl_instance_id(node: *const rcl_node_t) -> u64 {
    if !rcl_node_is_valid_except_context(node) {
        return 0;
    }
    rcl_context_get_instance_id((*node).context)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_get_graph_guard_condition(
    node: *const rcl_node_t,
) -> *const rcl_guard_condition_t {
    valid_impl(node)
        .map_or(null(), |implementation| (*implementation).graph_guard_condition.cast_const())
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_get_logger_name(node: *const rcl_node_t) -> *const c_char {
    valid_impl(node).map_or(null(), |implementation| (*implementation).logger_name)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_disable_loaned_message(
    disable_loaned_message: *mut bool,
) -> rcl_ret_t {
    check_arg!(disable_loaned_message, RCL_RET_INVALID_ARGUMENT);
    let mut value = c"".as_ptr();
    let failure = rcutils_get_env(DISABLE_LOANED_MESSAGES.as_ptr(), &mut value);
    if !failure.is_null() {
        set_error_fmt!(
            c"Error getting env var: 'RCL_DISABLE_LOANED_MESSAGES_ENV_VAR': %s\n",
            failure
        );
        return RCL_RET_ERROR;
    }
    *disable_loaned_message = CStr::from_ptr(value) == c"1";
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_type_description_service_handle_request(
    node: *mut rcl_node_t,
    request_header: *const rmw_request_id_t,
    request: *const type_description_interfaces__srv__GetTypeDescription_Request,
    response: *mut type_description_interfaces__srv__GetTypeDescription_Response,
) {
    check_null_msg!(node, c"invalid node handle", ());
    check_null_msg!((*node).r#impl, c"invalid node", ());
    check_null_msg!(request_header, c"invalid request header", ());
    check_null_msg!(request, c"null request pointer", ());
    check_null_msg!(response, c"null response pointer", ());

    if !type_description_interfaces__srv__GetTypeDescription_Response__init(response) {
        log!(
            rcl_node_type_description_service_handle_request,
            RCUTILS_LOG_SEVERITY_ERROR,
            c"Failed to initialize service response."
        );
        return;
    }
    let failure = fill_response(node, request, response);
    (*response).successful = failure.is_none();
    if let Some(reason) = failure {
        rosidl_runtime_c__String__assign(&raw mut (*response).failure_reason, reason.as_ptr());
    }
}

/// 失敗したら、応答に書く理由を返す。
unsafe fn fill_response(
    node: *const rcl_node_t,
    request: *const type_description_interfaces__srv__GetTypeDescription_Request,
    response: *mut type_description_interfaces__srv__GetTypeDescription_Response,
) -> Option<&'static CStr> {
    let requested = (*request).type_hash.data;
    let mut type_hash = MaybeUninit::uninit();
    if rosidl_parse_type_hash_string(requested, type_hash.as_mut_ptr()) != RCUTILS_RET_OK {
        log!(
            rcl_node_type_description_service_handle_request,
            RCUTILS_LOG_SEVERITY_ERROR,
            c"Failed to parse type hash '%s'",
            requested
        );
        return Some(c"Failed to parse type hash");
    }

    let _guard = lock_type_cache();
    let mut type_info = MaybeUninit::uninit();
    if rcl_node_type_cache_get_type_info(node, type_hash.as_ptr(), type_info.as_mut_ptr())
        != RCL_RET_OK
    {
        return Some(c"Type not currently in use by this node");
    }
    let type_info: rcl_type_info_t = type_info.assume_init();
    if !type_description_interfaces__msg__TypeDescription__copy(
        type_info.type_description,
        &raw mut (*response).type_description,
    ) {
        return Some(c"Failed to populate TypeDescription to response.");
    }
    if (*request).include_type_sources
        && !type_description_interfaces__msg__TypeSource__Sequence__copy(
            type_info.type_sources,
            &raw mut (*response).type_sources,
        )
    {
        return Some(c"Failed to populate TypeSource_Sequence to response.");
    }
    None
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_type_description_service_init(
    service: *mut rcl_service_t,
    node: *const rcl_node_t,
) -> rcl_ret_t {
    check_arg!(service, RCL_RET_INVALID_ARGUMENT);
    check_arg!(node, RCL_RET_INVALID_ARGUMENT);
    check_null_msg!((*node).r#impl, c"node->impl argument is null", RCL_RET_NODE_INVALID);
    if rcl_service_is_valid(service) {
        return RCL_RET_ALREADY_INIT;
    }
    rcutils_reset_error();

    let type_support =
        rosidl_typesupport_c__get_service_type_support_handle__type_description_interfaces__srv__GetTypeDescription();
    let options = rcl_service_get_default_options();
    let allocator = (*(*(*node).context).r#impl).allocator;
    let mut service_name = OwnedString::empty(allocator);
    let ret = rcl_node_resolve_name(
        node,
        c"~/get_type_description".as_ptr(),
        allocator,
        true,
        true,
        &mut service_name.value,
    );
    if ret != RCL_RET_OK {
        set_error!(c"Failed to construct ~/get_type_description service name");
        return ret;
    }
    rcl_service_init(service, node, type_support, service_name.value, &options)
}
