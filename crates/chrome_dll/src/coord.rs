//! Coordenação de instância única por perfil (--user-data-dir) via CreateMutexW + HWND_MESSAGE + WM_COPYDATA.
//! Zero portas TCP/UDP escutando.

#[cfg(windows)]
use std::path::Path;

pub fn fnv1a_64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[cfg(windows)]
pub fn normalizar_chave_perfil(perfil: &Path) -> String {
    perfil.to_string_lossy().to_ascii_lowercase()
}

#[cfg(windows)]
pub fn nome_classe_coord(perfil: &Path) -> Vec<u16> {
    let h = fnv1a_64(&normalizar_chave_perfil(perfil));
    format!("MotorRustCoord_{h:016X}\0").encode_utf16().collect()
}

#[cfg(windows)]
pub fn nome_mutex_coord(perfil: &Path) -> Vec<u16> {
    let h = fnv1a_64(&normalizar_chave_perfil(perfil));
    format!("Local\\MotorRust_{h:016X}\0").encode_utf16().collect()
}

#[cfg(windows)]
pub const COPYDATA_ABRIR_URL: usize = 0x4D52_0001;

#[cfg(windows)]
pub fn tentar_encaminhar_url(perfil: &Path, url: &str) -> bool {
    use std::ptr::null_mut;
    use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, SendMessageTimeoutW, HWND_MESSAGE, SMTO_ABORTIFHUNG, WM_COPYDATA,
    };
    let classe = nome_classe_coord(perfil);
    unsafe {
        let alvo = FindWindowExW(HWND_MESSAGE, null_mut(), classe.as_ptr(), std::ptr::null());
        if alvo.is_null() {
            return false;
        }
        let bytes = url.as_bytes();
        let cds = COPYDATASTRUCT {
            dwData: COPYDATA_ABRIR_URL,
            cbData: bytes.len() as u32,
            lpData: bytes.as_ptr() as *mut _,
        };
        let mut res: usize = 0;
        let ok = SendMessageTimeoutW(
            alvo,
            WM_COPYDATA,
            0,
            &cds as *const COPYDATASTRUCT as isize,
            SMTO_ABORTIFHUNG,
            5000,
            &mut res,
        );
        ok != 0
    }
}

#[cfg(windows)]
pub fn adquirir_mutex(perfil: &Path) -> windows_sys::Win32::Foundation::HANDLE {
    use std::ptr::null;
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let nome = nome_mutex_coord(perfil);
    unsafe { CreateMutexW(null(), 0, nome.as_ptr()) }
}
