//! `rcl/graph.h`
use core::ffi::{CStr, c_char};
use core::ptr::null_mut;
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{
    can_return_with, check_allocator, check_arg, check_null_msg, set_error, set_error_fmt,
};

/// エラー状態をいったん消してから、同じ文で設定し直す（上書きの警告を出さない）。
macro_rules! take_and_forward_error {
    () => {{
        let error = rcutils_get_error_string();
        rcutils_reset_error();
        set_error!(CStr::from_ptr(error.str.as_ptr()));
    }};
}

macro_rules! check_node {
    ($node:ident) => {
        if !rcl_node_is_valid($node) {
            return RCL_RET_NODE_INVALID;
        }
    };
}

unsafe fn validate_node_name_and_namespace(
    node_name: *const c_char,
    node_namespace: *const c_char,
) -> rcl_ret_t {
    let mut result = 0;
    let ret = rmw_validate_namespace(node_namespace, &mut result, null_mut());
    if ret != RMW_RET_OK {
        forward_error!();
        return rcl_convert_rmw_ret_to_rcl_ret(ret);
    }
    if result != RMW_NAMESPACE_VALID {
        let reason = rmw_namespace_validation_result_string(result);
        set_error_fmt!(c"%s, result: %d", reason, result);
        return RCL_RET_NODE_INVALID_NAMESPACE;
    }
    let ret = rmw_validate_node_name(node_name, &mut result, null_mut());
    if ret != RMW_RET_OK {
        forward_error!();
        return rcl_convert_rmw_ret_to_rcl_ret(ret);
    }
    if result != RMW_NODE_NAME_VALID {
        let reason = rmw_node_name_validation_result_string(result);
        set_error_fmt!(c"%s, result: %d", reason, result);
        return RCL_RET_NODE_INVALID_NAME;
    }
    RCL_RET_OK
}

const NO_TOPICS: &CStr = c"topic_names_and_types argument is null";
const NO_SERVICES: &CStr = c"service_names_and_types argument is null";

