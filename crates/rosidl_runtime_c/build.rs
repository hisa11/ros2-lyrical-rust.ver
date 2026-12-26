fn main() {
    println!("cargo::rustc-link-arg-cdylib=-Wl,-soname,librosidl_runtime_c.so");
    // リンク時は公式の .so を使い、実行時にどちらの版が読まれるかは LD_LIBRARY_PATH で決まる。
    println!("cargo::rustc-link-search=native=/opt/ros/lyrical/lib");
    println!("cargo::rustc-link-arg-cdylib=-lrcutils");
    println!("cargo::rustc-link-arg-cdylib=-lrosidl_buffer");
}
