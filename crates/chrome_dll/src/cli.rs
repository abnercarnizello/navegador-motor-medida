//! Parsing de argumentos de linha de comando (compatível com flags de motores/supermium.txt)
//! e leitura de Default/Preferences gravado por Navegador.exe.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct OpcoesInicio {
    pub user_data_dir: PathBuf,
    pub url: String,
    pub downloads_dir: PathBuf,
}

pub fn parse_args(args: &[String], downloads_padrao: PathBuf, local_app_data: Option<PathBuf>) -> OpcoesInicio {
    let mut user_data_dir: Option<PathBuf> = None;
    let mut url: Option<String> = None;

    for a in args {
        let trim = a.trim();
        if let Some(v) = trim.strip_prefix("--user-data-dir=") {
            user_data_dir = Some(PathBuf::from(v.trim_matches('"')));
        } else if let Some(v) = trim.strip_prefix("--app=") {
            url = Some(v.trim_matches('"').to_string());
        } else if trim.starts_with("--") || trim.starts_with('-') {
            // Flags de otimização/sandbox do Chromium (ex.: motores/supermium.txt) são aceitas e ignoradas.
            continue;
        } else if !trim.is_empty() && url.is_none() {
            url = Some(trim.trim_matches('"').to_string());
        }
    }

    let perfil = user_data_dir.unwrap_or_else(|| {
        local_app_data
            .unwrap_or_else(std::env::temp_dir)
            .join("MotorRust")
            .join("User Data")
    });

    let downloads_dir = ler_download_dir(&perfil).unwrap_or(downloads_padrao);
    let url_final = url.unwrap_or_else(|| "about:blank".to_string());

    OpcoesInicio {
        user_data_dir: perfil,
        url: url_final,
        downloads_dir,
    }
}

pub fn ler_download_dir(perfil: &Path) -> Option<PathBuf> {
    let arq = perfil.join("Default").join("Preferences");
    let bytes = std::fs::read(arq).ok()?;
    let val: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let s = val.get("download")?.get("default_directory")?.as_str()?;
    if s.trim().is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_flags_supermium() {
        let args = vec![
            r#"--user-data-dir=C:\Nav Teste\perfil"#.into(),
            "--in-process-gpu".into(),
            "--disable-extensions".into(),
            "--app=http://127.0.0.1:8765/agenda.html".into(),
        ];
        let op = parse_args(&args, PathBuf::from(r"C:\Downloads"), None);
        assert_eq!(op.user_data_dir, PathBuf::from(r"C:\Nav Teste\perfil"));
        assert_eq!(op.url, "http://127.0.0.1:8765/agenda.html");
        assert_eq!(op.downloads_dir, PathBuf::from(r"C:\Downloads"));
    }
}
