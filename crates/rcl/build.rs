//! `src/<上流のファイル名>.rs` があるものだけをコンパイルする。
//! 環境変数 `PORT_ONLY="lexer remap"` で絞れる（`tools/hybrid.sh` が残りをCで補う）。
use std::path::Path;

const MODULES: &[&str] = &[
    "arguments",
    "client",
    "common",
    "context",
    "discovery_options",
    "domain_id",
    "dynamic_message_type_support",
    "event",
    "event_callback",
    "expand_topic_name",
    "graph",
    "guard_condition",
    "init",
    "init_options",
    "lexer",
    "lexer_lookahead",
    "log_level",
    "logging",
    "logging_rosout",
    "network_flow_endpoints",
    "node",
    "node_options",
    "node_resolve_name",
    "node_type_cache",
    "publisher",
    "remap",
    "rmw_implementation_identifier_check",
    "security",
    "service",
    "service_event_publisher",
    "subscription",
    "time",
    "timer",
    "type_description_conversions",
    "type_hash",
    "validate_enclave_name",
    "validate_topic_name",
    "wait",
];

/// 上流の `librcl.so` の依存先と同じ。
const LIBRARIES: &[&str] = &[
    "rcl_yaml_param_parser",
    "rmw_implementation",
    "tracetools",
    "rcl_logging_implementation",
    "rcl_interfaces__rosidl_typesupport_c",
    "type_description_interfaces__rosidl_typesupport_c",
    "type_description_interfaces__rosidl_generator_c",
    "rmw",
    "rosidl_dynamic_typesupport",
    "rosidl_runtime_c",
    "yaml",
    "rcutils",
];

fn main() {
    println!("cargo::rerun-if-changed=src");
    println!("cargo::rerun-if-env-changed=PORT_ONLY");
    let only = std::env::var("PORT_ONLY").ok();
    for module in MODULES {
        println!("cargo::rustc-check-cfg=cfg(port_{module})");
        let selected = only
            .as_ref()
            .is_none_or(|only| only.split(' ').any(|name| name == *module));
        if selected && Path::new(&format!("src/{module}.rs")).exists() {
            println!("cargo::rustc-cfg=port_{module}");
        }
    }
    println!("cargo::rustc-link-arg-cdylib=-Wl,-soname,librcl.so");
    println!("cargo::rustc-link-search=native=/opt/ros/lyrical/lib");
    for library in LIBRARIES {
        println!("cargo::rustc-link-arg-cdylib=-l{library}");
    }
}