/// 特定のノードの端点の一覧。引数を調べ、名前空間を補ってから `query` を呼ぶ。
unsafe fn names_and_types_by_node(
    node: *const rcl_node_t,
    allocator: *mut rcl_allocator_t,
    node_name: *const c_char,
    node_namespace: *const c_char,
    names_and_types: *mut rcl_names_and_types_t,
    null_message: &CStr,
    query: impl FnOnce(*const rmw_node_t, *mut rcutils_allocator_t, *const c_char) -> rmw_ret_t,
) -> rcl_ret_t {
    check_node!(node);
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(node_name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(node_namespace, RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(names_and_types, null_message, RCL_RET_INVALID_ARGUMENT);
    let namespace = if *node_namespace == 0 { c"/".as_ptr() } else { node_namespace };
    let ret = rmw_names_and_types_check_zero(names_and_types);
    if ret != RMW_RET_OK {
        return rcl_convert_rmw_ret_to_rcl_ret(ret);
    }
    let ret = validate_node_name_and_namespace(node_name, namespace);
    if ret != RCL_RET_OK {
        return ret;
    }
    let mut allocator = *allocator;
    rcl_convert_rmw_ret_to_rcl_ret(query(rcl_node_get_rmw_handle(node), &mut allocator, namespace))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_publisher_names_and_types_by_node(
    node: *const rcl_node_t,
    allocator: *mut rcl_allocator_t,
    no_demangle: bool,
    node_name: *const c_char,
    node_namespace: *const c_char,
    topic_names_and_types: *mut rcl_names_and_types_t,
) -> rcl_ret_t {
    let out = topic_names_and_types;
    names_and_types_by_node(
        node,
        allocator,
        node_name,
        node_namespace,
        out,
        NO_TOPICS,
        |node, allocator, namespace| {
            rmw_get_publisher_names_and_types_by_node(
                node,
                allocator,
                node_name,
                namespace,
                no_demangle,
                out,
            )
        },
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_subscriber_names_and_types_by_node(
    node: *const rcl_node_t,
    allocator: *mut rcl_allocator_t,
    no_demangle: bool,
    node_name: *const c_char,
    node_namespace: *const c_char,
    topic_names_and_types: *mut rcl_names_and_types_t,
) -> rcl_ret_t {
    let out = topic_names_and_types;
    names_and_types_by_node(
        node,
        allocator,
        node_name,
        node_namespace,
        out,
        NO_TOPICS,
        |node, allocator, namespace| {
            rmw_get_subscriber_names_and_types_by_node(
                node,
                allocator,
                node_name,
                namespace,
                no_demangle,
                out,
            )
        },
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_service_names_and_types_by_node(
    node: *const rcl_node_t,
    allocator: *mut rcl_allocator_t,
    node_name: *const c_char,
    node_namespace: *const c_char,
    service_names_and_types: *mut rcl_names_and_types_t,
) -> rcl_ret_t {
    let out = service_names_and_types;
    names_and_types_by_node(
        node,
        allocator,
        node_name,
        node_namespace,
        out,
        NO_SERVICES,
        |node, allocator, namespace| {
            rmw_get_service_names_and_types_by_node(node, allocator, node_name, namespace, out)
        },
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_client_names_and_types_by_node(
    node: *const rcl_node_t,
    allocator: *mut rcl_allocator_t,
    node_name: *const c_char,
    node_namespace: *const c_char,
    service_names_and_types: *mut rcl_names_and_types_t,
) -> rcl_ret_t {
    let out = service_names_and_types;
    names_and_types_by_node(
        node,
        allocator,
        node_name,
        node_namespace,
        out,
        NO_SERVICES,
        |node, allocator, namespace| {
            rmw_get_client_names_and_types_by_node(node, allocator, node_name, namespace, out)
        },
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_topic_names_and_types(
    node: *const rcl_node_t,
    allocator: *mut rcl_allocator_t,
    no_demangle: bool,
    topic_names_and_types: *mut rcl_names_and_types_t,
) -> rcl_ret_t {
    check_node!(node);
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(topic_names_and_types, NO_TOPICS, RCL_RET_INVALID_ARGUMENT);
    let mut ret = rmw_names_and_types_check_zero(topic_names_and_types);
    if ret == RMW_RET_OK {
        ret = rmw_get_topic_names_and_types(
            rcl_node_get_rmw_handle(node),
            &mut { *allocator },
            no_demangle,
            topic_names_and_types,
        );
    }
    rcl_convert_rmw_ret_to_rcl_ret(ret)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_service_names_and_types(
    node: *const rcl_node_t,
    allocator: *mut rcl_allocator_t,
    service_names_and_types: *mut rcl_names_and_types_t,
) -> rcl_ret_t {
    check_node!(node);
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_null_msg!(service_names_and_types, NO_SERVICES, RCL_RET_INVALID_ARGUMENT);
    let mut ret = rmw_names_and_types_check_zero(service_names_and_types);
    if ret == RMW_RET_OK {
        ret = rmw_get_service_names_and_types(
            rcl_node_get_rmw_handle(node),
            &mut { *allocator },
            service_names_and_types,
        );
    }
    rcl_convert_rmw_ret_to_rcl_ret(ret)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_names_and_types_init(
    names_and_types: *mut rcl_names_and_types_t,
    size: usize,
    allocator: *mut rcl_allocator_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    check_arg!(names_and_types, RCL_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, RCL_RET_INVALID_ARGUMENT);
    rcl_convert_rmw_ret_to_rcl_ret(rmw_names_and_types_init(names_and_types, size, allocator))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_names_and_types_fini(
    topic_names_and_types: *mut rcl_names_and_types_t,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    check_arg!(topic_names_and_types, RCL_RET_INVALID_ARGUMENT);
    rcl_convert_rmw_ret_to_rcl_ret(rmw_names_and_types_fini(topic_names_and_types))
}

/// 受け取り側の配列が空であることを確かめる。引数名がエラー文に入る。
macro_rules! check_empty_array {
    ($array:ident) => {
        check_arg!($array, RCL_RET_INVALID_ARGUMENT);
        if (*$array).size != 0 {
            rcutils_set_error_state(
                concat!(stringify!($array), " size is not zero\0").as_ptr().cast(),
                concat!(file!(), "\0").as_ptr().cast(),
                line!() as usize,
            );
            return RCL_RET_INVALID_ARGUMENT;
        }
        if !(*$array).data.is_null() {
            rcutils_set_error_state(
                concat!(stringify!($array), " is not null\0").as_ptr().cast(),
                concat!(file!(), "\0").as_ptr().cast(),
                line!() as usize,
            );
            return RCL_RET_INVALID_ARGUMENT;
        }
    };
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_node_names(
    node: *const rcl_node_t,
    _allocator: rcl_allocator_t,
    node_names: *mut rcutils_string_array_t,
    node_namespaces: *mut rcutils_string_array_t,
) -> rcl_ret_t {
    check_node!(node);
    check_empty_array!(node_names);
    check_empty_array!(node_namespaces);
    let ret = rmw_get_node_names(rcl_node_get_rmw_handle(node), node_names, node_namespaces);
    if ret != RMW_RET_OK {
        return rcl_convert_rmw_ret_to_rcl_ret(ret);
    }
    for i in 0..(*node_names).size {
        let name = *(*node_names).data.add(i);
        check_null_msg!(
            name,
            c"NULL node name returned by the RMW layer",
            RCL_RET_NODE_INVALID_NAME
        );
        if *name == 0 {
            set_error!(c"empty node name returned by the RMW layer");
            return RCL_RET_NODE_INVALID_NAME;
        }
    }
    for i in 0..(*node_namespaces).size {
        check_null_msg!(
            *(*node_namespaces).data.add(i),
            c"NULL node namespace returned by the RMW layer",
            RCL_RET_NODE_INVALID_NAMESPACE
        );
    }
    RCL_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_node_names_with_enclaves(
    node: *const rcl_node_t,
    _allocator: rcl_allocator_t,
    node_names: *mut rcutils_string_array_t,
    node_namespaces: *mut rcutils_string_array_t,
    enclaves: *mut rcutils_string_array_t,
) -> rcl_ret_t {
    check_node!(node);
    check_empty_array!(node_names);
    check_empty_array!(node_namespaces);
    check_empty_array!(enclaves);
    rcl_convert_rmw_ret_to_rcl_ret(rmw_get_node_names_with_enclaves(
        rcl_node_get_rmw_handle(node),
        node_names,
        node_namespaces,
        enclaves,
    ))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_count_publishers(
    node: *const rcl_node_t,
    topic_name: *const c_char,
    count: *mut usize,
) -> rcl_ret_t {
    check_node!(node);
    check_arg!(topic_name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(count, RCL_RET_INVALID_ARGUMENT);
    let node = rcl_node_get_rmw_handle(node);
    rcl_convert_rmw_ret_to_rcl_ret(rmw_count_publishers(node, topic_name, count))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_count_subscribers(
    node: *const rcl_node_t,
    topic_name: *const c_char,
    count: *mut usize,
) -> rcl_ret_t {
    check_node!(node);
    check_arg!(topic_name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(count, RCL_RET_INVALID_ARGUMENT);
    let node = rcl_node_get_rmw_handle(node);
    rcl_convert_rmw_ret_to_rcl_ret(rmw_count_subscribers(node, topic_name, count))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_count_clients(
    node: *const rcl_node_t,
    service_name: *const c_char,
    count: *mut usize,
) -> rcl_ret_t {
    check_node!(node);
    check_arg!(service_name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(count, RCL_RET_INVALID_ARGUMENT);
    let node = rcl_node_get_rmw_handle(node);
    rcl_convert_rmw_ret_to_rcl_ret(rmw_count_clients(node, service_name, count))
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_count_services(
    node: *const rcl_node_t,
    service_name: *const c_char,
    count: *mut usize,
) -> rcl_ret_t {
    check_node!(node);
    check_arg!(service_name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(count, RCL_RET_INVALID_ARGUMENT);
    let node = rcl_node_get_rmw_handle(node);
    rcl_convert_rmw_ret_to_rcl_ret(rmw_count_services(node, service_name, count))
}

type CountEntities =
    unsafe extern "C-unwind" fn(*const rcl_node_t, *const c_char, *mut usize) -> rcl_ret_t;

/// 端点の数が `expected_count` に届くか、`timeout`（負なら無制限）が過ぎるまで待つ。
unsafe fn wait_for_entities(
    node: *const rcl_node_t,
    allocator: *mut rcl_allocator_t,
    topic_name: *const c_char,
    expected_count: usize,
    timeout: rcutils_duration_value_t,
    success: *mut bool,
    count_entities: CountEntities,
) -> rcl_ret_t {
    check_node!(node);
    check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
    check_arg!(topic_name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(success, RCL_RET_INVALID_ARGUMENT);
    *success = false;

    let mut count = 0;
    let ret = count_entities(node, topic_name, &mut count);
    if ret != RCL_RET_OK {
        return ret;
    }
    if expected_count <= count {
        *success = true;
        return RCL_RET_OK;
    }

    let mut wait_set = rcl_get_zero_initialized_wait_set();
    let ret = rcl_wait_set_init(&mut wait_set, 0, 1, 0, 0, 0, 0, (*node).context, *allocator);
    if ret != RCL_RET_OK {
        return ret;
    }
    let ret = wait_on_graph(&mut wait_set, node, timeout, || {
        let ret = count_entities(node, topic_name, &mut count);
        if ret != RCL_RET_OK {
            return Err(ret);
        }
        *success = expected_count <= count;
        Ok(*success)
    });
    let fini_ret = rcl_wait_set_fini(&mut wait_set);
    if fini_ret != RCL_RET_OK && ret != RCL_RET_OK && ret != RCL_RET_TIMEOUT {
        return fini_ret;
    }
    ret
}

/// グラフが変わるたびに `done` を調べる。
unsafe fn wait_on_graph(
    wait_set: *mut rcl_wait_set_t,
    node: *const rcl_node_t,
    timeout: rcutils_duration_value_t,
    mut done: impl FnMut() -> Result<bool, rcl_ret_t>,
) -> rcl_ret_t {
    let guard_condition = rcl_node_get_graph_guard_condition(node);
    if guard_condition.is_null() {
        return RCL_RET_ERROR;
    }
    // `rcl_wait` と同じ時計で測る。
    let mut start = 0;
    if rcutils_system_time_now(&mut start) != RCUTILS_RET_OK {
        take_and_forward_error!();
        return RCL_RET_ERROR;
    }
    let mut remaining = timeout;
    loop {
        // クリアすると外れるので、待つたびに入れ直す。入れないと次のグラフの変化で起きられない。
        let ret = rcl_wait_set_add_guard_condition(wait_set, guard_condition, null_mut());
        if ret != RCL_RET_OK {
            return ret;
        }
        let ret = rcl_wait(wait_set, remaining);
        if ret != RCL_RET_OK && ret != RCL_RET_TIMEOUT {
            return ret;
        }
        match done() {
            Ok(true) => return RCL_RET_OK,
            Ok(false) => {}
            Err(ret) => return ret,
        }
        if timeout >= 0 {
            let mut now = 0;
            if rcutils_system_time_now(&mut now) != RCUTILS_RET_OK {
                take_and_forward_error!();
                return RCL_RET_ERROR;
            }
            remaining = timeout.saturating_sub(now.saturating_sub(start));
            if remaining <= 0 {
                return RCL_RET_TIMEOUT;
            }
        }
        let ret = rcl_wait_set_clear(wait_set);
        if ret != RCL_RET_OK {
            return ret;
        }
    }
}

macro_rules! define_wait_for {
    ($($function:ident($name:ident) => $count:ident;)+) => {$(
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $function(
            node: *const rcl_node_t,
            allocator: *mut rcl_allocator_t,
            $name: *const c_char,
            expected_count: usize,
            timeout: rcutils_duration_value_t,
            success: *mut bool,
        ) -> rcl_ret_t {
            wait_for_entities(node, allocator, $name, expected_count, timeout, success, $count)
        }
    )+};
}

define_wait_for! {
    rcl_wait_for_publishers(topic_name) => rcl_count_publishers;
    rcl_wait_for_subscribers(topic_name) => rcl_count_subscribers;
    rcl_wait_for_clients(service_name) => rcl_count_clients;
    rcl_wait_for_servers(service_name) => rcl_count_services;
}

/// 端点の詳細の一覧。topic と service で、配列の型とエラー文だけが違う。
macro_rules! define_info_by {
    ($function:ident($name:ident, $out:ident: $array:ty) => $query:ident, $check_zero:ident, $message:literal) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $function(
            node: *const rcl_node_t,
            allocator: *mut rcutils_allocator_t,
            $name: *const c_char,
            no_mangle: bool,
            $out: *mut $array,
        ) -> rcl_ret_t {
            check_node!(node);
            check_allocator!(allocator, c"invalid allocator", RCL_RET_INVALID_ARGUMENT);
            check_arg!($name, RCL_RET_INVALID_ARGUMENT);
            let ret = $check_zero($out);
            if ret != RMW_RET_OK {
                let error = rcutils_get_error_string();
                rcutils_reset_error();
                set_error_fmt!($message, error.str.as_ptr());
                return rcl_convert_rmw_ret_to_rcl_ret(ret);
            }
            let ret = $query(rcl_node_get_rmw_handle(node), allocator, $name, no_mangle, $out);
            if ret != RMW_RET_OK {
                take_and_forward_error!();
            }
            rcl_convert_rmw_ret_to_rcl_ret(ret)
        }
    };
}

define_info_by! {
    rcl_get_publishers_info_by_topic(topic_name, publishers_info: rmw_topic_endpoint_info_array_t)
        => rmw_get_publishers_info_by_topic, rmw_topic_endpoint_info_array_check_zero,
        c"rmw_topic_endpoint_info_array_t must be zero initialized: %s,\nUse rmw_get_zero_initialized_topic_endpoint_info_array"
}
define_info_by! {
    rcl_get_subscriptions_info_by_topic(topic_name, subscriptions_info: rmw_topic_endpoint_info_array_t)
        => rmw_get_subscriptions_info_by_topic, rmw_topic_endpoint_info_array_check_zero,
        c"rmw_topic_endpoint_info_array_t must be zero initialized: %s,\nUse rmw_get_zero_initialized_topic_endpoint_info_array"
}
define_info_by! {
    rcl_get_clients_info_by_service(service_name, clients_info: rmw_service_endpoint_info_array_t)
        => rmw_get_clients_info_by_service, rmw_service_endpoint_info_array_check_zero,
        c"rmw_service_endpoint_info_array_t must be zero initialized: %s,\nUse rmw_get_zero_initialized_service_endpoint_info_array"
}
define_info_by! {
    rcl_get_servers_info_by_service(service_name, servers_info: rmw_service_endpoint_info_array_t)
        => rmw_get_servers_info_by_service, rmw_service_endpoint_info_array_check_zero,
        c"rmw_service_endpoint_info_array_t must be zero initialized: %s,\nUse rmw_get_zero_initialized_service_endpoint_info_array"
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_service_server_is_available(
    node: *const rcl_node_t,
    client: *const rcl_client_t,
    is_available: *mut bool,
) -> rcl_ret_t {
    can_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_return_with!(RCL_RET_NODE_INVALID);
    check_node!(node);
    check_arg!(client, RCL_RET_INVALID_ARGUMENT);
    check_arg!(is_available, RCL_RET_INVALID_ARGUMENT);
    rcl_convert_rmw_ret_to_rcl_ret(rmw_service_server_is_available(
        rcl_node_get_rmw_handle(node),
        rcl_client_get_rmw_handle(client),
        is_available,
    ))
}
