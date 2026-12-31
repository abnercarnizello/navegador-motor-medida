//! Layout híbrido: taffy (Block/Flexbox/Grid) + tabelas auto-colunas + fluxo inline/sticky + hit-testing.

use crate::css::{
    AlignItems, BorderCollapse, BoxSizing, Cor, Dimensao, Display, EstiloComputado, EstiloFonte,
    FlexDirection, FlexWrap, JustifyContent, Position, TextAlign, WhiteSpace,
};
use crate::dom::{Documento, NoId, TipoNo};
use std::collections::HashMap;
use taffy::prelude::*;

pub trait MedidorTexto {
    fn medir(&mut self, texto: &str, fonte: &EstiloFonte) -> (f32, f32);
}

pub struct MedidorSintetico;

impl MedidorTexto for MedidorSintetico {
    fn medir(&mut self, texto: &str, fonte: &EstiloFonte) -> (f32, f32) {
        let fs = fonte.tamanho_px();
        let fator = if fonte.familia == 2 { 0.60 } else if fonte.peso >= 600 { 0.54 } else { 0.50 };
        let w = texto.chars().count() as f32 * fs * fator;
        let h = (fs * 1.25).ceil();
        (w, h)
    }
}

pub struct CacheMedidor<'a, M: MedidorTexto> {
    pub inner: &'a mut M,
    cache: HashMap<(EstiloFonte, String), (f32, f32)>,
}

impl<'a, M: MedidorTexto> CacheMedidor<'a, M> {
    pub fn novo(inner: &'a mut M) -> Self {
        Self {
            inner,
            cache: HashMap::new(),
        }
    }

