//! Biblioteca principal do motor em Rust (`chrome.dll`).
//! Exporta `MotorExecutar`, chamado por `chrome.exe`.

pub mod area_win;
pub mod cli;
pub mod coord;
#[cfg(windows)]
pub mod janela;

#[cfg(windows)]
#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(p: *const core::ffi::c_void);
}

#[cfg(windows)]
fn pasta_downloads_sistema() -> std::path::PathBuf {
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::ptr::null_mut;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DONT_VERIFY};

    unsafe {
        let mut p = null_mut();
        let hr = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DONT_VERIFY as u32, null_mut(), &mut p);
        if hr >= 0 && !p.is_null() {
            let n = (0..32_768).take_while(|&i| *p.add(i) != 0).count();
            let s = PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(p, n)));
            CoTaskMemFree(p.cast());
            return s;
        }
    }
    std::env::var_os("USERPROFILE")
        .map(|u| PathBuf::from(u).join("Downloads"))
        .unwrap_or_else(std::env::temp_dir)
}

#[no_mangle]
pub extern "system" fn MotorExecutar() -> i32 {
    #[cfg(windows)]
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let downloads = pasta_downloads_sistema();
        let local_app = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from);
        let opcoes = cli::parse_args(&args, downloads, local_app);
        janela::executar_loop_principal(opcoes)
    }
    #[cfg(not(windows))]
    {
        0
    }
}
