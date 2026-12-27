fn main() {
    println!("cargo::rustc-link-arg-cdylib=-Wl,-soname,librmw.so");
    println!("cargo::rustc-link-search=native=/opt/ros/lyrical/lib");
    println!("cargo::rustc-link-lib=dylib=rcutils");
}
