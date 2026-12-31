//! Biblioteca auxiliar carregada pelo chrome.exe antes da chrome.dll.
//! Mantida sem dependências pós-Windows 7 SP1.

#[no_mangle]
pub extern "system" fn ElfVersaoMotor() -> u32 {
    1
}
