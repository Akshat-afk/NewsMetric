fn main() {
    // The pages are part of the program, so a change in them needs a new build.
    println!("cargo:rerun-if-changed=../newsmetric/static");
    println!("cargo:rerun-if-changed=build.rs");
    // On a Mac, ONNX Runtime asks for the macOS version through a helper of Apple's compiler that Rust does not link by itself.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let found = std::process::Command::new("clang").arg("--print-resource-dir").output().expect("install Xcode's command line tools: xcode-select --install");
        println!("cargo:rustc-link-search={}/lib/darwin", String::from_utf8_lossy(&found.stdout).trim());
        println!("cargo:rustc-link-lib=clang_rt.osx");
    }
}
