fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        let win_res = format!("{}/assets/harper_win.res", manifest_dir);
        let study_res = format!("{}/assets/harper_study.res", manifest_dir);
        println!("cargo:rerun-if-changed=assets/harper_win.res");
        println!("cargo:rerun-if-changed=assets/harper_study.res");
        println!("cargo:rustc-link-arg-bin=StudyPop={}", win_res);
        println!("cargo:rustc-link-arg-bin=StudyPopVocab={}", study_res);
    }

    #[cfg(target_os = "macos")]
    if target_os == "macos" {
        println!("cargo:rerun-if-changed=src/macos_bridge.m");
        cc::Build::new()
            .file("src/macos_bridge.m")
            .flag("-fobjc-arc")
            .flag("-Wno-deprecated-declarations")
            .compile("studypop_macos_bridge");
        println!("cargo:rustc-link-lib=framework=Cocoa");
        println!("cargo:rustc-link-lib=framework=ApplicationServices");
        println!("cargo:rustc-link-lib=framework=Carbon");
    }
}
