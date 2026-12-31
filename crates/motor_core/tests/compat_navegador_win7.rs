//! Testes de compatibilidade com páginas reais de navegador-win7 (agenda.html, Gerador_teste.html)
//! e com um sistema web HTTP local (formulários POST, Set-Cookie, fetch com cookies, Flex/Grid, localStorage).

use motor_core::{AcaoHost, Pagina};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::thread;
use std::time::Duration;
use url::Url;

fn caminho_ou_fallback(caminho: &str, embutido: &str) -> String {
    let p = Path::new(caminho);
    let rel_nav = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../nav")
        .join(caminho.trim_start_matches("/tmp/nav-win7-ref/"));
    for cand in [rel_nav.as_path(), p] {
        if let Ok(abs) = std::fs::canonicalize(cand) {
            if let Ok(u) = Url::from_file_path(&abs) {
                return u.to_string();
            }
        }
    }
    let tmp = std::env::temp_dir().join(format!(
        "motor_rust_test_{}_{}",
        std::process::id(),
        p.file_name().unwrap().to_string_lossy()
    ));
    std::fs::write(&tmp, embutido).unwrap();
    Url::from_file_path(&tmp).unwrap().to_string()
}

#[test]
fn agenda_html_carrega_600_linhas_e_filtra() {
    let url = caminho_ou_fallback(
        "/tmp/nav-win7-ref/bench/agenda.html",
        r#"<!doctype html><meta charset=utf-8><title>Agenda carregando</title>
        <input id="busca"><span id="total"></span><table><tbody id="linhas"></tbody></table>
        <script>
        const agenda = Array.from({length: 600}, (_, i) => ({nome: `Pessoa Fictícia ${String(i+1).padStart(3,"0")}`}));
        const linhas = document.getElementById("linhas");
        function desenhar(f="") {
          const frag = document.createDocumentFragment();
          const vis = agenda.filter(a => a.nome.toLowerCase().includes(f));
          for (const a of vis) { const tr = document.createElement("tr"); tr.insertCell().append(a.nome); frag.append(tr); }
          linhas.replaceChildren(frag);
          document.getElementById("total").textContent = `${vis.length} horários`;
        }
        document.getElementById("busca").addEventListener("input", e => desenhar(e.target.value.toLowerCase()));
        desenhar();
        addEventListener("load", () => setTimeout(() => { document.title = "Agenda pronta"; }, 0));
        </script>"#,
    );

    let inicio = std::time::Instant::now();
    let mut pag = Pagina::carregar(&url, 1024.0, 710.0, None, None).expect("agenda deve carregar");
    let dur = inicio.elapsed();
    assert!(dur < Duration::from_secs(10), "agenda demorou muito: {dur:?}");

    // Dispara setTimeout(..., 0) agendado no evento load
    thread::sleep(Duration::from_millis(20));
    pag.executar_timers();
    assert_eq!(pag.titulo(), "Agenda pronta");

    // Verifica 600 linhas na tbody e texto #total
    let (qtd_linhas, total_txt) = {
        let b = pag.js.estado.borrow();
        let linhas_id = b.doc.get_element_by_id("linhas").expect("#linhas deve existir");
        let total_id = b.doc.get_element_by_id("total").expect("#total deve existir");
        (b.doc.nos[linhas_id.0].filhos.len(), b.doc.text_content(total_id))
    };
    assert_eq!(qtd_linhas, 600, "esperava 600 linhas na agenda");
    assert_eq!(total_txt, "600 horários");

    // Filtra via evento input
    pag.definir_valor_e_disparar_input("busca", "001");
    let total_filtrado = {
        let b = pag.js.estado.borrow();
        let total_id = b.doc.get_element_by_id("total").unwrap();
        b.doc.text_content(total_id)
    };
    assert_eq!(total_filtrado, "1 horários");
}

