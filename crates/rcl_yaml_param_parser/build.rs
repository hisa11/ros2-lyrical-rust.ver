fn main() {
    println!("cargo::rustc-link-arg-cdylib=-Wl,-soname,librcl_yaml_param_parser.so");
    println!("cargo::rustc-link-search=native=/opt/ros/lyrical/lib");
    for lib in ["rmw", "rcutils", "yaml"] {
        println!("cargo::rustc-link-lib=dylib={lib}");
    }
}
