//! Carregador HTTP/HTTPS (ureq 2.12 + rustls/ring + webpki-roots), file:///, data:, blob: e CookieJar.

use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use url::Url;

#[derive(Clone, Debug)]
pub struct RespostaRede {
    pub url_final: String,
    pub status: u16,
    pub content_type: String,
    pub headers: Vec<(String, String)>,
    pub corpo: Vec<u8>,
}

impl RespostaRede {
    pub fn texto(&self) -> String {
        decodificar_texto(&self.corpo, &self.content_type)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cookie {
    pub nome: String,
    pub valor: String,
    pub dominio: String,
    pub caminho: String,
    pub secure: bool,
    pub http_only: bool,
    pub expira_unix: Option<u64>,
    pub host_only: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CookieJar {
    pub cookies: Vec<Cookie>,
}

fn agora_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl CookieJar {
    pub fn carregar(caminho: &Path) -> Self {
        fs::read(caminho)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn salvar(&self, caminho: &Path) {
        let agora = agora_unix();
        let persistentes: Vec<&Cookie> = self
            .cookies
            .iter()
            .filter(|c| c.expira_unix.is_some_and(|e| e > agora))
            .collect();
        if let Some(pai) = caminho.parent() {
            let _ = fs::create_dir_all(pai);
        }
        if let Ok(json) = serde_json::to_string(&persistentes) {
            let _ = fs::write(caminho, json);
        }
    }

    pub fn limpar_expirados(&mut self) {
        let agora = agora_unix();
        self.cookies.retain(|c| c.expira_unix.is_none_or(|e| e > agora));
    }

    pub fn definir_set_cookie(&mut self, url: &Url, header: &str) {
        let Some(host) = url.host_str().map(|h| h.to_ascii_lowercase()) else {
            return;
        };
        let mut partes = header.split(';');
        let Some(par) = partes.next() else { return };
        let Some((nome, valor)) = par.split_once('=') else {
            return;
        };
        let nome = nome.trim().to_string();
        if nome.is_empty() {
            return;
        }
        let valor = valor.trim().to_string();
        let mut dominio = host.clone();
        let mut host_only = true;
        let mut caminho = caminho_padrao(url.path());
        let mut secure = false;
        let mut http_only = false;
        let mut expira_unix: Option<u64> = None;

        for attr in partes {
            let attr = attr.trim();
            if attr.is_empty() {
                continue;
            }
            if let Some((k, v)) = attr.split_once('=') {
                let kl = k.trim().to_ascii_lowercase();
                let vv = v.trim();
                match kl.as_str() {
                    "domain" => {
                        let d = vv.trim_start_matches('.').to_ascii_lowercase();
                        if !d.is_empty() && (host == d || host.ends_with(&format!(".{d}"))) {
                            dominio = d;
                            host_only = false;
                        }
                    }
                    "path" => {
                        if vv.starts_with('/') {
                            caminho = vv.to_string();
                        }
                    }
                    "max-age" => {
                        if let Ok(seg) = vv.parse::<i64>() {
                            if seg <= 0 {
                                expira_unix = Some(0);
                            } else {
                                expira_unix = Some(agora_unix().saturating_add(seg as u64));
                            }
                        }
                    }
                    _ => {}
                }
            } else {
                match attr.to_ascii_lowercase().as_str() {
                    "secure" => secure = true,
                    "httponly" => http_only = true,
                    _ => {}
                }
            }
        }

        self.cookies.retain(|c| {
            !(c.nome == nome && c.dominio == dominio && c.caminho == caminho)
        });
        if expira_unix == Some(0) {
            return;
        }
        self.cookies.push(Cookie {
            nome,
            valor,
            dominio,
            caminho,
            secure,
            http_only,
            expira_unix,
            host_only,
        });
    }

    pub fn cabecalho_para_url(&mut self, url: &Url, incluir_http_only: bool) -> String {
        self.limpar_expirados();
        let Some(host) = url.host_str().map(|h| h.to_ascii_lowercase()) else {
            return String::new();
        };
        let path = url.path();
        let is_https = url.scheme() == "https";
        let mut pares: Vec<String> = Vec::new();
        for c in &self.cookies {
            if c.secure && !is_https {
                continue;
            }
            if c.http_only && !incluir_http_only {
                continue;
            }
            let dom_ok = if c.host_only {
                host == c.dominio
            } else {
                host == c.dominio || host.ends_with(&format!(".{}", c.dominio))
            };
            if !dom_ok {
                continue;
            }
            let path_ok = path == c.caminho
                || (path.starts_with(&c.caminho)
                    && (c.caminho.ends_with('/')
                        || path.as_bytes().get(c.caminho.len()) == Some(&b'/')));
            if !path_ok {
                continue;
            }
            pares.push(format!("{}={}", c.nome, c.valor));
        }
        pares.join("; ")
    }
}

fn caminho_padrao(path: &str) -> String {
    if path.is_empty() || !path.starts_with('/') {
        return "/".to_string();
    }
    match path.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(i) => path[..i].to_string(),
    }
}

#[derive(Clone, Debug)]
pub struct DadoBlob {
    pub mime: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone)]
pub struct ClienteRede {
    agent: ureq::Agent,
    pub cookies: CookieJar,
    pub arquivo_cookies: Option<PathBuf>,
    pub blobs: HashMap<String, DadoBlob>,
    proximo_blob: u64,
}

impl Default for ClienteRede {
    fn default() -> Self {
        Self::novo(None)
    }
}

impl ClienteRede {
    pub fn novo(perfil: Option<&Path>) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(30))
            .timeout_write(Duration::from_secs(30))
            .redirects(0)
            .user_agent("Mozilla/5.0 (Windows NT 6.1; Win64; x64) MotorRust/0.1")
            .build();
        let arquivo_cookies = perfil.map(|p| p.join("Default/Cookies.json"));
        let cookies = arquivo_cookies
            .as_deref()
            .map(CookieJar::carregar)
            .unwrap_or_default();
        Self {
            agent,
            cookies,
            arquivo_cookies,
            blobs: HashMap::new(),
            proximo_blob: 1,
        }
    }