    pub fn medir(&mut self, texto: &str, fonte: &EstiloFonte) -> (f32, f32) {
        if texto.is_empty() {
            return (0.0, (fonte.tamanho_px() * 1.25).ceil());
        }
        let chave = (*fonte, texto.to_string());
        if let Some(&v) = self.cache.get(&chave) {
            return v;
        }
        let v = self.inner.medir(texto, fonte);
        if self.cache.len() < 16_384 {
            self.cache.insert(chave, v);
        }
        v
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Retangulo {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Retangulo {
    pub fn contem(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }

    pub fn intersecta_y(&self, y_min: f32, y_max: f32) -> bool {
        self.y + self.h >= y_min && self.y <= y_max
    }
}

#[derive(Clone, Debug)]
pub struct RunTexto {
    pub no_id: NoId,
    pub texto: String,
    pub rect: Retangulo,
    pub fonte: EstiloFonte,
    pub cor: Cor,
    pub bg: Cor,
    pub pad_x: f32,
    pub pad_y: f32,
}

#[derive(Clone, Debug)]
pub struct CaixaLayout {
    pub no_id: NoId,
    pub rect: Retangulo,
    pub padding: [f32; 4],
    pub border_width: [f32; 4],
    pub border_color: [Cor; 4],
    pub bg: Cor,
    pub cor: Cor,
    pub fonte: EstiloFonte,
    pub position: Position,
    pub sticky_top: Option<f32>,
    pub fixed_top: Option<f32>,
    pub fixed_left: Option<f32>,
    pub eh_inline_run_bg: bool,
    pub controle: Option<TipoControle>,
    pub runs: Vec<RunTexto>,
    pub filhos: Vec<usize>,
    pub z_index: i32,
    pub tag: String,
    pub opacity: f32,
    pub visibility_hidden: bool,
}

#[derive(Clone, Debug)]
pub enum TipoControle {
    Button { texto: String },
    InputText { texto: String, placeholder: String, password: bool },
    InputCheckbox { checked: bool },
    InputRadio { checked: bool },
    Select { texto: String },
    TextArea { texto: String },
    Img { src: String },
}

#[derive(Clone, Debug, Default)]
pub struct ArvoreLayout {
    pub caixas: Vec<CaixaLayout>,
    pub mapa_no: HashMap<NoId, usize>,
    pub altura_documento: f32,
    pub largura_documento: f32,
    pub vp_w: f32,
    pub vp_h: f32,
}

impl ArvoreLayout {
    pub fn rect_de(&self, id: NoId) -> Option<Retangulo> {
        self.mapa_no.get(&id).map(|&idx| self.caixas[idx].rect)
    }

    /// Retorna o deslocamento visual vertical de uma caixa considerando sticky/fixed.
    pub fn deslocamento_y(&self, c: &CaixaLayout, scroll_y: f32) -> f32 {
        match c.position {
            Position::Fixed => scroll_y + c.fixed_top.unwrap_or(c.rect.y) - c.rect.y,
            Position::Sticky => {
                if let Some(st) = c.sticky_top {
                    let alvo = scroll_y + st;
                    if alvo > c.rect.y {
                        return alvo - c.rect.y;
                    }
                }
                0.0
            }
            _ => 0.0,
        }
    }

    pub fn hit_test(&self, doc: &Documento, x_cli: f32, y_cli: f32, scroll_y: f32) -> Option<NoId> {
        // 1. Dropdown de <select> aberto tem prioridade absoluta
        if let Some(sel_id) = doc.select_aberto {
            if let Some(&idx) = self.mapa_no.get(&sel_id) {
                let r = self.caixas[idx].rect;
                let opcoes = doc.opcoes_select(sel_id);
                let item_h = 22.0f32;
                let y_drop = r.y - scroll_y + r.h;
                let h_drop = opcoes.len() as f32 * item_h;
                if x_cli >= r.x && x_cli <= r.x + r.w.max(120.0) && y_cli >= y_drop && y_cli <= y_drop + h_drop {
                    return Some(sel_id);
                }
            }
        }
        // 2. Camadas fixed/sticky primeiro
        for idx in (0..self.caixas.len()).rev() {
            let c = &self.caixas[idx];
            if matches!(c.position, Position::Fixed | Position::Sticky) && !c.visibility_hidden {
                let dy = self.deslocamento_y(c, scroll_y);
                let r = Retangulo {
                    x: c.rect.x,
                    y: c.rect.y + dy - scroll_y,
                    w: c.rect.w,
                    h: c.rect.h,
                };
                if r.contem(x_cli, y_cli) {
                    if let Some(hit) = self.hit_subarvore(idx, x_cli, y_cli - dy + scroll_y) {
                        return Some(hit);
                    }
                    return Some(c.no_id);
                }
            }
        }
        // 3. Fluxo normal rolado
        let y_doc = y_cli + scroll_y;
        self.hit_subarvore(0, x_cli, y_doc)
    }

    fn hit_subarvore(&self, idx: usize, x_doc: f32, y_doc: f32) -> Option<NoId> {
        let c = self.caixas.get(idx)?;
        if c.visibility_hidden {
            return None;
        }
        for &f in c.filhos.iter().rev() {
            if let Some(hit) = self.hit_subarvore(f, x_doc, y_doc) {
                return Some(hit);
            }
        }
        for run in c.runs.iter().rev() {
            if run.rect.contem(x_doc, y_doc) {
                return Some(run.no_id);
            }
        }
        if c.rect.contem(x_doc, y_doc) && c.tag != "#document" {
            return Some(c.no_id);
        }
        None
    }

    pub fn indice_opcao_dropdown(&self, doc: &Documento, sel_id: NoId, x_cli: f32, y_cli: f32, scroll_y: f32) -> Option<i32> {
        let &idx = self.mapa_no.get(&sel_id)?;
        let r = self.caixas[idx].rect;
        let opcoes = doc.opcoes_select(sel_id);
        if opcoes.is_empty() {
            return None;
        }
        let item_h = 22.0f32;
        let y_drop = r.y - scroll_y + r.h;
        let h_drop = opcoes.len() as f32 * item_h;
        if x_cli >= r.x && x_cli <= r.x + r.w.max(120.0) && y_cli >= y_drop && y_cli <= y_drop + h_drop {
            let i = ((y_cli - y_drop) / item_h).floor() as i32;
            if i >= 0 && (i as usize) < opcoes.len() {
                return Some(i);
            }
        }
        None
    }
}

pub fn calcular_layout<M: MedidorTexto>(
    doc: &Documento,
    estilos: &[EstiloComputado],
    medidor: &mut M,
    vp_w: f32,
    vp_h: f32,
) -> ArvoreLayout {
    let mut cm = CacheMedidor::novo(medidor);
    let mut arvore = ArvoreLayout {
        caixas: Vec::with_capacity(doc.nos.len().min(4096)),
        mapa_no: HashMap::new(),
        altura_documento: vp_h,
        largura_documento: vp_w,
        vp_w,
        vp_h,
    };
    let raiz = CaixaLayout {
        no_id: NoId(0),
        rect: Retangulo { x: 0.0, y: 0.0, w: vp_w, h: vp_h },
        padding: [0.0; 4],
        border_width: [0.0; 4],
        border_color: [Cor::TRANSPARENTE; 4],
        bg: Cor::BRANCO,
        cor: Cor::PRETO,
        fonte: EstiloFonte::nova("Segoe UI", 16.0, 400, false, false),
        position: Position::Static,
        sticky_top: None,
        fixed_top: None,
        fixed_left: None,
        eh_inline_run_bg: false,
        controle: None,
        runs: Vec::new(),
        filhos: Vec::new(),
        z_index: 0,
        tag: "#document".into(),
        opacity: 1.0,
        visibility_hidden: false,
    };
    arvore.caixas.push(raiz);

    let mut cur_y = 0.0f32;
    let mut max_w = vp_w;
    for &f in &doc.nos[0].filhos {
        if let Some((idx, h, w_usada)) = layout_bloco(doc, estilos, &mut cm, &mut arvore, f, 0.0, cur_y, vp_w, vp_w, vp_h) {
            arvore.caixas[0].filhos.push(idx);
            cur_y += h;
            max_w = max_w.max(w_usada);
        }
    }
    arvore.altura_documento = cur_y.max(vp_h);
    arvore.largura_documento = max_w;
    arvore.caixas[0].rect.h = arvore.altura_documento;
    arvore
}

fn controle_de(doc: &Documento, id: NoId) -> Option<TipoControle> {
    let e = doc.nos.get(id.0)?.elem()?;
    match e.tag.as_str() {
        "button" => Some(TipoControle::Button { texto: doc.text_content(id).trim().to_string() }),
        "input" => {
            let t = e.input_type().to_ascii_lowercase();
            match t.as_str() {
                "button" | "submit" | "reset" => Some(TipoControle::Button {
                    texto: e.obter_attr("value").unwrap_or("Enviar").to_string(),
                }),
                "checkbox" => Some(TipoControle::InputCheckbox { checked: e.esta_checked() }),
                "radio" => Some(TipoControle::InputRadio { checked: e.esta_checked() }),
                "hidden" => None,
                "password" => Some(TipoControle::InputText {
                    texto: doc.valor_controle(id),
                    placeholder: e.obter_attr("placeholder").unwrap_or("").to_string(),
                    password: true,
                }),
                _ => Some(TipoControle::InputText {
                    texto: doc.valor_controle(id),
                    placeholder: e.obter_attr("placeholder").unwrap_or("").to_string(),
                    password: false,
                }),
            }
        }
        "select" => {
            let idx = doc.select_selected_index(id);
            let opcoes = doc.opcoes_select(id);
            let texto = if idx >= 0 {
                opcoes
                    .get(idx as usize)
                    .map(|&o| doc.text_content(o).trim().to_string())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            Some(TipoControle::Select { texto })
        }
        "textarea" => Some(TipoControle::TextArea { texto: doc.valor_controle(id) }),
        "img" => Some(TipoControle::Img { src: e.obter_attr("src").unwrap_or("").to_string() }),
        _ => None,
    }
}

fn resolver_px(d: Dimensao, base: f32) -> Option<f32> {
    match d {
        Dimensao::Auto => None,
        Dimensao::Px(x) => Some(x),
        Dimensao::Pct(p) => Some(base * p / 100.0),
    }
}

fn criar_caixa_base(doc: &Documento, est: &EstiloComputado, id: NoId, rect: Retangulo) -> CaixaLayout {
    let tag = doc.nos[id.0].tag().unwrap_or("").to_string();
    let sticky_top = if est.position == Position::Sticky {
        resolver_px(est.top, 0.0).or(Some(0.0))
    } else {
        None
    };
    let fixed_top = if est.position == Position::Fixed {
        resolver_px(est.top, 0.0)
    } else {
        None
    };
    let fixed_left = if est.position == Position::Fixed {
        resolver_px(est.left, 0.0)
    } else {
        None
    };
    CaixaLayout {
        no_id: id,
        rect,
        padding: est.padding,
        border_width: est.border_width,
        border_color: est.border_color,
        bg: est.background_color,
        cor: est.color,
        fonte: est.fonte(),
        position: est.position,
        sticky_top,
        fixed_top,
        fixed_left,
        eh_inline_run_bg: false,
        controle: controle_de(doc, id),
        runs: Vec::new(),
        filhos: Vec::new(),
        z_index: est.z_index,
        tag,
        opacity: est.opacity,
        visibility_hidden: est.visibility_hidden,
    }
}

fn medir_controle<M: MedidorTexto>(
    doc: &Documento,
    est: &EstiloComputado,
    cm: &mut CacheMedidor<'_, M>,
    id: NoId,
    ctrl: &TipoControle,
) -> (f32, f32) {
    let fonte = est.fonte();
    let px_h = est.padding[1] + est.padding[3] + est.border_width[1] + est.border_width[3];
    let py_v = est.padding[0] + est.padding[2] + est.border_width[0] + est.border_width[2];
    let (cw, ch) = match ctrl {
        TipoControle::Button { texto } => {
            let (tw, th) = cm.medir(texto, &fonte);
            (tw.max(20.0), th.max(est.font_size + 4.0))
        }
        TipoControle::InputText { texto, placeholder, .. } => {
            let amostra = if texto.is_empty() { placeholder.as_str() } else { texto.as_str() };
            let (tw, th) = cm.medir(amostra, &fonte);
            (tw.max(140.0), th.max(est.font_size + 4.0))
        }
        TipoControle::InputCheckbox { .. } | TipoControle::InputRadio { .. } => (14.0, 14.0),
        TipoControle::Select { texto } => {
            let mut max_w = cm.medir(texto, &fonte).0;
            for o in doc.opcoes_select(id) {
                let ow = cm.medir(doc.text_content(o).trim(), &fonte).0;
                if ow > max_w { max_w = ow; }
            }
            (max_w.max(40.0) + 20.0, (est.font_size * 1.25).ceil().max(18.0))
        }
        TipoControle::TextArea { texto } => {
            let lines = texto.lines().count().max(3) as f32;
            (180.0, (lines * est.altura_linha_px()).max(54.0))
        }
        TipoControle::Img { .. } => {
            let e = doc.nos[id.0].elem();
            let aw = e.and_then(|d| d.obter_attr("width")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(100.0);
            let ah = e.and_then(|d| d.obter_attr("height")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(60.0);
            (aw, ah)
        }
    };
    let mut w = resolver_px(est.width, 0.0).map(|x| {
        if est.box_sizing == BoxSizing::BorderBox { x } else { x + px_h }
    }).unwrap_or(cw + px_h);
    let mut h = resolver_px(est.height, 0.0).map(|x| {
        if est.box_sizing == BoxSizing::BorderBox { x } else { x + py_v }
    }).unwrap_or(ch + py_v);
    if let Some(mn) = resolver_px(est.min_width, 0.0) { w = w.max(mn); }
    if let Some(mh) = resolver_px(est.min_height, 0.0) { h = h.max(mh); }
    (w, h)
}

#[allow(clippy::too_many_arguments)]
fn layout_bloco<M: MedidorTexto>(
    doc: &Documento,
    estilos: &[EstiloComputado],
    cm: &mut CacheMedidor<'_, M>,
    arvore: &mut ArvoreLayout,
    id: NoId,
    x_disp: f32,
    y_disp: f32,
    w_disp: f32,
    vp_w: f32,
    vp_h: f32,
) -> Option<(usize, f32, f32)> {
    let est = &estilos[id.0];
    if est.display == Display::None || doc.nos[id.0].elem().is_none() {
        return None;
    }

    if est.display == Display::Table {
        return layout_tabela(doc, estilos, cm, arvore, id, x_disp, y_disp, w_disp, vp_w, vp_h);
    }
    if matches!(est.display, Display::Flex | Display::InlineFlex | Display::Grid) {
        return layout_taffy(doc, estilos, cm, arvore, id, x_disp, y_disp, w_disp, vp_w, vp_h);
    }

    let mt = est.margin[0];
    let mr = est.margin[1];
    let mb = est.margin[2];
    let ml = est.margin[3];
    let bt = est.border_width[0];
    let br = est.border_width[1];
    let bb = est.border_width[2];
    let bl = est.border_width[3];
    let pt = est.padding[0];
    let pr = est.padding[1];
    let pb = est.padding[2];
    let pl = est.padding[3];
    let extra_h = bl + pl + pr + br;
    let extra_v = bt + pt + pb + bb;

    if let Some(ctrl) = controle_de(doc, id) {
        let (cw, ch) = medir_controle(doc, est, cm, id, &ctrl);
        let rx = x_disp + ml;
        let ry = y_disp + mt;
        let idx = arvore.caixas.len();
        arvore.caixas.push(criar_caixa_base(doc, est, id, Retangulo { x: rx, y: ry, w: cw, h: ch }));
        arvore.mapa_no.insert(id, idx);
        return Some((idx, mt + ch + mb, rx + cw + mr));
    }

    let mut box_w = match resolver_px(est.width, w_disp) {
        Some(w) => {
            if est.box_sizing == BoxSizing::BorderBox { w } else { w + extra_h }
        }
        None => (w_disp - ml - mr).max(0.0),
    };
    if let Some(mx) = resolver_px(est.max_width, w_disp) { box_w = box_w.min(mx); }
    if let Some(mn) = resolver_px(est.min_width, w_disp) { box_w = box_w.max(mn); }

    let rx = if est.margin_auto[3] && est.margin_auto[1] && box_w < w_disp {
        x_disp + (w_disp - box_w) * 0.5
    } else {
        x_disp + ml
    };
    let ry = y_disp + mt;
    let inner_x = rx + bl + pl;
    let inner_w = (box_w - extra_h).max(0.0);
    let mut cur_y = ry + bt + pt;
    let mut max_r = rx + box_w + mr;

    let idx = arvore.caixas.len();
    arvore.caixas.push(criar_caixa_base(doc, est, id, Retangulo { x: rx, y: ry, w: box_w, h: 0.0 }));
    arvore.mapa_no.insert(id, idx);

    let filhos = &doc.nos[id.0].filhos;
    let tem_bloco = filhos.iter().any(|&f| eh_display_bloco(doc, estilos, f));

    if !tem_bloco {
        let (h_in, filhos_ctrl, runs, w_usada) = layout_fluxo_inline(
            doc, estilos, cm, arvore, filhos, inner_x, cur_y, inner_w, est.text_align, est.white_space, est.altura_linha_px(), vp_w, vp_h,
        );
        arvore.caixas[idx].filhos.extend(filhos_ctrl);
        arvore.caixas[idx].runs.extend(runs);
        cur_y += h_in;
        max_r = max_r.max(inner_x + w_usada);
    } else {
        let mut pendentes_inline: Vec<NoId> = Vec::new();
        for &f in filhos {
            if eh_display_bloco(doc, estilos, f) {
                if !pendentes_inline.is_empty() {
                    let (h_in, f_ctrl, runs, w_u) = layout_fluxo_inline(
                        doc, estilos, cm, arvore, &pendentes_inline, inner_x, cur_y, inner_w, est.text_align, est.white_space, est.altura_linha_px(), vp_w, vp_h,
                    );
                    arvore.caixas[idx].filhos.extend(f_ctrl);
                    arvore.caixas[idx].runs.extend(runs);
                    cur_y += h_in;
                    max_r = max_r.max(inner_x + w_u);
                    pendentes_inline.clear();
                }
                if let Some((fi, fh, fw)) = layout_bloco(doc, estilos, cm, arvore, f, inner_x, cur_y, inner_w, vp_w, vp_h) {
                    arvore.caixas[idx].filhos.push(fi);
                    cur_y += fh;
                    max_r = max_r.max(fw);
                }
            } else {
                pendentes_inline.push(f);
            }
        }
        if !pendentes_inline.is_empty() {
            let (h_in, f_ctrl, runs, w_u) = layout_fluxo_inline(
                doc, estilos, cm, arvore, &pendentes_inline, inner_x, cur_y, inner_w, est.text_align, est.white_space, est.altura_linha_px(), vp_w, vp_h,
            );
            arvore.caixas[idx].filhos.extend(f_ctrl);
            arvore.caixas[idx].runs.extend(runs);
            cur_y += h_in;
            max_r = max_r.max(inner_x + w_u);
        }
    }

    let mut box_h = (cur_y - ry) + pb + bb;
    if let Some(h_fix) = resolver_px(est.height, vp_h) {
        box_h = if est.box_sizing == BoxSizing::BorderBox { h_fix } else { h_fix + extra_v };
    }
    if let Some(mh) = resolver_px(est.min_height, vp_h) { box_h = box_h.max(mh); }
    arvore.caixas[idx].rect.h = box_h;

    Some((idx, mt + box_h + mb, max_r))
}

fn eh_display_bloco(doc: &Documento, estilos: &[EstiloComputado], id: NoId) -> bool {
    let Some(_) = doc.nos[id.0].elem() else {
        return false;
    };
    matches!(
        estilos[id.0].display,
        Display::Block | Display::Flex | Display::Grid | Display::Table
    )
}

#[derive(Clone)]
enum ItemInline {
    Palavra {
        no_id: NoId,
        texto: String,
        fonte: EstiloFonte,
        cor: Cor,
        bg: Cor,
        pad_x: f32,
        pad_y: f32,
        w: f32,
        h: f32,
    },
    QuebraLinha { h: f32 },
    Controle {
        no_id: NoId,
        w: f32,
        h: f32,
        gap_dir: f32,
    },
}

#[allow(clippy::too_many_arguments)]
fn layout_fluxo_inline<M: MedidorTexto>(
    doc: &Documento,
    estilos: &[EstiloComputado],
    cm: &mut CacheMedidor<'_, M>,
    arvore: &mut ArvoreLayout,
    nos: &[NoId],
    x0: f32,
    y0: f32,
    max_w: f32,
    align: TextAlign,
    ws_pai: WhiteSpace,
    lh_pai: f32,
    vp_w: f32,
    vp_h: f32,
) -> (f32, Vec<usize>, Vec<RunTexto>, f32) {
    let mut itens: Vec<ItemInline> = Vec::new();
    for &n in nos {
        coletar_inline(doc, estilos, cm, n, ws_pai, &mut itens);
    }
    if itens.is_empty() {
        return (0.0, Vec::new(), Vec::new(), 0.0);
    }

    let mut linhas: Vec<Vec<ItemInline>> = vec![Vec::new()];
    let mut larg_linha = 0.0f32;
    let limite_w = if max_w > 1.0 { max_w } else { f32::INFINITY };

    for item in itens {
        match item {
            ItemInline::QuebraLinha { h } => {
                if linhas.last().is_some_and(|l| l.is_empty()) {
                    linhas.last_mut().unwrap().push(ItemInline::QuebraLinha { h });
                }
                linhas.push(Vec::new());
                larg_linha = 0.0;
            }
            it => {
                let w = match &it {
                    ItemInline::Palavra { w, .. } => *w,
                    ItemInline::Controle { w, gap_dir, .. } => *w + *gap_dir,
                    ItemInline::QuebraLinha { .. } => 0.0,
                };
                if ws_pai != WhiteSpace::Nowrap
                    && ws_pai != WhiteSpace::Pre
                    && larg_linha > 0.0
                    && larg_linha + w > limite_w
                    && !linhas.last().unwrap().is_empty()
                {
                    linhas.push(Vec::new());
                    larg_linha = 0.0;
                }
                larg_linha += w;
                linhas.last_mut().unwrap().push(it);
            }
        }
    }

    // Remove última linha vazia causada por quebra final
    while linhas.len() > 1 && linhas.last().is_some_and(|l| l.is_empty()) {
        linhas.pop();
    }

    let mut y = y0;
    let mut max_usada = 0.0f32;
    let mut runs = Vec::new();
    let mut filhos_ctrl = Vec::new();

    for linha in linhas {
        if linha.is_empty() {
            continue;
        }
        let mut lw = 0.0f32;
        let mut lh = 0.0f32;
        for it in &linha {
            match it {
                ItemInline::Palavra { w, h, .. } => { lw += *w; lh = lh.max(*h); }
                ItemInline::Controle { w, h, gap_dir, .. } => { lw += *w + *gap_dir; lh = lh.max(*h); }
                ItemInline::QuebraLinha { h } => { lh = lh.max(*h); }
            }
        }
        if lh <= 0.0 { lh = lh_pai; }
        let start_x = match align {
            TextAlign::Center => x0 + ((max_w - lw).max(0.0)) * 0.5,
            TextAlign::Right => x0 + (max_w - lw).max(0.0),
            TextAlign::Left => x0,
        };
        let mut cx = start_x;
        for it in linha {
            match it {
                ItemInline::Palavra { no_id, texto, fonte, cor, bg, pad_x, pad_y, w, h } => {
                    let ry = y + (lh - h) * 0.5;
                    if !(texto.trim().is_empty() && runs.last().is_none_or(|r: &RunTexto| r.rect.y != ry)) {
                        runs.push(RunTexto {
                            no_id,
                            texto,
                            rect: Retangulo { x: cx, y: ry, w, h },
                            fonte,
                            cor,
                            bg,
                            pad_x,
                            pad_y,
                        });
                    }
                    cx += w;
                }
                ItemInline::Controle { no_id, w, h, gap_dir } => {
                    let ry = y + (lh - h) * 0.5;
                    let est = &estilos[no_id.0];
                    let c_idx = arvore.caixas.len();
                    arvore.caixas.push(criar_caixa_base(doc, est, no_id, Retangulo { x: cx, y: ry, w, h }));
                    arvore.mapa_no.insert(no_id, c_idx);
                    filhos_ctrl.push(c_idx);
                    cx += w + gap_dir;
                }
                ItemInline::QuebraLinha { .. } => {}
            }
        }
        max_usada = max_usada.max(lw);
        y += lh;
    }
    let _ = (vp_w, vp_h);
    (y - y0, filhos_ctrl, runs, max_usada)
}

fn coletar_inline<M: MedidorTexto>(
    doc: &Documento,
    estilos: &[EstiloComputado],
    cm: &mut CacheMedidor<'_, M>,
    id: NoId,
    ws_pai: WhiteSpace,
    out: &mut Vec<ItemInline>,
) {
    let Some(n) = doc.nos.get(id.0) else { return };
    match &n.tipo {
        TipoNo::Text(t) => {
            let est = &estilos[id.0];
            let fonte = est.fonte();
            let lh = est.altura_linha_px();
            let ws = if ws_pai == WhiteSpace::Nowrap { WhiteSpace::Nowrap } else { est.white_space };
            if matches!(ws, WhiteSpace::Pre | WhiteSpace::PreWrap) {
                for (li, seg) in t.split('\n').enumerate() {
                    if li > 0 {
                        out.push(ItemInline::QuebraLinha { h: lh });
                    }
                    if !seg.is_empty() {
                        let (w, _) = cm.medir(seg, &fonte);
                        out.push(ItemInline::Palavra {
                            no_id: id,
                            texto: seg.to_string(),
                            fonte,
                            cor: est.color,
                            bg: est.background_color,
                            pad_x: 0.0,
                            pad_y: 0.0,
                            w,
                            h: lh,
                        });
                    }
                }
                return;
            }
            if ws == WhiteSpace::Nowrap {
                let norm = normalizar_espacos(t);
                if !norm.is_empty() {
                    let (w, _) = cm.medir(&norm, &fonte);
                    out.push(ItemInline::Palavra {
                        no_id: id,
                        texto: norm,
                        fonte,
                        cor: est.color,
                        bg: est.background_color,
                        pad_x: 0.0,
                        pad_y: 0.0,
                        w,
                        h: lh,
                    });
                }
                return;
            }
            // Normal: colapsa espaços e divide em tokens com espaço à direita preservado
            let norm = normalizar_espacos(t);
            if norm.is_empty() {
                return;
            }
            let com_espaco_inicio = norm.starts_with(' ');
            let com_espaco_fim = norm.ends_with(' ');
            let palavras: Vec<&str> = norm.split(' ').filter(|s| !s.is_empty()).collect();
            if palavras.is_empty() {
                if matches!(out.last(), Some(ItemInline::Palavra { .. } | ItemInline::Controle { .. })) {
                    let (w, _) = cm.medir(" ", &fonte);
                    out.push(ItemInline::Palavra {
                        no_id: id,
                        texto: " ".into(),
                        fonte,
                        cor: est.color,
                        bg: Cor::TRANSPARENTE,
                        pad_x: 0.0,
                        pad_y: 0.0,
                        w,
                        h: lh,
                    });
                }
                return;
            }
            for (i, pal) in palavras.iter().enumerate() {
                let mut s = String::new();
                if i == 0 && com_espaco_inicio {
                    s.push(' ');
                }
                s.push_str(pal);
                if i + 1 < palavras.len() || com_espaco_fim {
                    s.push(' ');
                }
                let (w, _) = cm.medir(&s, &fonte);
                out.push(ItemInline::Palavra {
                    no_id: id,
                    texto: s,
                    fonte,
                    cor: est.color,
                    bg: Cor::TRANSPARENTE,
                    pad_x: 0.0,
                    pad_y: 0.0,
                    w,
                    h: lh,
                });
            }
        }
        TipoNo::Element(e) => {
            let est = &estilos[id.0];
            if est.display == Display::None {
                return;
            }
            if e.tag == "br" {
                out.push(ItemInline::QuebraLinha { h: est.altura_linha_px() });
                return;
            }
            if let Some(ctrl) = controle_de(doc, id) {
                let (cw, ch) = medir_controle(doc, est, cm, id, &ctrl);
                // Pequeno respiro entre controles adjacentes em linha (igual ao espaço HTML entre <button>)
                let gap_dir = est.margin[1].max(0.0);
                out.push(ItemInline::Controle { no_id: id, w: cw, h: ch, gap_dir });
                return;
            }
            // Se o elemento inline tiver background/padding (ex.: .estado em agenda.html), emite como bloco coeso
            if est.background_color.eh_visivel() || est.padding[1] > 0.0 || est.padding[3] > 0.0 {
                let texto = normalizar_espacos(&doc.text_content(id)).trim().to_string();
                let fonte = est.fonte();
                let (tw, _) = cm.medir(&texto, &fonte);
                let px = est.padding[1] + est.padding[3];
                let py = est.padding[0] + est.padding[2];
                out.push(ItemInline::Palavra {
                    no_id: id,
                    texto,
                    fonte,
                    cor: est.color,
                    bg: est.background_color,
                    pad_x: est.padding[3],
                    pad_y: est.padding[0],
                    w: tw + px,
                    h: est.altura_linha_px() + py,
                });
                return;
            }
            let ws_novo = if est.white_space == WhiteSpace::Nowrap { WhiteSpace::Nowrap } else { ws_pai };
            for &f in &n.filhos {
                coletar_inline(doc, estilos, cm, f, ws_novo, out);
            }
        }
        _ => {}
    }
}

fn normalizar_espacos(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut esp = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !esp {
                out.push(' ');
                esp = true;
            }
        } else {
            out.push(ch);
            esp = false;
        }
    }
    out
}

// ---------- Layout de Tabelas (auto-colunas O(N)) ----------

#[allow(clippy::too_many_arguments)]
fn layout_tabela<M: MedidorTexto>(
    doc: &Documento,
    estilos: &[EstiloComputado],
    cm: &mut CacheMedidor<'_, M>,
    arvore: &mut ArvoreLayout,
    id: NoId,
    x_disp: f32,
    y_disp: f32,
    w_disp: f32,
    vp_w: f32,
    vp_h: f32,
) -> Option<(usize, f32, f32)> {
    let est = &estilos[id.0];
    let mt = est.margin[0];
    let mb = est.margin[2];
    let ml = est.margin[3];
    let mr = est.margin[1];

    // Coleta todas as linhas <tr> na ordem: thead -> tbody/diretas -> tfoot
    let mut head_rows = Vec::new();
    let mut body_rows = Vec::new();
    let mut foot_rows = Vec::new();
    for &f in &doc.nos[id.0].filhos {
        match doc.nos[f.0].tag() {
            Some("thead") => for &tr in &doc.nos[f.0].filhos {
                if doc.nos[tr.0].tag() == Some("tr") { head_rows.push(tr); }
            },
            Some("tbody") => for &tr in &doc.nos[f.0].filhos {
                if doc.nos[tr.0].tag() == Some("tr") { body_rows.push(tr); }
            },
            Some("tfoot") => for &tr in &doc.nos[f.0].filhos {
                if doc.nos[tr.0].tag() == Some("tr") { foot_rows.push(tr); }
            },
            Some("tr") => body_rows.push(f),
            _ => {}
        }
    }
    let mut linhas_tr = Vec::with_capacity(head_rows.len() + body_rows.len() + foot_rows.len());
    linhas_tr.extend(head_rows);
    linhas_tr.extend(body_rows);
    linhas_tr.extend(foot_rows);

    let mut num_cols = 0usize;
    let mut linhas_celulas: Vec<Vec<NoId>> = Vec::with_capacity(linhas_tr.len());
    for &tr in &linhas_tr {
        let cels: Vec<NoId> = doc.nos[tr.0]
            .filhos
            .iter()
            .copied()
            .filter(|&c| matches!(doc.nos[c.0].tag(), Some("td" | "th")) && estilos[c.0].display != Display::None)
            .collect();
        num_cols = num_cols.max(cels.len());
        linhas_celulas.push(cels);
    }

    let tbl_idx = arvore.caixas.len();
    arvore.caixas.push(criar_caixa_base(doc, est, id, Retangulo { x: x_disp + ml, y: y_disp + mt, w: w_disp - ml - mr, h: 0.0 }));
    arvore.mapa_no.insert(id, tbl_idx);

    if num_cols == 0 {
        return Some((tbl_idx, mt + mb, x_disp + w_disp));
    }

    // Passagem 1: mede largura preferida por coluna (amostragem completa rápida graças ao cache)
    let mut col_w = vec![24.0f32; num_cols];
    for cels in &linhas_celulas {
        for (ci, &cid) in cels.iter().enumerate() {
            let ce = &estilos[cid.0];
            let pad_h = ce.padding[1] + ce.padding[3] + ce.border_width[1] + ce.border_width[3];
            let mut w_cel = 0.0f32;
            for &f in &doc.nos[cid.0].filhos {
                match &doc.nos[f.0].tipo {
                    TipoNo::Text(t) => {
                        let (tw, _) = cm.medir(t.trim(), &ce.fonte());
                        w_cel += tw;
                    }
                    TipoNo::Element(_) => {
                        if let Some(ctrl) = controle_de(doc, f) {
                            w_cel += medir_controle(doc, &estilos[f.0], cm, f, &ctrl).0;
                        } else {
                            let fe = &estilos[f.0];
                            let (tw, _) = cm.medir(doc.text_content(f).trim(), &fe.fonte());
                            w_cel += tw + fe.padding[1] + fe.padding[3];
                        }
                    }
                    _ => {}
                }
            }
            col_w[ci] = col_w[ci].max(w_cel + pad_h + 6.0);
        }
    }

    let soma_w: f32 = col_w.iter().sum();
    let alvo_w = match resolver_px(est.width, w_disp - ml - mr) {
        Some(w) => w,
        None => (w_disp - ml - mr).max(soma_w),
    };
    let collapse = est.border_collapse == BorderCollapse::Collapse;
    let tbl_w = alvo_w.max(soma_w);
    if soma_w > 0.0 && soma_w < alvo_w {
        let extra = alvo_w - soma_w;
        for w in &mut col_w {
            *w += extra * (*w / soma_w);
        }
    } else if soma_w > alvo_w && resolver_px(est.width, w_disp).is_some() {
        // Se table tiver width fixa/100%, mantemos as colunas nowrap visíveis (scroll horizontal) se necessário
        let _ = collapse;
    }

    // Passagem 2: posiciona linhas e células
    let mut cur_y = y_disp + mt;
    let tbl_x = x_disp + ml;
    for (ri, &tr) in linhas_tr.iter().enumerate() {
        let tr_est = &estilos[tr.0];
        let cels = &linhas_celulas[ri];
        let tr_idx = arvore.caixas.len();
        arvore.caixas.push(criar_caixa_base(doc, tr_est, tr, Retangulo { x: tbl_x, y: cur_y, w: tbl_w, h: 0.0 }));
        arvore.mapa_no.insert(tr, tr_idx);
        arvore.caixas[tbl_idx].filhos.push(tr_idx);

        let mut cx = tbl_x;
        let mut row_h = 20.0f32;
        let mut cel_idxs = Vec::with_capacity(cels.len());
        for (ci, &cid) in cels.iter().enumerate() {
            let cw = col_w[ci];
            if let Some((c_idx, ch, _)) = layout_bloco(doc, estilos, cm, arvore, cid, cx, cur_y, cw, vp_w, vp_h) {
                arvore.caixas[c_idx].rect.w = cw;
                row_h = row_h.max(ch);
                cel_idxs.push(c_idx);
            }
            cx += cw;
        }
        // Uniformiza altura de todas as células da mesma linha
        for c_idx in cel_idxs {
            arvore.caixas[c_idx].rect.h = row_h;
            arvore.caixas[tr_idx].filhos.push(c_idx);
        }
        arvore.caixas[tr_idx].rect.h = row_h;
        cur_y += row_h;
    }

    let total_h = cur_y - (y_disp + mt);
    arvore.caixas[tbl_idx].rect.w = tbl_w;
    arvore.caixas[tbl_idx].rect.h = total_h;
    Some((tbl_idx, mt + total_h + mb, tbl_x + tbl_w + mr))
}

// ---------- Layout Flexbox / Grid via taffy ----------

#[allow(clippy::too_many_arguments)]
fn layout_taffy<M: MedidorTexto>(
    doc: &Documento,
    estilos: &[EstiloComputado],
    cm: &mut CacheMedidor<'_, M>,
    arvore: &mut ArvoreLayout,
    id: NoId,
    x_disp: f32,
    y_disp: f32,
    w_disp: f32,
    vp_w: f32,
    vp_h: f32,
) -> Option<(usize, f32, f32)> {
    let est = &estilos[id.0];
    let mut tree: TaffyTree<NoId> = TaffyTree::new();

    let mut filhos_vis: Vec<NoId> = Vec::new();
    for &f in &doc.nos[id.0].filhos {
        if doc.nos[f.0].elem().is_some() && estilos[f.0].display != Display::None {
            filhos_vis.push(f);
        }
    }

    let mut child_nodes = Vec::with_capacity(filhos_vis.len());
    for &f in &filhos_vis {
        let st = estilo_para_taffy(&estilos[f.0], w_disp, vp_h, false);
        let node = tree.new_leaf_with_context(st, f).ok()?;
        child_nodes.push(node);
    }

    let container_style = estilo_para_taffy(est, w_disp, vp_h, true);
    let root_node = tree.new_with_children(container_style, &child_nodes).ok()?;

    let avail = Size {
        width: AvailableSpace::Definite((w_disp - est.margin[1] - est.margin[3]).max(0.0)),
        height: AvailableSpace::MaxContent,
    };

    let _ = tree.compute_layout_with_measure(
        root_node,
        avail,
        |inputs, _node_id, ctx, _style| {
            let Some(&mut fid) = ctx else { return taffy::LayoutOutput::HIDDEN };
            let w_hint = match (inputs.known_dimensions.width, inputs.available_space.width) {
                (Some(w), _) => w,
                (None, AvailableSpace::Definite(w)) => w.max(60.0),
                _ => w_disp.max(120.0) / (filhos_vis.len().max(1) as f32),
            };
            let mut temp = ArvoreLayout::default();
            if let Some((idx, h, _)) = layout_bloco(doc, estilos, cm, &mut temp, fid, 0.0, 0.0, w_hint, vp_w, vp_h) {
                let r = temp.caixas[idx].rect;
                taffy::LayoutOutput::from_outer_size(Size {
                    width: inputs.known_dimensions.width.unwrap_or(r.w),
                    height: inputs.known_dimensions.height.unwrap_or(h),
                })
            } else {
                taffy::LayoutOutput::HIDDEN
            }
        },
    );

    let root_layout = tree.layout(root_node).ok()?;
    let rx = x_disp + est.margin[3] + root_layout.location.x;
    let ry = y_disp + est.margin[0] + root_layout.location.y;
    let rw = root_layout.size.width;
    let rh = root_layout.size.height;

    let c_idx = arvore.caixas.len();
    arvore.caixas.push(criar_caixa_base(doc, est, id, Retangulo { x: rx, y: ry, w: rw, h: rh }));
    arvore.mapa_no.insert(id, c_idx);

    for (i, &fid) in filhos_vis.iter().enumerate() {
        if let Ok(fl) = tree.layout(child_nodes[i]) {
            let fx = rx + fl.location.x;
            let fy = ry + fl.location.y;
            if let Some((f_idx, _, _)) = layout_bloco(doc, estilos, cm, arvore, fid, fx, fy, fl.size.width.max(1.0), vp_w, vp_h) {
                arvore.caixas[f_idx].rect.w = fl.size.width;
                arvore.caixas[f_idx].rect.h = fl.size.height;
                arvore.caixas[c_idx].filhos.push(f_idx);
            }
        }
    }

    Some((c_idx, est.margin[0] + rh + est.margin[2], rx + rw + est.margin[1]))
}

fn estilo_para_taffy(e: &EstiloComputado, base_w: f32, base_h: f32, eh_container: bool) -> taffy::Style {
    let mut s = taffy::Style::default();
    s.display = match e.display {
        Display::Flex | Display::InlineFlex => taffy::Display::Flex,
        Display::Grid => taffy::Display::Grid,
        Display::None => taffy::Display::None,
        _ => taffy::Display::Block,
    };
    s.box_sizing = match e.box_sizing {
        BoxSizing::BorderBox => taffy::BoxSizing::BorderBox,
        BoxSizing::ContentBox => taffy::BoxSizing::ContentBox,
    };
    s.flex_direction = match e.flex_direction {
        FlexDirection::Row => taffy::FlexDirection::Row,
        FlexDirection::Column => taffy::FlexDirection::Column,
        FlexDirection::RowReverse => taffy::FlexDirection::RowReverse,
        FlexDirection::ColumnReverse => taffy::FlexDirection::ColumnReverse,
    };
    s.flex_wrap = match e.flex_wrap {
        FlexWrap::NoWrap => taffy::FlexWrap::NoWrap,
        FlexWrap::Wrap => taffy::FlexWrap::Wrap,
    };
    s.justify_content = match e.justify_content {
        JustifyContent::Start => taffy::AlignContent::START,
        JustifyContent::Center => taffy::AlignContent::CENTER,
        JustifyContent::End => taffy::AlignContent::END,
        JustifyContent::SpaceBetween => taffy::AlignContent::SPACE_BETWEEN,
        JustifyContent::SpaceAround => taffy::AlignContent::SPACE_AROUND,
        JustifyContent::SpaceEvenly => taffy::AlignContent::SPACE_EVENLY,
    };
    s.align_items = match e.align_items {
        AlignItems::Stretch => taffy::AlignItems::STRETCH,
        AlignItems::Start => taffy::AlignItems::START,
        AlignItems::Center => taffy::AlignItems::CENTER,
        AlignItems::End => taffy::AlignItems::END,
    };
    s.flex_grow = e.flex_grow;
    s.flex_shrink = e.flex_shrink;
    s.flex_basis = dim_para_taffy(e.flex_basis);
    s.gap = Size { width: length(e.col_gap), height: length(e.row_gap) };
    s.padding = Rect {
        top: length(e.padding[0]),
        right: length(e.padding[1]),
        bottom: length(e.padding[2]),
        left: length(e.padding[3]),
    };
    s.border = Rect {
        top: length(e.border_width[0]),
        right: length(e.border_width[1]),
        bottom: length(e.border_width[2]),
        left: length(e.border_width[3]),
    };
    if eh_container {
        s.size = Size {
            width: match e.width {
                Dimensao::Auto => length((base_w - e.margin[1] - e.margin[3]).max(0.0)),
                d => dim_para_taffy(d),
            },
            height: dim_para_taffy(e.height),
        };
    } else {
        s.margin = Rect {
            top: length(e.margin[0]),
            right: length(e.margin[1]),
            bottom: length(e.margin[2]),
            left: length(e.margin[3]),
        };
        s.size = Size {
            width: dim_para_taffy(e.width),
            height: dim_para_taffy(e.height),
        };
    }
    if e.display == Display::Grid && !e.grid_template_columns.is_empty() {
        s.grid_template_columns = parse_grid_tracks(&e.grid_template_columns);
    }
    if e.display == Display::Grid && !e.grid_template_rows.is_empty() {
        s.grid_template_rows = parse_grid_tracks(&e.grid_template_rows);
    }
    let _ = base_h;
    s
}

fn dim_para_taffy(d: Dimensao) -> Dimension {
    match d {
        Dimensao::Auto => auto(),
        Dimensao::Px(x) => length(x),
        Dimensao::Pct(p) => percent(p / 100.0),
    }
}

fn parse_grid_tracks(s: &str) -> Vec<GridTemplateComponent<String>> {
    let mut tracks = Vec::new();
    let trim = s.trim();
    if let Some(inner) = trim.strip_prefix("repeat(").and_then(|r| r.strip_suffix(')')) {
        if let Some((cnt_s, val_s)) = inner.split_once(',') {
            if let Ok(cnt) = cnt_s.trim().parse::<usize>() {
                let sz = parse_single_track(val_s.trim());
                for _ in 0..cnt.min(64) {
                    tracks.push(GridTemplateComponent::Single(sz));
                }
                return tracks;
            }
        }
    }
    for tok in trim.split_ascii_whitespace() {
        tracks.push(GridTemplateComponent::Single(parse_single_track(tok)));
    }
    tracks
}

fn parse_single_track(tok: &str) -> TrackSizingFunction {
    if let Some(f) = tok.strip_suffix("fr") {
        if let Ok(v) = f.parse::<f32>() {
            return fr(v.max(0.0));
        }
    }
    if let Some(p) = tok.strip_suffix("px") {
        if let Ok(v) = p.parse::<f32>() {
            return length(v.max(0.0));
        }
    }
    if let Some(p) = tok.strip_suffix('%') {
        if let Ok(v) = p.parse::<f32>() {
            return percent(v / 100.0);
        }
    }
    auto()
}
