/// 上流の `librcl_lifecycle.so` の依存先と同じ。
const LIBRARIES: &[&str] =
    &["rcl", "tracetools", "lifecycle_msgs__rosidl_generator_c", "rosidl_runtime_c", "rcutils"];

fn main() {
    println!("cargo::rustc-link-arg-cdylib=-Wl,-soname,librcl_lifecycle.so");
    // リンク時は公式の .so を使い、実行時にどちらの版が読まれるかは LD_LIBRARY_PATH で決まる。
    println!("cargo::rustc-link-search=native=/opt/ros/lyrical/lib");
    for library in LIBRARIES {
        println!("cargo::rustc-link-arg-cdylib=-l{library}");
    }
}
