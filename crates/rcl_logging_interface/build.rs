fn main() {
    println!("cargo::rustc-link-arg-cdylib=-Wl,-soname,librcl_logging_interface.so");
    // リンク時は公式の .so を使い、実行時にどちらの版が読まれるかは LD_LIBRARY_PATH で決まる。
    println!("cargo::rustc-link-search=native=/opt/ros/lyrical/lib");
    println!("cargo::rustc-link-arg-cdylib=-lrcutils");
}
