fn main() {
    println!("cargo::rustc-link-arg-cdylib=-Wl,-soname,librmw_implementation.so");
    // rmw/*.h のエラー処理はrcutilsへのマクロなので、librmw.so には（upstreamと同じく）依存しない。
    println!("cargo::rustc-link-search=native=/opt/ros/lyrical/lib");
    println!("cargo::rustc-link-lib=dylib=rcutils");
}
