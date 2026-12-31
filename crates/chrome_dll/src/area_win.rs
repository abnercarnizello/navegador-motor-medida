//! Área de transferência Win32 (CF_HTML + CF_UNICODETEXT) e download atômico de arquivos.

use std::fs;
use std::path::{Path, PathBuf};

/// Formata um fragmento HTML segundo o protocolo CF_HTML (Version:0.9) com offsets exatos em bytes UTF-8.
pub fn formatar_cf_html(fragmento: &str) -> Vec<u8> {
    let prefixo_html = "<html><body><!--StartFragment-->";
    let sufixo_html = "<!--EndFragment--></body></html>";
    let html_completo = format!("{prefixo_html}{fragmento}{sufixo_html}");

    // Cabeçalho com 10 dígitos por offset para manter o tamanho fixo.
    let header_exemplo = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n";
    let start_html = header_exemplo.len();
    let start_frag = start_html + prefixo_html.len();
    let end_frag = start_frag + fragmento.len();
    let end_html = start_html + html_completo.len();

    let header = format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_frag:010}\r\nEndFragment:{end_frag:010}\r\n"
    );
    let mut bytes = Vec::with_capacity(header.len() + html_completo.len() + 1);
    bytes.extend_from_slice(header.as_bytes());
    bytes.extend_from_slice(html_completo.as_bytes());
    bytes.push(0);
    bytes
}

pub fn higienizar_nome_arquivo(nome: &str) -> String {
    let base = nome
        .rsplit(&['/', '\\'][..])
        .next()
        .unwrap_or("download.bin")
        .trim();
    let limpo: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    if limpo.is_empty() || limpo == "." || limpo == ".." {
        "download.bin".to_string()
    } else {
        limpo
    }
}

pub fn salvar_download_atomico(pasta: &Path, nome_sugerido: &str, dados: &[u8]) -> Result<PathBuf, String> {
    fs::create_dir_all(pasta).map_err(|e| format!("falha ao criar pasta de downloads: {e}"))?;
    let nome = higienizar_nome_arquivo(nome_sugerido);
    let destino = pasta.join(&nome);
    let temp = pasta.join(format!("{nome}.crdownload"));
    fs::write(&temp, dados).map_err(|e| format!("falha ao gravar arquivo temporário: {e}"))?;
    if destino.exists() {
        let _ = fs::remove_file(&destino);
    }
    fs::rename(&temp, &destino).map_err(|e| format!("falha ao finalizar download: {e}"))?;
    Ok(destino)
}

#[cfg(windows)]
pub fn copiar_para_clipboard(hwnd: windows_sys::Win32::Foundation::HWND, html: Option<&str>, texto: Option<&str>) {
    use std::ptr::copy_nonoverlapping;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

    unsafe fn por(fmt: u32, dados: &[u8]) -> bool {
        let h = GlobalAlloc(GMEM_MOVEABLE, dados.len());
        if h.is_null() {
            return false;
        }
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            GlobalFree(h);
            return false;
        }
        copy_nonoverlapping(dados.as_ptr(), p, dados.len());
        GlobalUnlock(h);
        if SetClipboardData(fmt, h).is_null() {
            GlobalFree(h);
            return false;
        }
        true
    }

    unsafe {
        // IMPORTANTE: passa sempre o HWND real da janela Chrome_WidgetWin_1 (nunca NULL),
        // para que GetClipboardOwner() aponte para este processo do motor.
        if OpenClipboard(hwnd) == 0 {
            return;
        }
        if EmptyClipboard() != 0 {
            if let Some(h) = html {
                let nome_fmt: Vec<u16> = "HTML Format".encode_utf16().chain(Some(0)).collect();
                let cf_html = RegisterClipboardFormatW(nome_fmt.as_ptr());
                if cf_html != 0 {
                    let bytes = formatar_cf_html(h);
                    por(cf_html, &bytes);
                }
            }
            if let Some(t) = texto {
                let utf16: Vec<u8> = t
                    .encode_utf16()
                    .chain(Some(0))
                    .flat_map(u16::to_le_bytes)
                    .collect();
                por(CF_UNICODETEXT as u32, &utf16);
            }
        }
        CloseClipboard();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_cf_html_exatos() {
        let frag = "<div>TÍTULO</div>";
        let raw = formatar_cf_html(frag);
        let s = std::str::from_utf8(&raw[..raw.len() - 1]).unwrap();
        let mut sh = 0usize;
        let mut eh = 0usize;
        let mut sf = 0usize;
        let mut ef = 0usize;
        for linha in s.lines() {
            if let Some(v) = linha.strip_prefix("StartHTML:") { sh = v.parse().unwrap(); }
            if let Some(v) = linha.strip_prefix("EndHTML:") { eh = v.parse().unwrap(); }
            if let Some(v) = linha.strip_prefix("StartFragment:") { sf = v.parse().unwrap(); }
            if let Some(v) = linha.strip_prefix("EndFragment:") { ef = v.parse().unwrap(); }
        }
        assert_eq!(&s[sf..ef], frag);
        assert!(s[sh..eh].starts_with("<html><body><!--StartFragment-->"));
        assert!(s[sh..eh].ends_with("<!--EndFragment--></body></html>"));
    }
}