    pub fn registrar_blob(&mut self, mime: String, bytes: Vec<u8>) -> String {
        let id = self.proximo_blob;
        self.proximo_blob += 1;
        let url = format!("blob:null/{id}");
        self.blobs.insert(url.clone(), DadoBlob { mime, bytes });
        url
    }

    pub fn revogar_blob(&mut self, url: &str) {
        self.blobs.remove(url);
    }

    pub fn obter_blob(&self, url: &str) -> Option<&DadoBlob> {
        self.blobs.get(url)
    }

    pub fn salvar_cookies(&self) {
        if let Some(ref p) = self.arquivo_cookies {
            self.cookies.salvar(p);
        }
    }

    pub fn resolver_url(&self, base: &str, relativo: &str) -> String {
        let rel = relativo.trim();
        if rel.is_empty() {
            return base.to_string();
        }
        if let Ok(u) = Url::parse(rel) {
            return u.to_string();
        }
        if let Ok(b) = Url::parse(base) {
            if let Ok(j) = b.join(rel) {
                return j.to_string();
            }
        }
        // Fallback para caminho de arquivo local
        if Path::new(rel).exists() {
            if let Ok(u) = Url::from_file_path(rel) {
                return u.to_string();
            }
        }
        rel.to_string()
    }

    pub fn buscar(&mut self, url_str: &str) -> Result<RespostaRede, String> {
        self.requisicao("GET", url_str, &[], None)
    }

    pub fn requisicao(
        &mut self,
        metodo: &str,
        url_str: &str,
        headers: &[(String, String)],
        corpo: Option<&[u8]>,
    ) -> Result<RespostaRede, String> {
        let trim = url_str.trim();
        if trim.is_empty() || trim == "about:blank" {
            return Ok(RespostaRede {
                url_final: "about:blank".into(),
                status: 200,
                content_type: "text/html; charset=utf-8".into(),
                headers: Vec::new(),
                corpo: b"<!doctype html><html><head><title></title></head><body></body></html>".to_vec(),
            });
        }
        if trim.starts_with("blob:") {
            let blob = self
                .blobs
                .get(trim)
                .ok_or_else(|| format!("blob não encontrado: {trim}"))?;
            return Ok(RespostaRede {
                url_final: trim.to_string(),
                status: 200,
                content_type: blob.mime.clone(),
                headers: vec![("content-type".into(), blob.mime.clone())],
                corpo: blob.bytes.clone(),
            });
        }
        if trim.starts_with("data:") {
            return ler_data_url(trim);
        }
        if let Ok(u) = Url::parse(trim) {
            if u.scheme() == "file" {
                return ler_file_url(&u);
            }
            if matches!(u.scheme(), "http" | "https") {
                return self.requisicao_http(metodo, u, headers, corpo);
            }
        }
        let p = Path::new(trim);
        if p.exists() {
            let u = Url::from_file_path(p).map_err(|_| format!("caminho inválido: {trim}"))?;
            return ler_file_url(&u);
        }
        Err(format!("esquema de URL não suportado: {trim}"))
    }

