//! 環境変数 `PORT_ONLY="names types"` で、コンパイルするモジュールを絞れる
//! （`tools/hybrid.sh` が残りをCで補う）。

const MODULES: &[&str] = &[
    "action_client",
    "action_server",
    "goal_handle",
    "goal_state_machine",
    "graph",
    "names",
    "types",
];

/// 上流の `librcl_action.so` の依存先と同じ。
const LIBRARIES: &[&str] = &["rcl", "rmw", "rosidl_runtime_c", "rcutils"];

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=PORT_ONLY");
    let only = std::env::var("PORT_ONLY").ok();
    for module in MODULES {
        println!("cargo::rustc-check-cfg=cfg(port_{module})");
        if only.as_ref().is_none_or(|only| only.split(' ').any(|name| name == *module)) {
            println!("cargo::rustc-cfg=port_{module}");
        }
    }
    println!("cargo::rustc-link-arg-cdylib=-Wl,-soname,librcl_action.so");
    println!("cargo::rustc-link-search=native=/opt/ros/lyrical/lib");
    for library in LIBRARIES {
        println!("cargo::rustc-link-arg-cdylib=-l{library}");
    }
}
