//! `rmw_*` の転送関数。
//!
//! 送受信のたびに通る経路なので、解決済みならアドレスの読み出し1回と間接呼び出しだけで済ませる。
use core::ffi::{CStr, c_char, c_void};
use core::ptr::{null, null_mut};

use ros2_abi::rcutils::{rcutils_allocator_t, rcutils_string_array_t};
use ros2_abi::rmw::*;
use ros2_abi::rosidl::*;

use crate::library::Symbol;

/// 転送先を解決できないときの戻り値。upstreamの表は、戻り値の型だけで決まっている。
trait Unavailable {
    const VALUE: Self;
}
impl Unavailable for rmw_ret_t {
    const VALUE: Self = RMW_RET_ERROR;
}
impl Unavailable for bool {
    const VALUE: Self = false;
}
impl<T> Unavailable for *const T {
    const VALUE: Self = null();
}
impl<T> Unavailable for *mut T {
    const VALUE: Self = null_mut();
}

macro_rules! forward {
    ($list:ident; $($name:ident($($arg:ident: $ty:ty),* $(,)?) -> $ret:ty;)*) => {
        #[allow(non_upper_case_globals)]
        mod $list {
            use super::*;
            $(pub static $name: Symbol = Symbol::new(
                match CStr::from_bytes_with_nul(concat!(stringify!($name), "\0").as_bytes()) {
                    Ok(name) => name,
                    Err(_) => unreachable!(),
                },
            );)*
            // 配布版では prefetched の分しか使わない。
            #[allow(dead_code)]
            pub static ALL: &[&Symbol] = &[$(&$name),*];
        }
        $(
            #[unsafe(no_mangle)]
            pub unsafe extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
                type Signature = unsafe extern "C-unwind" fn($($ty),*) -> $ret;
                // ヘッダと照合済みの宣言と、型が同じことを確かめる。
                const _: Signature = ros2_abi::rmw::$name;
                let address = $list::$name.get();
                if address.is_null() {
                    return Unavailable::VALUE;
                }
                // SAFETY: RMWは同じ名前の関数を、rmwのヘッダどおりの型で公開している。
                core::mem::transmute::<*mut c_void, Signature>(address)($($arg),*)
            }
        )*
    };
}

