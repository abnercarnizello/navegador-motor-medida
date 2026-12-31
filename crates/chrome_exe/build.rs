fn main() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if os == "windows" {
        if env == "msvc" {
            println!("cargo:rustc-link-arg-bins=/SUBSYSTEM:WINDOWS,6.01");
            println!("cargo:rustc-link-arg-bins=/ENTRY:mainCRTStartup");
            println!("cargo:rustc-link-arg-bins=/DYNAMICBASE");
            println!("cargo:rustc-link-arg-bins=/NXCOMPAT");
        } else if env == "gnu" {
            println!("cargo:rustc-link-arg-bins=-Wl,--subsystem,windows:6.1,--major-os-version,6,--minor-os-version,1,--dynamicbase,--nxcompat");
        }
    }
}
