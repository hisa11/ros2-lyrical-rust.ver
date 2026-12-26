fn main() {
    println!("cargo::rustc-link-arg-cdylib=-Wl,-soname,librcutils.so");
}