    fn requisicao_http(
        &mut self,
        metodo: &str,
        mut url: Url,
        headers_req: &[(String, String)],
        mut corpo: Option<&[u8]>,
    ) -> Result<RespostaRede, String> {
        let mut metodo_atual = metodo.to_ascii_uppercase();
        for _ in 0..10 {
            let mut req = self.agent.request(&metodo_atual, url.as_str());
            let mut tem_cookie = false;
            for (k, v) in headers_req {
                if k.eq_ignore_ascii_case("cookie") {
                    tem_cookie = true;
                }
                req = req.set(k, v);
            }
            if !tem_cookie {
                let c = self.cookies.cabecalho_para_url(&url, true);
                if !c.is_empty() {
                    req = req.set("Cookie", &c);
                }
            }

            // Trata redirecionamentos manualmente para capturar Set-Cookie em cada salto.
            let resp_res = match corpo {
                Some(dados) if matches!(metodo_atual.as_str(), "POST" | "PUT" | "PATCH") => {
                    req.send_bytes(dados)
                }
                _ => req.call(),
            };

            let (status, resp) = match resp_res {
                Ok(r) => (r.status(), r),
                Err(ureq::Error::Status(code, r)) => (code, r),
                Err(e) => return Err(format!("erro HTTP em {url}: {e}")),
            };

            for sc in resp.all("Set-Cookie") {
                self.cookies.definir_set_cookie(&url, sc);
            }
            self.salvar_cookies();

            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                if let Some(loc) = resp.header("Location") {
                    if let Ok(prox) = url.join(loc) {
                        url = prox;
                        if matches!(status, 301 | 302 | 303) {
                            metodo_atual = "GET".to_string();
                            corpo = None;
                        }
                        continue;
                    }
                }
            }

            let mut headers_out = Vec::new();
            for nome in resp.headers_names() {
                for val in resp.all(&nome) {
                    headers_out.push((nome.to_ascii_lowercase(), val.to_string()));
                }
            }
            let content_type = resp
                .header("Content-Type")
                .unwrap_or("application/octet-stream")
                .to_string();
            let mut buf = Vec::new();
            use std::io::Read;
            let _ = resp.into_reader().take(32 * 1024 * 1024).read_to_end(&mut buf);
            return Ok(RespostaRede {
                url_final: url.to_string(),
                status,
                content_type,
                headers: headers_out,
                corpo: buf,
            });
        }
        Err(format!("muitos redirecionamentos em {url}"))
    }
}

fn ler_file_url(url: &Url) -> Result<RespostaRede, String> {
    let path = url
        .to_file_path()
        .map_err(|_| format!("URL file inválida: {url}"))?;
    let corpo = fs::read(&path).map_err(|e| format!("falha ao ler {}: {e}", path.display()))?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let content_type = match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        "rtf" => "application/rtf",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
    .to_string();
    Ok(RespostaRede {
        url_final: url.to_string(),
        status: 200,
        content_type,
        headers: Vec::new(),
        corpo,
    })
}

fn ler_data_url(s: &str) -> Result<RespostaRede, String> {
    let resto = s.strip_prefix("data:").ok_or("data URL inválida")?;
    let (meta, dados) = resto.split_once(',').ok_or("data URL sem vírgula")?;
    let eh_b64 = meta.ends_with(";base64");
    let mime = meta
        .strip_suffix(";base64")
        .unwrap_or(meta)
        .trim();
    let content_type = if mime.is_empty() {
        "text/plain;charset=US-ASCII".to_string()
    } else {
        mime.to_string()
    };
    let corpo = if eh_b64 {
        base64::engine::general_purpose::STANDARD
            .decode(dados.trim())
            .map_err(|e| format!("base64 inválido em data URL: {e}"))?
    } else {
        percent_decode(dados)
    };
    Ok(RespostaRede {
        url_final: s.to_string(),
        status: 200,
        content_type,
        headers: Vec::new(),
        corpo,
    })
}

fn percent_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex_val(b[i + 1]), hex_val(b[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

fn hex_val(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

pub fn decodificar_texto(bytes: &[u8], content_type: &str) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&bytes[3..]).into_owned();
    }
    let ct_lower = content_type.to_ascii_lowercase();
    if let Some(idx) = ct_lower.find("charset=") {
        let cs = ct_lower[idx + 8..]
            .split(&[';', ' ', '\t', '"', '\''][..])
            .find(|s| !s.is_empty())
            .unwrap_or("");
        if let Some(enc) = encoding_rs::Encoding::for_label(cs.as_bytes()) {
            let (t, _, _) = enc.decode(bytes);
            return t.into_owned();
        }
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    // Procura <meta charset="..."> no início do HTML
    let amostra_len = bytes.len().min(2048);
    let amostra = String::from_utf8_lossy(&bytes[..amostra_len]).to_ascii_lowercase();
    if let Some(idx) = amostra.find("charset=") {
        let cs = amostra[idx + 8..]
            .trim_start_matches(&['"', '\'', ' '][..])
            .split(&['"', '\'', ';', '>', ' ', '/'][..])
            .next()
            .unwrap_or("");
        if let Some(enc) = encoding_rs::Encoding::for_label(cs.as_bytes()) {
            let (t, _, _) = enc.decode(bytes);
            return t.into_owned();
        }
    }
    // Fallback Windows-1252 para laudos locais legados em ANSI
    let (t, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
    t.into_owned()
}
