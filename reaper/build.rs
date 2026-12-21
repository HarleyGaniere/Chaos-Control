fn main() {
    println!("cargo:rerun-if-changed=cpp/surface_bridge.cpp");
    cc::Build::new()
        .cpp(true)
        .file("cpp/surface_bridge.cpp")
        .warnings(true)
        .flag_if_supported("-Wno-unused-parameter")
        .compile("chaos_surface_bridge");
}