// rmw_init が前もって解決する関数。見つからないものがあると最後のエラー文が残るので、
// 並びもupstreamの prefetch_symbols に合わせる。
forward! { prefetched;
    rmw_get_implementation_identifier() -> *const c_char;
    rmw_init_options_init(
        init_options: *mut rmw_init_options_t, allocator: rcutils_allocator_t,
    ) -> rmw_ret_t;
    rmw_init_options_copy(
        src: *const rmw_init_options_t, dst: *mut rmw_init_options_t,
    ) -> rmw_ret_t;
    rmw_init_options_fini(init_options: *mut rmw_init_options_t) -> rmw_ret_t;
    rmw_shutdown(context: *mut rmw_context_t) -> rmw_ret_t;
    rmw_context_fini(context: *mut rmw_context_t) -> rmw_ret_t;
    rmw_get_serialization_format() -> *const c_char;
    rmw_create_node(
        context: *mut rmw_context_t, name: *const c_char, namespace_: *const c_char,
    ) -> *mut rmw_node_t;
    rmw_destroy_node(node: *mut rmw_node_t) -> rmw_ret_t;
    rmw_node_get_graph_guard_condition(node: *const rmw_node_t) -> *const rmw_guard_condition_t;
    rmw_init_publisher_allocation(
        type_support: *const rosidl_message_type_support_t,
        message_bounds: *const rosidl_runtime_c__Sequence__bound,
        allocation: *mut rmw_publisher_allocation_t,
    ) -> rmw_ret_t;
    rmw_fini_publisher_allocation(allocation: *mut rmw_publisher_allocation_t) -> rmw_ret_t;
    rmw_create_publisher(
        node: *const rmw_node_t,
        type_support: *const rosidl_message_type_support_t,
        topic_name: *const c_char,
        qos_profile: *const rmw_qos_profile_t,
        publisher_options: *const rmw_publisher_options_t,
    ) -> *mut rmw_publisher_t;
    rmw_destroy_publisher(node: *mut rmw_node_t, publisher: *mut rmw_publisher_t) -> rmw_ret_t;
    rmw_borrow_loaned_message(
        publisher: *const rmw_publisher_t,
        type_support: *const rosidl_message_type_support_t,
        ros_message: *mut *mut c_void,
    ) -> rmw_ret_t;
    rmw_return_loaned_message_from_publisher(
        publisher: *const rmw_publisher_t, loaned_message: *mut c_void,
    ) -> rmw_ret_t;
    rmw_publish(
        publisher: *const rmw_publisher_t,
        ros_message: *const c_void,
        allocation: *mut rmw_publisher_allocation_t,
    ) -> rmw_ret_t;
    rmw_publish_loaned_message(
        publisher: *const rmw_publisher_t,
        ros_message: *mut c_void,
        allocation: *mut rmw_publisher_allocation_t,
    ) -> rmw_ret_t;
    rmw_publisher_count_matched_subscriptions(
        publisher: *const rmw_publisher_t, subscription_count: *mut usize,
    ) -> rmw_ret_t;
    rmw_publisher_get_actual_qos(
        publisher: *const rmw_publisher_t, qos: *mut rmw_qos_profile_t,
    ) -> rmw_ret_t;
    rmw_publisher_event_init(
        rmw_event: *mut rmw_event_t,
        publisher: *const rmw_publisher_t,
        event_type: rmw_event_type_t,
    ) -> rmw_ret_t;
    rmw_publish_serialized_message(
        publisher: *const rmw_publisher_t,
        serialized_message: *const rmw_serialized_message_t,
        allocation: *mut rmw_publisher_allocation_t,
    ) -> rmw_ret_t;
    rmw_publisher_assert_liveliness(publisher: *const rmw_publisher_t) -> rmw_ret_t;
    rmw_publisher_wait_for_all_acked(
        publisher: *const rmw_publisher_t, wait_timeout: rmw_time_t,
    ) -> rmw_ret_t;
    rmw_get_serialized_message_size(
        type_support: *const rosidl_message_type_support_t,
        message_bounds: *const rosidl_runtime_c__Sequence__bound,
        size: *mut usize,
    ) -> rmw_ret_t;
    rmw_serialize(
        ros_message: *const c_void,
        type_support: *const rosidl_message_type_support_t,
        serialized_message: *mut rmw_serialized_message_t,
    ) -> rmw_ret_t;
    rmw_deserialize(
        serialized_message: *const rmw_serialized_message_t,
        type_support: *const rosidl_message_type_support_t,
        ros_message: *mut c_void,
    ) -> rmw_ret_t;
    rmw_init_subscription_allocation(
        type_support: *const rosidl_message_type_support_t,
        message_bounds: *const rosidl_runtime_c__Sequence__bound,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    rmw_fini_subscription_allocation(allocation: *mut rmw_subscription_allocation_t) -> rmw_ret_t;
    rmw_create_subscription(
        node: *const rmw_node_t,
        type_support: *const rosidl_message_type_support_t,
        topic_name: *const c_char,
        qos_policies: *const rmw_qos_profile_t,
        subscription_options: *const rmw_subscription_options_t,
    ) -> *mut rmw_subscription_t;
    rmw_destroy_subscription(
        node: *mut rmw_node_t, subscription: *mut rmw_subscription_t,
    ) -> rmw_ret_t;
    rmw_subscription_count_matched_publishers(
        subscription: *const rmw_subscription_t, publisher_count: *mut usize,
    ) -> rmw_ret_t;
    rmw_subscription_get_actual_qos(
        subscription: *const rmw_subscription_t, qos: *mut rmw_qos_profile_t,
    ) -> rmw_ret_t;
    rmw_subscription_event_init(
        rmw_event: *mut rmw_event_t,
        subscription: *const rmw_subscription_t,
        event_type: rmw_event_type_t,
    ) -> rmw_ret_t;
    rmw_subscription_set_content_filter(
        subscription: *mut rmw_subscription_t,
        options: *const rmw_subscription_content_filter_options_t,
    ) -> rmw_ret_t;
    rmw_subscription_get_content_filter(
        subscription: *const rmw_subscription_t,
        allocator: *mut rcutils_allocator_t,
        options: *mut rmw_subscription_content_filter_options_t,
    ) -> rmw_ret_t;
    rmw_take(
        subscription: *const rmw_subscription_t,
        ros_message: *mut c_void,
        taken: *mut bool,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    rmw_take_with_info(
        subscription: *const rmw_subscription_t,
        ros_message: *mut c_void,
        taken: *mut bool,
        message_info: *mut rmw_message_info_t,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    rmw_take_serialized_message(
        subscription: *const rmw_subscription_t,
        serialized_message: *mut rmw_serialized_message_t,
        taken: *mut bool,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    rmw_take_serialized_message_with_info(
        subscription: *const rmw_subscription_t,
        serialized_message: *mut rmw_serialized_message_t,
        taken: *mut bool,
        message_info: *mut rmw_message_info_t,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    rmw_take_loaned_message(
        subscription: *const rmw_subscription_t,
        loaned_message: *mut *mut c_void,
        taken: *mut bool,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    rmw_take_loaned_message_with_info(
        subscription: *const rmw_subscription_t,
        loaned_message: *mut *mut c_void,
        taken: *mut bool,
        message_info: *mut rmw_message_info_t,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    rmw_return_loaned_message_from_subscription(
        subscription: *const rmw_subscription_t, loaned_message: *mut c_void,
    ) -> rmw_ret_t;
    rmw_create_client(
        node: *const rmw_node_t,
        type_support: *const rosidl_service_type_support_t,
        service_name: *const c_char,
        qos_policies: *const rmw_qos_profile_t,
    ) -> *mut rmw_client_t;
    rmw_destroy_client(node: *mut rmw_node_t, client: *mut rmw_client_t) -> rmw_ret_t;
    rmw_send_request(
        client: *const rmw_client_t, ros_request: *const c_void, sequence_id: *mut i64,
    ) -> rmw_ret_t;
    rmw_take_response(
        client: *const rmw_client_t,
        request_header: *mut rmw_service_info_t,
        ros_response: *mut c_void,
        taken: *mut bool,
    ) -> rmw_ret_t;
    rmw_create_service(
        node: *const rmw_node_t,
        type_support: *const rosidl_service_type_support_t,
        service_name: *const c_char,
        qos_profile: *const rmw_qos_profile_t,
    ) -> *mut rmw_service_t;
    rmw_destroy_service(node: *mut rmw_node_t, service: *mut rmw_service_t) -> rmw_ret_t;
    rmw_take_request(
        service: *const rmw_service_t,
        request_header: *mut rmw_service_info_t,
        ros_request: *mut c_void,
        taken: *mut bool,
    ) -> rmw_ret_t;
    rmw_send_response(
        service: *const rmw_service_t,
        request_header: *mut rmw_request_id_t,
        ros_response: *mut c_void,
    ) -> rmw_ret_t;
    rmw_take_event(
        event_handle: *const rmw_event_t, event_info: *mut c_void, taken: *mut bool,
    ) -> rmw_ret_t;
    rmw_event_type_is_supported(rmw_event_type: rmw_event_type_t) -> bool;
    rmw_create_guard_condition(context: *mut rmw_context_t) -> *mut rmw_guard_condition_t;
    rmw_destroy_guard_condition(guard_condition: *mut rmw_guard_condition_t) -> rmw_ret_t;
    rmw_trigger_guard_condition(guard_condition: *const rmw_guard_condition_t) -> rmw_ret_t;
    rmw_create_wait_set(context: *mut rmw_context_t, max_conditions: usize) -> *mut rmw_wait_set_t;
    rmw_destroy_wait_set(wait_set: *mut rmw_wait_set_t) -> rmw_ret_t;
    rmw_wait(
        subscriptions: *mut rmw_subscriptions_t,
        guard_conditions: *mut rmw_guard_conditions_t,
        services: *mut rmw_services_t,
        clients: *mut rmw_clients_t,
        events: *mut rmw_events_t,
        wait_set: *mut rmw_wait_set_t,
        wait_timeout: *const rmw_time_t,
    ) -> rmw_ret_t;
    rmw_get_publisher_names_and_types_by_node(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        node_name: *const c_char,
        node_namespace: *const c_char,
        no_demangle: bool,
        topic_names_and_types: *mut rmw_names_and_types_t,
    ) -> rmw_ret_t;
    rmw_get_subscriber_names_and_types_by_node(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        node_name: *const c_char,
        node_namespace: *const c_char,
        no_demangle: bool,
        topic_names_and_types: *mut rmw_names_and_types_t,
    ) -> rmw_ret_t;
    rmw_get_service_names_and_types_by_node(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        node_name: *const c_char,
        node_namespace: *const c_char,
        service_names_and_types: *mut rmw_names_and_types_t,
    ) -> rmw_ret_t;
    rmw_get_client_names_and_types_by_node(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        node_name: *const c_char,
        node_namespace: *const c_char,
        service_names_and_types: *mut rmw_names_and_types_t,
    ) -> rmw_ret_t;
    rmw_get_topic_names_and_types(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        no_demangle: bool,
        topic_names_and_types: *mut rmw_names_and_types_t,
    ) -> rmw_ret_t;
    rmw_get_service_names_and_types(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        service_names_and_types: *mut rmw_names_and_types_t,
    ) -> rmw_ret_t;
    rmw_get_node_names(
        node: *const rmw_node_t,
        node_names: *mut rcutils_string_array_t,
        node_namespaces: *mut rcutils_string_array_t,
    ) -> rmw_ret_t;
    rmw_get_node_names_with_enclaves(
        node: *const rmw_node_t,
        node_names: *mut rcutils_string_array_t,
        node_namespaces: *mut rcutils_string_array_t,
        enclaves: *mut rcutils_string_array_t,
    ) -> rmw_ret_t;
    rmw_count_publishers(
        node: *const rmw_node_t, topic_name: *const c_char, count: *mut usize,
    ) -> rmw_ret_t;
    rmw_count_subscribers(
        node: *const rmw_node_t, topic_name: *const c_char, count: *mut usize,
    ) -> rmw_ret_t;
    rmw_count_clients(
        node: *const rmw_node_t, service_name: *const c_char, count: *mut usize,
    ) -> rmw_ret_t;
    rmw_count_services(
        node: *const rmw_node_t, service_name: *const c_char, count: *mut usize,
    ) -> rmw_ret_t;
    rmw_get_gid_for_client(client: *const rmw_client_t, gid: *mut rmw_gid_t) -> rmw_ret_t;
    rmw_get_gid_for_publisher(publisher: *const rmw_publisher_t, gid: *mut rmw_gid_t) -> rmw_ret_t;
    rmw_compare_gids_equal(
        gid1: *const rmw_gid_t, gid2: *const rmw_gid_t, result: *mut bool,
    ) -> rmw_ret_t;
    rmw_service_response_publisher_get_actual_qos(
        service: *const rmw_service_t, qos: *mut rmw_qos_profile_t,
    ) -> rmw_ret_t;
    rmw_service_request_subscription_get_actual_qos(
        service: *const rmw_service_t, qos: *mut rmw_qos_profile_t,
    ) -> rmw_ret_t;
    rmw_service_server_is_available(
        node: *const rmw_node_t, client: *const rmw_client_t, is_available: *mut bool,
    ) -> rmw_ret_t;
    rmw_set_log_severity(severity: rmw_log_severity_t) -> rmw_ret_t;
    rmw_get_publishers_info_by_topic(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        topic_name: *const c_char,
        no_mangle: bool,
        publishers_info: *mut rmw_topic_endpoint_info_array_t,
    ) -> rmw_ret_t;
    rmw_get_subscriptions_info_by_topic(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        topic_name: *const c_char,
        no_mangle: bool,
        subscriptions_info: *mut rmw_topic_endpoint_info_array_t,
    ) -> rmw_ret_t;
    rmw_get_clients_info_by_service(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        service_name: *const c_char,
        no_mangle: bool,
        clients_info: *mut rmw_service_endpoint_info_array_t,
    ) -> rmw_ret_t;
    rmw_get_servers_info_by_service(
        node: *const rmw_node_t,
        allocator: *mut rcutils_allocator_t,
        service_name: *const c_char,
        no_mangle: bool,
        servers_info: *mut rmw_service_endpoint_info_array_t,
    ) -> rmw_ret_t;
    rmw_qos_profile_check_compatible(
        publisher_profile: rmw_qos_profile_t,
        subscription_profile: rmw_qos_profile_t,
        compatibility: *mut rmw_qos_compatibility_type_t,
        reason: *mut c_char,
        reason_size: usize,
    ) -> rmw_ret_t;
    rmw_publisher_get_network_flow_endpoints(
        publisher: *const rmw_publisher_t,
        allocator: *mut rcutils_allocator_t,
        network_flow_endpoint_array: *mut rmw_network_flow_endpoint_array_t,
    ) -> rmw_ret_t;
    rmw_subscription_get_network_flow_endpoints(
        subscription: *const rmw_subscription_t,
        allocator: *mut rcutils_allocator_t,
        network_flow_endpoint_array: *mut rmw_network_flow_endpoint_array_t,
    ) -> rmw_ret_t;
    rmw_client_request_publisher_get_actual_qos(
        client: *const rmw_client_t, qos: *mut rmw_qos_profile_t,
    ) -> rmw_ret_t;
    rmw_client_response_subscription_get_actual_qos(
        client: *const rmw_client_t, qos: *mut rmw_qos_profile_t,
    ) -> rmw_ret_t;
    rmw_subscription_set_on_new_message_callback(
        subscription: *mut rmw_subscription_t,
        callback: rmw_event_callback_t,
        user_data: *const c_void,
    ) -> rmw_ret_t;
    rmw_service_set_on_new_request_callback(
        service: *mut rmw_service_t, callback: rmw_event_callback_t, user_data: *const c_void,
    ) -> rmw_ret_t;
    rmw_client_set_on_new_response_callback(
        client: *mut rmw_client_t, callback: rmw_event_callback_t, user_data: *const c_void,
    ) -> rmw_ret_t;
    rmw_event_set_callback(
        event: *mut rmw_event_t, callback: rmw_event_callback_t, user_data: *const c_void,
    ) -> rmw_ret_t;
    rmw_feature_supported(feature: rmw_feature_t) -> bool;
    rmw_take_dynamic_message(
        subscription: *const rmw_subscription_t,
        dynamic_message: *mut rosidl_dynamic_typesupport_dynamic_data_t,
        taken: *mut bool,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    rmw_take_dynamic_message_with_info(
        subscription: *const rmw_subscription_t,
        dynamic_message: *mut rosidl_dynamic_typesupport_dynamic_data_t,
        taken: *mut bool,
        message_info: *mut rmw_message_info_t,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
    rmw_serialization_support_init(
        serialization_lib_name: *const c_char,
        allocator: *mut rcutils_allocator_t,
        serialization_support: *mut rosidl_dynamic_typesupport_serialization_support_t,
    ) -> rmw_ret_t;
}

// upstreamの prefetch_symbols から漏れているもの。最初に呼ばれたときに解決する。
forward! { on_demand;
    rmw_take_sequence(
        subscription: *const rmw_subscription_t,
        count: usize,
        message_sequence: *mut rmw_message_sequence_t,
        message_info_sequence: *mut rmw_message_info_sequence_t,
        taken: *mut usize,
        allocation: *mut rmw_subscription_allocation_t,
    ) -> rmw_ret_t;
}

static RMW_INIT: Symbol = Symbol::new(c"rmw_init");

/// 初期化後の呼び出しで名前の解決が走らないよう、前もって済ませておく。見つからないものがあっても、
/// エラー文を残して続ける。
pub unsafe fn prefetch_symbols() {
    for symbol in prefetched::ALL {
        symbol.get();
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rmw_init(
    options: *const rmw_init_options_t,
    context: *mut rmw_context_t,
) -> rmw_ret_t {
    type Signature =
        unsafe extern "C-unwind" fn(*const rmw_init_options_t, *mut rmw_context_t) -> rmw_ret_t;
    // upstreamはこれを最後に解決するので、RMWを読み込めないと関数の数だけ読み込みを繰り返す。
    // 先に解決しても、残るエラー文は同じになる。
    let address = RMW_INIT.get();
    if address.is_null() {
        return RMW_RET_ERROR;
    }
    prefetch_symbols();
    // SAFETY: `forward!` と同じ。
    core::mem::transmute::<*mut c_void, Signature>(address)(options, context)
}

#[cfg(all(feature = "fault-injection", target_arch = "x86_64"))]
pub unsafe fn unload_library() {
    crate::library::unload_library(&[prefetched::ALL, on_demand::ALL, &[&RMW_INIT]]);
}
