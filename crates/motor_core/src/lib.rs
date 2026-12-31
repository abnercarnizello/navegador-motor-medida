//! Motor de navegador enxuto em Rust para Windows 7 SP1.

pub mod css;
pub mod dom;
pub mod js;
pub mod layout;
pub mod pintura;
pub mod rede;

pub use js::AcaoHost;
pub use layout::{ArvoreLayout, MedidorSintetico, MedidorTexto, Retangulo};
pub use pintura::{ComandoPintura, ImagemDecodificada};

use crate::css::{FolhaEstilos, UA_CSS};
use crate::dom::{Documento, NoId};
use crate::js::MotorJs;
use crate::rede::ClienteRede;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::Instant;

pub struct Pagina {
    pub js: MotorJs,
    pub layout: ArvoreLayout,
    pub imagens: HashMap<String, ImagemDecodificada>,
    pub scroll_y: f32,
    pub scroll_x: f32,
    pub vp_w: f32,
    pub vp_h: f32,
    pub pasta_perfil: Option<PathBuf>,
    pub pasta_downloads: Option<PathBuf>,
}

fn carregar_local_storage(perfil: Option<&PathBuf>) -> BTreeMap<String, String> {
    let Some(p) = perfil else { return BTreeMap::new() };
    std::fs::read(p.join("Default/LocalStorage.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn salvar_local_storage(perfil: Option<&PathBuf>, dados: &BTreeMap<String, String>) {
    let Some(p) = perfil else { return };
    if dados.is_empty() {
        return;
    }
    let arq = p.join("Default/LocalStorage.json");
    if let Some(pai) = arq.parent() {
        let _ = std::fs::create_dir_all(pai);
    }
    if let Ok(json) = serde_json::to_string(dados) {
        let _ = std::fs::write(arq, json);
    }
}

impl Pagina {
    pub fn carregar(
        url_inicial: &str,
        vp_w: f32,
        vp_h: f32,
        pasta_perfil: Option<PathBuf>,
        pasta_downloads: Option<PathBuf>,
    ) -> Result<Self, String> {
        let rede = ClienteRede::novo(pasta_perfil.as_deref());
        let local_storage = carregar_local_storage(pasta_perfil.as_ref());
        Self::carregar_com_sessao(
            url_inicial,
            vp_w,
            vp_h,
            rede,
            local_storage,
            BTreeMap::new(),
            pasta_perfil,
            pasta_downloads,
        )
    }

    pub fn navegar(&mut self, url: &str) -> Result<(), String> {
        let (rede, local_storage, session_storage) = {
            let b = self.js.estado.borrow();
            (b.rede.clone(), b.local_storage.clone(), b.session_storage.clone())
        };
        salvar_local_storage(self.pasta_perfil.as_ref(), &local_storage);
        let nova = Self::carregar_com_sessao(
            url,
            self.vp_w,
            self.vp_h,
            rede,
            local_storage,
            session_storage,
            self.pasta_perfil.clone(),
            self.pasta_downloads.clone(),
        )?;
        *self = nova;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn carregar_com_sessao(
        url_inicial: &str,
        vp_w: f32,
        vp_h: f32,
        mut rede: ClienteRede,
        local_storage: BTreeMap<String, String>,
        session_storage: BTreeMap<String, String>,
        pasta_perfil: Option<PathBuf>,
        pasta_downloads: Option<PathBuf>,
    ) -> Result<Self, String> {
        let resp = rede.buscar(url_inicial)?;
        let url_final = resp.url_final.clone();
        let html = resp.texto();
        let doc = Documento::parse_html(&html);

        // Coleta CSS (<style> e <link rel="stylesheet">) na ordem do documento
        let mut folhas = FolhaEstilos::nova();
        folhas.adicionar_css(UA_CSS, true, vp_w, vp_h);

        let tags_estilo = doc.coletar_por_tag(NoId(0), "style", false);
        let tags_link = doc.coletar_por_tag(NoId(0), "link", false);
        let mut scripts_info: Vec<(Option<String>, String)> = Vec::new();
        for sid in doc.coletar_por_tag(NoId(0), "script", false) {
            let src = doc.nos[sid.0]
                .elem()
                .and_then(|e| e.obter_attr("src"))
                .map(|s| s.to_string());
            let tipo = doc.nos[sid.0]
                .elem()
                .and_then(|e| e.obter_attr("type"))
                .unwrap_or("")
                .to_ascii_lowercase();
            if !tipo.is_empty()
                && !tipo.contains("javascript")
                && tipo != "module"
            {
                continue;
            }
            let codigo = doc.text_content(sid);
            scripts_info.push((src, codigo));
        }

        // Folhas externas
        for lid in tags_link {
            if let Some(el) = doc.nos[lid.0].elem() {
                let rel = el.obter_attr("rel").unwrap_or("").to_ascii_lowercase();
                if rel.contains("stylesheet") {
                    if let Some(href) = el.obter_attr("href") {
                        let u = rede.resolver_url(&url_final, href);
                        if let Ok(r) = rede.buscar(&u) {
                            folhas.adicionar_css(&r.texto(), false, vp_w, vp_h);
                        }
                    }
                }
            }
        }
        // Folhas inline
        for sid in tags_estilo {
            folhas.adicionar_css(&doc.text_content(sid), false, vp_w, vp_h);
        }

        // Scripts externos pré-carregados
        let mut scripts_prontos = Vec::with_capacity(scripts_info.len());
        for (src_opt, inline) in scripts_info {
            if let Some(src) = src_opt {
                let u = rede.resolver_url(&url_final, &src);
                if let Ok(r) = rede.buscar(&u) {
                    scripts_prontos.push(r.texto());
                }
            } else if !inline.trim().is_empty() {
                scripts_prontos.push(inline);
            }
        }

        // Decodifica <img> locais/remotas
        let mut imagens = HashMap::new();
        for img_id in doc.coletar_por_tag(NoId(0), "img", false) {
            if let Some(src) = doc.nos[img_id.0].elem().and_then(|e| e.obter_attr("src")) {
                if !src.is_empty() && !imagens.contains_key(src) {
                    let u = rede.resolver_url(&url_final, src);
                    if let Ok(r) = rede.buscar(&u) {
                        if let Some(dec) = pintura::decodificar_imagem(&r.corpo) {
                            imagens.insert(src.to_string(), dec);
                        }
                    }
                }
            }
        }

        let titulo_inicial = doc.titulo();
        let mut js = MotorJs::novo(url_final, doc, rede, folhas, vp_w, vp_h);
        {
            let mut b = js.estado.borrow_mut();
            b.local_storage = local_storage;
            b.session_storage = session_storage;
            if !titulo_inicial.is_empty() {
                b.acoes.push(AcaoHost::TituloMudou(titulo_inicial));
            }
        }

        // Executa scripts em ordem
        for codigo in scripts_prontos {
            js.executar_script(&codigo);
        }

        js.estado.borrow_mut().ready_state = "interactive".into();
        js.disparar_evento_document("domcontentloaded");
        js.disparar_evento_window("domcontentloaded");

        js.estado.borrow_mut().ready_state = "complete".into();
        js.disparar_evento_window("load");

        salvar_local_storage(pasta_perfil.as_ref(), &js.estado.borrow().local_storage);

        let mut pagina = Self {
            js,
            layout: ArvoreLayout::default(),
            imagens,
            scroll_y: 0.0,
            scroll_x: 0.0,
            vp_w,
            vp_h,
            pasta_perfil,
            pasta_downloads,
        };
        pagina.atualizar_layout_sintetico();
        Ok(pagina)
    }

    pub fn url(&self) -> String {
        self.js.estado.borrow().url_atual.clone()
    }

    pub fn titulo(&self) -> String {
        self.js.estado.borrow().doc.titulo()
    }

    pub fn drenar_acoes(&mut self) -> Vec<AcaoHost> {
        let mut b = self.js.estado.borrow_mut();
        std::mem::take(&mut b.acoes)
    }

    pub fn proximo_prazo_timer(&self) -> Option<Instant> {
        self.js.estado.borrow().proximo_prazo_timer()
    }

    pub fn atualizar_layout<M: MedidorTexto>(&mut self, medidor: &mut M) {
        let (vp_w, vp_h) = (self.vp_w, self.vp_h);
        let arvore = {
            let mut b = self.js.estado.borrow_mut();
            b.vp_w = vp_w;
            b.vp_h = vp_h;
            let estilos = b.folhas.computar_arvore(&b.doc, vp_w, vp_h);
            let arv = layout::calcular_layout(&b.doc, &estilos, medidor, vp_w, vp_h);
            b.doc.sujo_estilo = false;
            b.doc.sujo_layout = false;
            b.rects_cache.clear();
            for c in &arv.caixas {
                b.rects_cache.insert(c.no_id, (c.rect.x, c.rect.y, c.rect.w, c.rect.h));
            }
            arv
        };
        self.layout = arvore;
        let max_scroll = (self.layout.altura_documento - self.vp_h).max(0.0);
        if self.scroll_y > max_scroll {
            self.scroll_y = max_scroll;
        }
    }

    pub fn atualizar_layout_sintetico(&mut self) {
        let mut m = MedidorSintetico;
        self.atualizar_layout(&mut m);
    }

    pub fn precisa_layout(&self) -> bool {
        let b = self.js.estado.borrow();
        b.doc.sujo_estilo || b.doc.sujo_layout
    }

    pub fn redimensionar(&mut self, w: f32, h: f32) {
        if (self.vp_w - w).abs() > 0.5 || (self.vp_h - h).abs() > 0.5 {
            self.vp_w = w.max(1.0);
            self.vp_h = h.max(1.0);
            self.js.estado.borrow_mut().doc.marcar_sujo(true);
        }
    }

    pub fn rolar(&mut self, delta_y: f32) {
        let max_s = (self.layout.altura_documento - self.vp_h).max(0.0);
        self.scroll_y = (self.scroll_y + delta_y).clamp(0.0, max_s);
    }

    pub fn mover_mouse(&mut self, x: f32, y: f32) -> bool {
        let hit = {
            let b = self.js.estado.borrow();
            self.layout.hit_test(&b.doc, x, y, self.scroll_y)
        };
        let mut b = self.js.estado.borrow_mut();
        if b.doc.hover != hit {
            b.doc.hover = hit;
            true
        } else {
            false
        }
    }

    pub fn clique_esquerdo(&mut self, x: f32, y: f32) {
        let aberto_opt = self.js.estado.borrow().doc.select_aberto;
        if let Some(sel_id) = aberto_opt {
            let idx_opt = {
                let b = self.js.estado.borrow();
                self.layout.indice_opcao_dropdown(&b.doc, sel_id, x, y, self.scroll_y)
            };
            self.js.estado.borrow_mut().doc.select_aberto = None;
            if let Some(idx) = idx_opt {
                self.js.estado.borrow_mut().doc.set_select_selected_index(sel_id, idx);
                self.js.disparar_change(sel_id);
                return;
            }
        }

        let hit = {
            let b = self.js.estado.borrow();
            self.layout.hit_test(&b.doc, x, y, self.scroll_y)
        };
        let Some(alvo_bruto) = hit else {
            self.js.estado.borrow_mut().doc.foco = None;
            return;
        };
        // Sobe para o elemento mais próximo se atingiu um nó de texto
        let alvo = {
            let b = self.js.estado.borrow();
            if b.doc.nos[alvo_bruto.0].elem().is_some() {
                alvo_bruto
            } else {
                b.doc.nos[alvo_bruto.0].pai.unwrap_or(alvo_bruto)
            }
        };
        let tag = {
            let mut b = self.js.estado.borrow_mut();
            b.doc.foco = Some(alvo);
            b.doc.nos[alvo.0].tag().unwrap_or("").to_string()
        };
        if tag == "select" {
            self.js.estado.borrow_mut().doc.select_aberto = Some(alvo);
            return;
        }
        self.js.disparar_clique(alvo);
    }

    pub fn tecla_pressionada(&mut self, key: &str, ctrl: bool, shift: bool, alt: bool) {
        let foco = self
            .js
            .estado
            .borrow()
            .doc
            .foco
            .or_else(|| self.js.estado.borrow().doc.body())
            .unwrap_or(NoId(0));
        let ok = self.js.disparar_tecla(foco, "keydown", key, ctrl, shift, alt);
        if !ok {
            return;
        }
        if key == "Backspace" {
            let mudou = {
                let mut b = self.js.estado.borrow_mut();
                if matches!(b.doc.nos[foco.0].tag(), Some("input" | "textarea")) {
                    let mut v = b.doc.valor_controle(foco);
                    v.pop();
                    b.doc.set_valor_controle(foco, v);
                    true
                } else {
                    false
                }
            };
            if mudou {
                self.js.disparar_input(foco);
            }
        } else if key == "Enter" {
            let form_opt = {
                let b = self.js.estado.borrow();
                if b.doc.nos[foco.0].tag() == Some("input") {
                    b.doc.ancestrais(foco).into_iter().find(|a| b.doc.nos[a.0].tag() == Some("form"))
                } else {
                    None
                }
            };
            if let Some(fid) = form_opt {
                js::submeter_form(&self.js.estado, fid, &mut self.js.ctx);
            }
        }
    }

    pub fn inserir_caractere(&mut self, ch: char) {
        if ch.is_control() {
            return;
        }
        let foco_opt = self.js.estado.borrow().doc.foco;
        let Some(foco) = foco_opt else { return };
        let eh_texto = {
            let mut b = self.js.estado.borrow_mut();
            let tag = b.doc.nos[foco.0].tag().unwrap_or("");
            let input_t = b.doc.nos[foco.0].elem().map(|e| e.input_type().to_ascii_lowercase()).unwrap_or_default();
            if tag == "textarea" || (tag == "input" && !matches!(input_t.as_str(), "button" | "submit" | "reset" | "checkbox" | "radio" | "hidden")) {
                let mut v = b.doc.valor_controle(foco);
                v.push(ch);
                b.doc.set_valor_controle(foco, v);
                true
            } else {
                false
            }
        };
        if eh_texto {
            self.js.disparar_input(foco);
        }
    }

    pub fn executar_timers(&mut self) -> bool {
        self.js.disparar_timers_vencidos()
    }

    pub fn display_list(&self) -> Vec<ComandoPintura> {
        let b = self.js.estado.borrow();
        pintura::gerar_display_list(&b.doc, &self.layout, self.scroll_y, self.scroll_x, &self.imagens)
    }

    pub fn definir_valor_e_disparar_input(&mut self, id_elem: &str, valor: &str) {
        let nid = self.js.estado.borrow().doc.get_element_by_id(id_elem);
        if let Some(id) = nid {
            self.js.estado.borrow_mut().doc.set_valor_controle(id, valor.to_string());
            self.js.disparar_input(id);
        }
    }
}
