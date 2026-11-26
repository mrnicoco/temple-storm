// Compiles the Metal shaders ahead of time (no first-use compile freezes at run time).
use std::process::Command;
fn main() {
    let out = std::env::var("OUT_DIR").unwrap();
    for name in ["scene"] {
        let src = format!("shaders/{name}.metal");
        println!("cargo:rerun-if-changed={src}");
        let air = format!("{out}/{name}.air");
        let lib = format!("{out}/{name}.metallib");
        let st = Command::new("xcrun").args(["-sdk", "macosx", "metal", "-O3", "-std=metal3.1", "-c", &src, "-o", &air]).status().expect("xcrun metal");
        assert!(st.success(), "Metal shader compilation failed: {src}");
        let st = Command::new("xcrun").args(["-sdk", "macosx", "metallib", &air, "-o", &lib]).status().expect("xcrun metallib");
        assert!(st.success(), "metallib failed");
    }
}
