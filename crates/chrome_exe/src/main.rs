#![cfg_attr(windows, windows_subsystem = "windows")]

//! Carregador fino (`chrome.exe`): carrega `chrome_elf.dll` e `chrome.dll` da própria pasta
//! e transfere a execução para `MotorExecutar()`.

#[cfg(windows)]
fn executar() -> i32 {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetProcAddress, LoadLibraryW};

    unsafe {
        let mut buf = vec![0u16; 4096];
        let len = GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) as usize;
        let exe_path = PathBuf::from(OsString::from_wide(&buf[..len]));
        let pasta = exe_path.parent().unwrap_or_else(|| std::path::Path::new("."));

        let elf_path: Vec<u16> = pasta
            .join("chrome_elf.dll")
            .to_string_lossy()
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let h_elf = LoadLibraryW(elf_path.as_ptr());
        if !h_elf.is_null() {
            if let Some(f) = GetProcAddress(h_elf, b"ElfVersaoMotor\0".as_ptr()) {
                let versao_fn: extern "system" fn() -> u32 = std::mem::transmute(f);
                let _ = versao_fn();
            }
        }

        let dll_path: Vec<u16> = pasta
            .join("chrome.dll")
            .to_string_lossy()
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let h_dll = LoadLibraryW(dll_path.as_ptr());
        if h_dll.is_null() {
            return 2;
        }
        let Some(entry) = GetProcAddress(h_dll, b"MotorExecutar\0".as_ptr()) else {
            return 3;
        };
        let motor_executar: extern "system" fn() -> i32 = std::mem::transmute(entry);
        motor_executar()
    }
}

fn main() {
    #[cfg(windows)]
    {
        let codigo = executar();
        std::process::exit(codigo);
    }
    #[cfg(not(windows))]
    {
        eprintln!("chrome.exe é o carregador Win32; compile para x86_64-win7-windows-msvc ou x86_64-win7-windows-gnu.");
    }
}
