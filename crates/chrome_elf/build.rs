fn main() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if os == "windows" {
        if env == "msvc" {
            println!("cargo:rustc-link-arg-cdylib=/SUBSYSTEM:WINDOWS,6.01");
            println!("cargo:rustc-link-arg-cdylib=/DYNAMICBASE");
            println!("cargo:rustc-link-arg-cdylib=/NXCOMPAT");
        } else if env == "gnu" {
            println!("cargo:rustc-link-arg-cdylib=-Wl,--major-subsystem-version,6,--minor-subsystem-version,1,--major-os-version,6,--minor-os-version,1,--dynamicbase,--nxcompat");
        }
    }
}