#[test]
fn gerador_teste_cliques_clipboard_e_download_rtf() {
    let url = caminho_ou_fallback(
        "/tmp/nav-win7-ref/testes/Gerador_teste.html",
        r#"<!doctype html><meta charset=utf-8><title>Laudo sintético</title>
        <style>body { font: 14px/1.5 "Segoe UI", sans-serif; margin: 16px; }</style>
        <button id="copiar">Copiar laudo (Ctrl+Enter)</button>
        <button id="micromed">Copiar p/ Micromed (Ctrl+Shift+Enter)</button>
        <script>
        const HTML = '<div>TÍTULO DE TESTE</div><div>CONCLUSÃO: Frase com acentuação, 0,56 mg/kg</div>';
        const TEXTO = 'TÍTULO DE TESTE\r\n\r\nCONCLUSÃO:\r\nFrase com acentuação, 0,56 mg/kg';
        const RTF = "{\\rtf1\\ansi T\\'cdTULO MICROMED}";
        async function copiar() {
          await navigator.clipboard.write([new ClipboardItem({
            "text/html": new Blob([HTML], { type: "text/html" }),
            "text/plain": new Blob([TEXTO], { type: "text/plain" })
          })]);
          document.title = "Copiado pela API";
        }
        function micromed() {
          const url = URL.createObjectURL(new Blob([RTF], { type: "application/rtf" }));
          const a = document.createElement("a");
          a.href = url; a.download = "LaudoMicromed_123.rtf"; a.click();
          document.title = "Baixado";
        }
        document.getElementById("copiar").onclick = copiar;
        document.getElementById("micromed").onclick = micromed;
        </script>"#,
    );

    let mut pag = Pagina::carregar(&url, 1024.0, 710.0, None, None).expect("gerador deve carregar");
    assert_eq!(pag.titulo(), "Laudo sintético");

    // Verifica que as coordenadas usadas por fumaca.ps1 atingem #copiar e #micromed
    let (r_copiar, r_micro) = {
        let b = pag.js.estado.borrow();
        let id_c = b.doc.get_element_by_id("copiar").unwrap();
        let id_m = b.doc.get_element_by_id("micromed").unwrap();
        (pag.layout.rect_de(id_c).unwrap(), pag.layout.rect_de(id_m).unwrap())
    };
    assert!(r_copiar.contem(90.0, 27.0), "#copiar fora de (90,27): {r_copiar:?}");
    assert!(r_micro.contem(300.0, 27.0), "#micromed fora de (300,27): {r_micro:?}");

    // Clica em Copiar laudo
    let _ = pag.drenar_acoes();
    pag.clique_esquerdo(90.0, 27.0);
    let acoes_c = pag.drenar_acoes();
    let copiou = acoes_c.iter().find_map(|a| match a {
        AcaoHost::CopiarArea { html, texto } => Some((html.clone(), texto.clone())),
        _ => None,
    }).expect("esperava AcaoHost::CopiarArea");
    assert!(copiou.0.as_deref().unwrap_or("").contains("TÍTULO DE TESTE"));
    assert!(copiou.1.as_deref().unwrap_or("").contains("CONCLUSÃO"));
    assert_eq!(pag.titulo(), "Copiado pela API");

    // Clica em Copiar p/ Micromed
    pag.clique_esquerdo(300.0, 27.0);
    let acoes_m = pag.drenar_acoes();
    let baixou = acoes_m.iter().find_map(|a| match a {
        AcaoHost::BaixarArquivo { nome_sugerido, dados } => Some((nome_sugerido.clone(), dados.clone())),
        _ => None,
    }).expect("esperava AcaoHost::BaixarArquivo");
    assert!(baixou.0.starts_with("LaudoMicromed_") && baixou.0.ends_with(".rtf"));
    assert!(String::from_utf8_lossy(&baixou.1).contains("MICROMED"));
    assert_eq!(pag.titulo(), "Baixado");
}

#[test]
fn servidor_http_login_cookie_fetch_flex_grid_localstorage() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let porta = listener.local_addr().unwrap().port();
    let srv = thread::spawn(move || {
        for _ in 0..5 {
            let Ok((mut stream, _)) = listener.accept() else { break };
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let primeira = req.lines().next().unwrap_or("");
            let tem_cookie = req.to_ascii_lowercase().contains("cookie:") && req.contains("sess=abc123");

            let resp = if primeira.starts_with("GET /login ") {
                let body = r#"<!doctype html><meta charset=utf-8><title>Login</title>
                <form method="POST" action="/entrar">
                  <input name="user" value="dra">
                  <button type="submit" id="btn">Entrar</button>
                </form>"#;
                format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
            } else if primeira.starts_with("POST /entrar ") {
                "HTTP/1.1 302 Found\r\nSet-Cookie: sess=abc123; Path=/; HttpOnly\r\nLocation: /app\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
            } else if primeira.starts_with("GET /app ") && tem_cookie {
                let body = r#"<!doctype html><meta charset=utf-8><title>Clínica</title>
                <style>
                  .barra { display: flex; gap: 10px; }
                  .grade { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
                </style>
                <div class="barra" id="flex"><div id="a">A</div><div id="b">B</div></div>
                <div class="grade" id="grid"><div id="g1">G1</div><div id="g2">G2</div></div>
                <div id="api">pendente</div>
                <script>
                  localStorage.setItem("clinica", "ok");
                  fetch("/api/dados").then(r => r.json()).then(d => {
                    document.getElementById("api").textContent = d.status + ":" + localStorage.getItem("clinica");
                  });
                </script>"#;
                format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
            } else if primeira.starts_with("GET /api/dados ") && tem_cookie {
                let body = r#"{"status":"autenticado"}"#;
                format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
            } else {
                "HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
            };
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    let base = format!("http://127.0.0.1:{porta}");
    let tmp_perfil = std::env::temp_dir().join(format!("motor_rust_perfil_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_perfil);

    let mut pag = Pagina::carregar(&format!("{base}/login"), 800.0, 600.0, Some(tmp_perfil.clone()), None).unwrap();
    assert_eq!(pag.titulo(), "Login");

    let btn_rect = {
        let b = pag.js.estado.borrow();
        pag.layout.rect_de(b.doc.get_element_by_id("btn").unwrap()).unwrap()
    };
    pag.clique_esquerdo(btn_rect.x + 5.0, btn_rect.y + 5.0);
    let nav_url = pag.drenar_acoes().into_iter().find_map(|a| match a {
        AcaoHost::Navegar(u) => Some(u),
        _ => None,
    }).expect("POST deve redirecionar para /app");
    assert!(nav_url.ends_with("/app"), "url inesperada: {nav_url}");

    pag.navegar(&nav_url).unwrap();
    assert_eq!(pag.titulo(), "Clínica");
    let (api_txt, g1, g2) = {
        let b = pag.js.estado.borrow();
        let api_id = b.doc.get_element_by_id("api").unwrap();
        let g1_id = b.doc.get_element_by_id("g1").unwrap();
        let g2_id = b.doc.get_element_by_id("g2").unwrap();
        (
            b.doc.text_content(api_id),
            pag.layout.rect_de(g1_id).unwrap(),
            pag.layout.rect_de(g2_id).unwrap(),
        )
    };
    assert_eq!(api_txt, "autenticado:ok");
    assert!(g2.x > g1.x + 100.0, "CSS Grid 1fr 1fr deve colocar #g2 à direita de #g1: g1={g1:?}, g2={g2:?}");

    let _ = std::fs::remove_dir_all(&tmp_perfil);
    let _ = srv.join();
}
