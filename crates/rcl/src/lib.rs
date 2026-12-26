//! `librcl.so`
//!
//! 1モジュールが上流の `src/rcl/*.c` 1ファイルに対応する。モジュールどうしは Rust のパスではなく
//! `ros2_abi::rcl` / `ros2_abi::rcl_impl` のC宣言を通して呼ぶ。こうしておくと `tools/hybrid.sh` で
//! 任意のモジュールだけを上流のCに戻して、不具合がどのファイルにあるかを切り分けられる。
//! 同じ `.so` の中の呼び出しなので、LTOで直接の呼び出しになる。

/// モジュール間でだけ使うC関数を、動的シンボル表から外す（上流の `RCL_LOCAL` に相当）。
#[allow(unused_macros)]
macro_rules! hidden {
    ($($name:ident),+ $(,)?) => {
        core::arch::global_asm!($(concat!(".hidden ", stringify!($name))),+);
    };
}

#[cfg(port_arguments)]
mod arguments;
#[cfg(port_client)]
mod client;
#[cfg(port_common)]
mod common;
#[cfg(port_context)]
mod context;
#[cfg(port_discovery_options)]
mod discovery_options;
#[cfg(port_domain_id)]
mod domain_id;
#[cfg(port_dynamic_message_type_support)]
mod dynamic_message_type_support;
#[cfg(port_event)]
mod event;
#[cfg(port_event_callback)]
mod event_callback;
#[cfg(port_expand_topic_name)]
mod expand_topic_name;
#[cfg(port_graph)]
mod graph;
#[cfg(port_guard_condition)]
mod guard_condition;
#[cfg(port_init)]
mod init;
#[cfg(port_init_options)]
mod init_options;
#[cfg(port_lexer)]
mod lexer;
#[cfg(port_lexer_lookahead)]
mod lexer_lookahead;
#[cfg(port_log_level)]
mod log_level;
#[cfg(port_logging)]
mod logging;
#[cfg(port_logging_rosout)]
mod logging_rosout;
#[cfg(port_network_flow_endpoints)]
mod network_flow_endpoints;
#[cfg(port_node)]
mod node;
#[cfg(port_node_options)]
mod node_options;
#[cfg(port_node_resolve_name)]
mod node_resolve_name;
#[cfg(port_node_type_cache)]
mod node_type_cache;
#[cfg(port_publisher)]
mod publisher;
#[cfg(port_remap)]
mod remap;
#[cfg(port_rmw_implementation_identifier_check)]
mod rmw_implementation_identifier_check;
#[cfg(port_security)]
mod security;
#[cfg(port_service)]
mod service;
#[cfg(port_service_event_publisher)]
mod service_event_publisher;
#[cfg(port_subscription)]
mod subscription;
#[cfg(port_time)]
mod time;
#[cfg(port_timer)]
mod timer;
#[cfg(port_type_description_conversions)]
mod type_description_conversions;
#[cfg(port_type_hash)]
mod type_hash;
#[cfg(port_validate_enclave_name)]
mod validate_enclave_name;
#[cfg(port_validate_topic_name)]
mod validate_topic_name;
#[cfg(port_wait)]
mod wait;
