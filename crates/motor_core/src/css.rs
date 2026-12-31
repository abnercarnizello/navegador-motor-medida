//! Parser CSS, folha UA padrão, seletores indexados, cascata, herança, variáveis CSS e @media.

use crate::dom::{Documento, NoId};
use std::collections::HashMap;

pub const UA_CSS: &str = r#"
head, title, meta, link, style, script, noscript, template { display: none !important; }
html, body, div, p, header, footer, main, section, article, nav, aside, form, ul, ol, li,
h1, h2, h3, h4, h5, h6, pre, blockquote, hr, fieldset, legend, dl, dt, dd, figure, figcaption {
    display: block;
}
body {
    margin: 8px;
    font: 16px/1.4 "Segoe UI", sans-serif;
    color: #000000;
    background-color: #ffffff;
}
h1 { font-size: 32px; font-weight: 700; margin: 21px 0; }
h2 { font-size: 24px; font-weight: 700; margin: 19px 0; }
h3 { font-size: 18.72px; font-weight: 700; margin: 18px 0; }
h4 { font-size: 16px; font-weight: 700; margin: 21px 0; }
h5 { font-size: 13.28px; font-weight: 700; margin: 22px 0; }
h6 { font-size: 10.72px; font-weight: 700; margin: 24px 0; }
p, ul, ol, pre, blockquote { margin: 16px 0; }
ul, ol { padding-left: 40px; }
li { display: block; }
pre { white-space: pre; font-family: "Courier New", monospace; }
code, kbd, samp { font-family: "Courier New", monospace; }
strong, b { font-weight: 700; }
em, i { font-style: italic; }
u { text-decoration: underline; }
small { font-size: 13px; }
hr { border-top: 1px solid #888888; margin: 8px 0; height: 1px; }
a { color: #0000ee; text-decoration: underline; }
span, label, strong, b, em, i, u, a, code, small, sub, sup, mark { display: inline; }
table { display: table; border-collapse: separate; }
thead { display: table-header-group; }
tbody { display: table-row-group; }
tfoot { display: table-footer-group; }
tr { display: table-row; }
th { display: table-cell; font-weight: 700; padding: 2px 4px; text-align: center; }
td { display: table-cell; padding: 2px 4px; }
button, input, select, textarea {
    display: inline-block;
    font-family: "Segoe UI", sans-serif;
    color: #000000;
}
button, input[type="button"], input[type="submit"], input[type="reset"] {
    padding: 4px 10px;
    border: 1px solid #888888;
    background-color: #f0f0f0;
    color: #000000;
    text-align: center;
    white-space: nowrap;
}
input {
    padding: 3px 6px;
    border: 1px solid #999999;
    background-color: #ffffff;
    min-width: 140px;
}
input[type="checkbox"], input[type="radio"] {
    min-width: 14px;
    width: 14px;
    height: 14px;
    padding: 0;
    border: 1px solid #666666;
}
input[type="hidden"] { display: none !important; }
select {
    padding: 3px 6px;
    border: 1px solid #999999;
    background-color: #ffffff;
}
textarea {
    padding: 4px 6px;
    border: 1px solid #999999;
    background-color: #ffffff;
    white-space: pre-wrap;
    min-width: 180px;
    min-height: 54px;
}
img { display: inline-block; }
br { display: inline; }
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Cor {
    pub const TRANSPARENTE: Cor = Cor { r: 0, g: 0, b: 0, a: 0 };
    pub const PRETO: Cor = Cor { r: 0, g: 0, b: 0, a: 255 };
    pub const BRANCO: Cor = Cor { r: 255, g: 255, b: 255, a: 255 };

    pub fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn colorref(self) -> u32 {
        (self.r as u32) | ((self.g as u32) << 8) | ((self.b as u32) << 16)
    }

    pub fn eh_visivel(self) -> bool {
        self.a > 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    None,
    Block,
    Inline,
    InlineBlock,
    Flex,
    InlineFlex,
    Grid,
    Table,
    TableHeaderGroup,
    TableRowGroup,
    TableFooterGroup,
    TableRow,
    TableCell,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    Static,
    Relative,
    Absolute,
    Fixed,
    Sticky,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhiteSpace {
    Normal,
    Nowrap,
    Pre,
    PreWrap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overflow {
    Visible,
    Hidden,
    Scroll,
    Auto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlexDirection {
    Row,
    Column,
    RowReverse,
    ColumnReverse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlexWrap {
    NoWrap,
    Wrap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JustifyContent {
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignItems {
    Stretch,
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderCollapse {
    Separate,
    Collapse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxSizing {
    ContentBox,
    BorderBox,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dimensao {
    Auto,
    Px(f32),
    Pct(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EstiloFonte {
    pub familia: u8, // 0 = Segoe UI/sans, 1 = Arial, 2 = monospace, 3 = serif
    pub tamanho_decipx: u32,
    pub peso: u16,
    pub italico: bool,
    pub sublinhado: bool,
}

impl EstiloFonte {
    pub fn nova(familia: &str, tamanho_px: f32, peso: u16, italico: bool, sublinhado: bool) -> Self {
        let fam_lower = familia.to_ascii_lowercase();
        let fam_id = if fam_lower.contains("mono") || fam_lower.contains("courier") || fam_lower.contains("consolas") {
            2
        } else if fam_lower.contains("serif") && !fam_lower.contains("sans") {
            3
        } else if fam_lower.contains("arial") || fam_lower.contains("helvetica") {
            1
        } else {
            0
        };
        Self {
            familia: fam_id,
            tamanho_decipx: (tamanho_px.max(6.0).min(120.0) * 10.0).round() as u32,
            peso,
            italico,
            sublinhado,
        }
    }

    pub fn tamanho_px(&self) -> f32 {
        self.tamanho_decipx as f32 / 10.0
    }

    pub fn nome_win32(&self) -> &'static str {
        match self.familia {
            1 => "Arial",
            2 => "Consolas",
            3 => "Times New Roman",
            _ => "Segoe UI",
        }
    }
}

#[derive(Clone, Debug)]
pub struct EstiloComputado {
    pub display: Display,
    pub position: Position,
    pub color: Cor,
    pub background_color: Cor,
    pub font_family: String,
    pub font_size: f32,
    pub font_weight: u16,
    pub font_italic: bool,
    pub text_underline: bool,
    pub line_height: f32,
    pub text_align: TextAlign,
    pub white_space: WhiteSpace,
    pub overflow_x: Overflow,
    pub overflow_y: Overflow,
    pub margin: [f32; 4], // top, right, bottom, left
    pub margin_auto: [bool; 4],
    pub padding: [f32; 4],
    pub border_width: [f32; 4],
    pub border_color: [Cor; 4],
    pub border_radius: f32,
    pub border_collapse: BorderCollapse,
    pub box_sizing: BoxSizing,
    pub width: Dimensao,
    pub height: Dimensao,
    pub min_width: Dimensao,
    pub max_width: Dimensao,
    pub min_height: Dimensao,
    pub max_height: Dimensao,
    pub top: Dimensao,
    pub right: Dimensao,
    pub bottom: Dimensao,
    pub left: Dimensao,
    pub flex_direction: FlexDirection,
    pub flex_wrap: FlexWrap,
    pub justify_content: JustifyContent,
    pub align_items: AlignItems,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: Dimensao,
    pub row_gap: f32,
    pub col_gap: f32,
    pub grid_template_columns: String,
    pub grid_template_rows: String,
    pub grid_column: String,
    pub grid_row: String,
    pub z_index: i32,
    pub visibility_hidden: bool,
    pub opacity: f32,
    pub vars: HashMap<String, String>,
}

impl Default for EstiloComputado {
    fn default() -> Self {
        Self {
            display: Display::Inline,
            position: Position::Static,
            color: Cor::PRETO,
            background_color: Cor::TRANSPARENTE,
            font_family: "Segoe UI".into(),
            font_size: 16.0,
            font_weight: 400,
            font_italic: false,
            text_underline: false,
            line_height: 1.4,
            text_align: TextAlign::Left,
            white_space: WhiteSpace::Normal,
            overflow_x: Overflow::Visible,
            overflow_y: Overflow::Visible,
            margin: [0.0; 4],
            margin_auto: [false; 4],
            padding: [0.0; 4],
            border_width: [0.0; 4],
            border_color: [Cor::PRETO; 4],
            border_radius: 0.0,
            border_collapse: BorderCollapse::Separate,
            box_sizing: BoxSizing::ContentBox,
            width: Dimensao::Auto,
            height: Dimensao::Auto,
            min_width: Dimensao::Auto,
            max_width: Dimensao::Auto,
            min_height: Dimensao::Auto,
            max_height: Dimensao::Auto,
            top: Dimensao::Auto,
            right: Dimensao::Auto,
            bottom: Dimensao::Auto,
            left: Dimensao::Auto,
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::NoWrap,
            justify_content: JustifyContent::Start,
            align_items: AlignItems::Stretch,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: Dimensao::Auto,
            row_gap: 0.0,
            col_gap: 0.0,
            grid_template_columns: String::new(),
            grid_template_rows: String::new(),
            grid_column: String::new(),
            grid_row: String::new(),
            z_index: 0,
            visibility_hidden: false,
            opacity: 1.0,
            vars: HashMap::new(),
        }
    }
}

impl EstiloComputado {
    pub fn herdar_de(pai: &EstiloComputado) -> Self {
        let mut s = Self::default();
        s.color = pai.color;
        s.font_family = pai.font_family.clone();
        s.font_size = pai.font_size;
        s.font_weight = pai.font_weight;
        s.font_italic = pai.font_italic;
        s.text_underline = pai.text_underline;
        s.line_height = pai.line_height;
        s.text_align = pai.text_align;
        s.white_space = pai.white_space;
        s.border_collapse = pai.border_collapse;
        s.visibility_hidden = pai.visibility_hidden;
        if !pai.vars.is_empty() {
            s.vars = pai.vars.clone();
        }
        s
    }

    pub fn fonte(&self) -> EstiloFonte {
        EstiloFonte::nova(
            &self.font_family,
            self.font_size,
            self.font_weight,
            self.font_italic,
            self.text_underline,
        )
    }

    pub fn altura_linha_px(&self) -> f32 {
        (self.font_size * self.line_height).max(self.font_size + 2.0)
    }

    pub fn to_css_prop(&self, nome: &str) -> String {
        match nome.to_ascii_lowercase().as_str() {
            "display" => match self.display {
                Display::None => "none",
                Display::Block => "block",
                Display::Inline => "inline",
                Display::InlineBlock => "inline-block",
                Display::Flex => "flex",
                Display::InlineFlex => "inline-flex",
                Display::Grid => "grid",
                Display::Table => "table",
                Display::TableHeaderGroup => "table-header-group",
                Display::TableRowGroup => "table-row-group",
                Display::TableFooterGroup => "table-footer-group",
                Display::TableRow => "table-row",
                Display::TableCell => "table-cell",
            }
            .into(),
            "color" => format!("rgb({}, {}, {})", self.color.r, self.color.g, self.color.b),
            "background-color" => format!(
                "rgba({}, {}, {}, {})",
                self.background_color.r,
                self.background_color.g,
                self.background_color.b,
                self.background_color.a as f32 / 255.0
            ),
            "font-size" => format!("{}px", self.font_size),
            "font-weight" => self.font_weight.to_string(),
            "font-family" => self.font_family.clone(),
            "text-align" => match self.text_align {
                TextAlign::Left => "left",
                TextAlign::Center => "center",
                TextAlign::Right => "right",
            }
            .into(),
            "visibility" => if self.visibility_hidden { "hidden" } else { "visible" }.into(),
            "position" => match self.position {
                Position::Static => "static",
                Position::Relative => "relative",
                Position::Absolute => "absolute",
                Position::Fixed => "fixed",
                Position::Sticky => "sticky",
            }
            .into(),
            _ => String::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Declaracao {
    pub prop: String,
    pub valor: String,
    pub importante: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Especificidade(pub u32, pub u32, pub u32); // (id, class/attr/pseudo, tag)

#[derive(Clone, Debug)]
enum PseudoClasse {
    Hover,
    Focus,
    Active,
    Checked,
    Disabled,
    FirstChild,
    LastChild,
    NthChild(i32, i32), // a*n + b
    Not(Box<SeletorSimples>),
}

#[derive(Clone, Debug)]
struct SeletorAttr {
    nome: String,
    op: Option<String>,
    valor: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct SeletorSimples {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attrs: Vec<SeletorAttr>,
    pseudos: Vec<PseudoClasse>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Combinador {
    Descendente,
    Filho,
    IrmaoAdj,
    IrmaoGeral,
}

#[derive(Clone, Debug)]
struct SeletorComplexo {
    partes: Vec<(SeletorSimples, Option<Combinador>)>, // da esquerda para a direita; último tem None
    especificidade: Especificidade,
}

#[derive(Clone, Debug)]
pub struct RegraCss {
    seletor: SeletorComplexo,
    declaracoes: Vec<Declaracao>,
    ordem: usize,
    eh_ua: bool,
}

#[derive(Clone, Debug, Default)]
pub struct FolhaEstilos {
    pub regras: Vec<RegraCss>,
    por_id: HashMap<String, Vec<usize>>,
    por_classe: HashMap<String, Vec<usize>>,
    por_tag: HashMap<String, Vec<usize>>,
    universais: Vec<usize>,
    ordem_atual: usize,
}

impl FolhaEstilos {
    pub fn nova() -> Self {
        Self::default()
    }

    pub fn adicionar_css(&mut self, css: &str, eh_ua: bool, vp_w: f32, vp_h: f32) {
        let sem_comentarios = remover_comentarios(css);
        self.parse_bloco(&sem_comentarios, eh_ua, vp_w, vp_h);
    }

    fn parse_bloco(&mut self, css: &str, eh_ua: bool, vp_w: f32, vp_h: f32) {
        let bytes = css.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            // Lê prelúdio até '{' ou ';'
            let inicio = i;
            while i < bytes.len() && bytes[i] != b'{' && bytes[i] != b';' {
                if bytes[i] == b'"' || bytes[i] == b'\'' {
                    i = pular_string(bytes, i);
                } else {
                    i += 1;
                }
            }
            if i >= bytes.len() {
                break;
            }
            let preludio = css[inicio..i].trim();
            if bytes[i] == b';' {
                i += 1;
                continue;
            }
            // Encontra '}' correspondente
            let corpo_inicio = i + 1;
            let mut prof = 1usize;
            i += 1;
            while i < bytes.len() && prof > 0 {
                match bytes[i] {
                    b'"' | b'\'' => i = pular_string(bytes, i),
                    b'{' => {
                        prof += 1;
                        i += 1;
                    }
                    b'}' => {
                        prof -= 1;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            let corpo_fim = if prof == 0 { i - 1 } else { i };
            let corpo = &css[corpo_inicio..corpo_fim];

            if preludio.starts_with('@') {
                let lower = preludio.to_ascii_lowercase();
                if lower.starts_with("@media") {
                    let query = preludio[6..].trim();
                    if media_casa(query, vp_w, vp_h) {
                        self.parse_bloco(corpo, eh_ua, vp_w, vp_h);
                    }
                }
                // Ignora @font-face, @keyframes, @supports
                continue;
            }

            let decls = parse_declaracoes(corpo);
            if decls.is_empty() {
                continue;
            }
            for sel_str in dividir_seletores(preludio) {
                if let Some(sel) = parse_seletor_complexo(sel_str) {
                    let idx = self.regras.len();
                    let ultimo = &sel.partes[sel.partes.len() - 1].0;
                    if let Some(ref id) = ultimo.id {
                        self.por_id.entry(id.clone()).or_default().push(idx);
                    } else if let Some(cls) = ultimo.classes.first() {
                        self.por_classe.entry(cls.clone()).or_default().push(idx);
                    } else if let Some(ref tag) = ultimo.tag {
                        if tag == "*" {
                            self.universais.push(idx);
                        } else {
                            self.por_tag.entry(tag.clone()).or_default().push(idx);
                        }
                    } else {
                        self.universais.push(idx);
                    }
                    self.regras.push(RegraCss {
                        seletor: sel,
                        declaracoes: decls.clone(),
                        ordem: self.ordem_atual,
                        eh_ua,
                    });
                    self.ordem_atual += 1;
                }
            }
        }
    }

    pub fn computar_arvore(&self, doc: &Documento, vp_w: f32, vp_h: f32) -> Vec<EstiloComputado> {
        let mut estilos = vec![EstiloComputado::default(); doc.nos.len()];
        let mut raiz_style = EstiloComputado::default();
        raiz_style.display = Display::Block;
        raiz_style.font_size = 16.0;
        estilos[0] = raiz_style;
        let base_fs = 16.0;
        self.computar_rec(doc, NoId(0), 0, &mut estilos, vp_w, vp_h, base_fs);
        estilos
    }

    fn computar_rec(
        &self,
        doc: &Documento,
        id: NoId,
        pai_idx: usize,
        estilos: &mut [EstiloComputado],
        vp_w: f32,
        vp_h: f32,
        root_fs: f32,
    ) {
        let filhos = doc.nos[id.0].filhos.clone();
        for f in filhos {
            let Some(e) = doc.nos[f.0].elem() else {
                estilos[f.0] = EstiloComputado::herdar_de(&estilos[pai_idx]);
                continue;
            };
            let mut est = EstiloComputado::herdar_de(&estilos[pai_idx]);
            let pai_fs = estilos[pai_idx].font_size;

            // Coleta regras candidatas via índices por id/classe/tag
            let mut candidatos: Vec<usize> = Vec::new();
            candidatos.extend_from_slice(&self.universais);
            if let Some(v) = self.por_tag.get(&e.tag) {
                candidatos.extend_from_slice(v);
            }
            if let Some(ref eid) = e.id_cache {
                if let Some(v) = self.por_id.get(eid) {
                    candidatos.extend_from_slice(v);
                }
            }
            for cls in &e.classes_cache {
                if let Some(v) = self.por_classe.get(cls) {
                    candidatos.extend_from_slice(v);
                }
            }
            candidatos.sort_unstable();
            candidatos.dedup();

            // Ordena matches por (origem, especificidade, ordem)
            let mut casadas: Vec<(u8, Especificidade, usize, &Declaracao)> = Vec::new();
            for ridx in candidatos {
                let regra = &self.regras[ridx];
                if seletor_casa(doc, f, &regra.seletor) {
                    for d in &regra.declaracoes {
                        let origem = match (d.importante, regra.eh_ua) {
                            (true, true) => 4,
                            (true, false) => 3,
                            (false, true) => 0,
                            (false, false) => 1,
                        };
                        casadas.push((origem, regra.seletor.especificidade, regra.ordem, d));
                    }
                }
            }
            // Estilo inline tem prioridade máxima (origem 2 normal, 5 !important)
            let inline_decls = e
                .obter_attr("style")
                .map(parse_declaracoes)
                .unwrap_or_default();
            let mut ordem_inline = self.ordem_atual;
            for d in &inline_decls {
                let origem = if d.importante { 5 } else { 2 };
                casadas.push((origem, Especificidade(1000, 0, 0), ordem_inline, d));
                ordem_inline += 1;
            }
            casadas.sort_by_key(|(o, esp, ord, _)| (*o, *esp, *ord));

            // Primeiro aplica custom properties (--var)
            for (_, _, _, d) in &casadas {
                if d.prop.starts_with("--") {
                    est.vars.insert(d.prop.clone(), d.valor.clone());
                }
            }
            // Em seguida aplica font-size antes das demais para que unidades `em` usem o valor correto
            for (_, _, _, d) in &casadas {
                if d.prop == "font-size" || d.prop == "font" {
                    let val = resolver_vars(&d.valor, &est.vars);
                    aplicar_declaracao(&mut est, &d.prop, &val, pai_fs, root_fs, vp_w, vp_h);
                }
            }
            let fs_atual = est.font_size;
            for (_, _, _, d) in &casadas {
                if d.prop.starts_with("--") || d.prop == "font-size" {
                    continue;
                }
                let val = resolver_vars(&d.valor, &est.vars);
                aplicar_declaracao(&mut est, &d.prop, &val, fs_atual, root_fs, vp_w, vp_h);
            }
            // Atributos HTML legados em controles/tabelas
            if e.tag == "input" && e.obter_attr("type").is_some_and(|t| t.eq_ignore_ascii_case("hidden")) {
                est.display = Display::None;
            }
            let novo_root_fs = if e.tag == "html" { est.font_size } else { root_fs };
            let esconder = est.display == Display::None;
            estilos[f.0] = est;
            if !esconder {
                self.computar_rec(doc, f, f.0, estilos, vp_w, vp_h, novo_root_fs);
            }
        }
    }
}

pub fn casa_seletor_str(doc: &Documento, id: NoId, seletor: &str) -> bool {
    for part in dividir_seletores(seletor) {
        if let Some(sel) = parse_seletor_complexo(part) {
            if seletor_casa(doc, id, &sel) {
                return true;
            }
        }
    }
    false
}

pub fn query_selector_all(doc: &Documento, raiz: NoId, seletor: &str) -> Vec<NoId> {
    let sels: Vec<SeletorComplexo> = dividir_seletores(seletor)
        .into_iter()
        .filter_map(parse_seletor_complexo)
        .collect();
    if sels.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    coletar_qsa(doc, raiz, false, &sels, &mut out);
    out
}

fn coletar_qsa(doc: &Documento, id: NoId, testar: bool, sels: &[SeletorComplexo], out: &mut Vec<NoId>) {
    let n = &doc.nos[id.0];
    if testar && n.elem().is_some() && sels.iter().any(|s| seletor_casa(doc, id, s)) {
        out.push(id);
    }
    for &f in &n.filhos {
        coletar_qsa(doc, f, true, sels, out);
    }
}

fn seletor_casa(doc: &Documento, id: NoId, sel: &SeletorComplexo) -> bool {
    let n = sel.partes.len();
    if n == 0 {
        return false;
    }
    seletor_casa_indice(doc, id, &sel.partes, n - 1)
}

fn seletor_casa_indice(
    doc: &Documento,
    id: NoId,
    partes: &[(SeletorSimples, Option<Combinador>)],
    idx: usize,
) -> bool {
    if !simples_casa(doc, id, &partes[idx].0) {
        return false;
    }
    if idx == 0 {
        return true;
    }
    let comb = partes[idx - 1].1.unwrap_or(Combinador::Descendente);
    match comb {
        Combinador::Filho => match doc.nos[id.0].pai {
            Some(p) => seletor_casa_indice(doc, p, partes, idx - 1),
            None => false,
        },
        Combinador::Descendente => {
            let mut cur = doc.nos[id.0].pai;
            let mut guard = 0;
            while let Some(p) = cur {
                if doc.nos[p.0].elem().is_some() && seletor_casa_indice(doc, p, partes, idx - 1) {
                    return true;
                }
                cur = doc.nos[p.0].pai;
                guard += 1;
                if guard > 512 {
                    break;
                }
            }
            false
        }
        Combinador::IrmaoAdj => match doc.irmao_elemento_anterior(id) {
            Some(ant) => seletor_casa_indice(doc, ant, partes, idx - 1),
            None => false,
        },
        Combinador::IrmaoGeral => {
            let mut cur = doc.irmao_elemento_anterior(id);
            while let Some(ant) = cur {
                if seletor_casa_indice(doc, ant, partes, idx - 1) {
                    return true;
                }
                cur = doc.irmao_elemento_anterior(ant);
            }
            false
        }
    }
}

fn simples_casa(doc: &Documento, id: NoId, s: &SeletorSimples) -> bool {
    let Some(e) = doc.nos.get(id.0).and_then(|n| n.elem()) else {
        return false;
    };
    if let Some(ref tag) = s.tag {
        if tag != "*" && e.tag != *tag {
            return false;
        }
    }
    if let Some(ref eid) = s.id {
        if e.id_cache.as_deref() != Some(eid.as_str()) {
            return false;
        }
    }
    for c in &s.classes {
        if !e.tem_classe(c) {
            return false;
        }
    }
    for a in &s.attrs {
        let Some(val) = e.obter_attr(&a.nome) else {
            return false;
        };
        if let (Some(ref op), Some(ref alvo)) = (&a.op, &a.valor) {
            let ok = match op.as_str() {
                "=" => val.eq_ignore_ascii_case(alvo),
                "^=" => val.starts_with(alvo.as_str()),
                "$=" => val.ends_with(alvo.as_str()),
                "*=" => val.contains(alvo.as_str()),
                "~=" => val.split_ascii_whitespace().any(|w| w == alvo),
                _ => false,
            };
            if !ok {
                return false;
            }
        }
    }
    for p in &s.pseudos {
        match p {
            PseudoClasse::Hover => if doc.hover != Some(id) { return false; },
            PseudoClasse::Focus => if doc.foco != Some(id) { return false; },
            PseudoClasse::Active => if doc.ativo != Some(id) { return false; },
            PseudoClasse::Checked => if !e.esta_checked() { return false; },
            PseudoClasse::Disabled => if !e.esta_desabilitado() { return false; },
            PseudoClasse::FirstChild => {
                if doc.irmao_elemento_anterior(id).is_some() {
                    return false;
                }
            }
            PseudoClasse::LastChild => {
                if doc.irmao_elemento_proximo(id).is_some() {
                    return false;
                }
            }
            PseudoClasse::NthChild(a, b) => {
                let Some(pai) = doc.nos[id.0].pai else { return false };
                let pos = doc.nos[pai.0]
                    .filhos
                    .iter()
                    .copied()
                    .filter(|&c| doc.nos[c.0].elem().is_some())
                    .position(|c| c == id)
                    .map(|p| p as i32 + 1)
                    .unwrap_or(0);
                let ok = if *a == 0 {
                    pos == *b
                } else {
                    let diff = pos - *b;
                    diff % *a == 0 && diff / *a >= 0
                };
                if !ok {
                    return false;
                }
            }
            PseudoClasse::Not(inner) => {
                if simples_casa(doc, id, inner) {
                    return false;
                }
            }
        }
    }
    true
}

// ---------- Parser de seletores e declarações ----------

fn remover_comentarios(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let b = css.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(b.len());
        } else {
            let ch = css[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn pular_string(b: &[u8], mut i: usize) -> usize {
    let q = b[i];
    i += 1;
    while i < b.len() {
        if b[i] == b'\\' {
            i = (i + 2).min(b.len());
        } else if b[i] == q {
            return i + 1;
        } else {
            i += 1;
        }
    }
    i
}

fn dividir_seletores(preludio: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = preludio.as_bytes();
    let mut inicio = 0;
    let mut prof_col = 0usize;
    let mut prof_par = 0usize;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => i = pular_string(b, i),
            b'[' => { prof_col += 1; i += 1; }
            b']' => { prof_col = prof_col.saturating_sub(1); i += 1; }
            b'(' => { prof_par += 1; i += 1; }
            b')' => { prof_par = prof_par.saturating_sub(1); i += 1; }
            b',' if prof_col == 0 && prof_par == 0 => {
                let s = preludio[inicio..i].trim();
                if !s.is_empty() {
                    out.push(s);
                }
                i += 1;
                inicio = i;
            }
            _ => i += 1,
        }
    }
    let s = preludio[inicio..].trim();
    if !s.is_empty() {
        out.push(s);
    }
    out
}

fn parse_seletor_complexo(s: &str) -> Option<SeletorComplexo> {
    let mut partes: Vec<(SeletorSimples, Option<Combinador>)> = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    let mut comb_pendente: Option<Combinador> = None;

    while i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
            if !partes.is_empty() && comb_pendente.is_none() {
                comb_pendente = Some(Combinador::Descendente);
            }
        }
        if i >= b.len() {
            break;
        }
        match b[i] {
            b'>' => { comb_pendente = Some(Combinador::Filho); i += 1; continue; }
            b'+' => { comb_pendente = Some(Combinador::IrmaoAdj); i += 1; continue; }
            b'~' => { comb_pendente = Some(Combinador::IrmaoGeral); i += 1; continue; }
            _ => {}
        }
        let mut simp = SeletorSimples::default();
        let inicio_simp = i;
        while i < b.len() {
            let c = b[i];
            if c.is_ascii_whitespace() || matches!(c, b'>' | b'+' | b'~') {
                break;
            }
            match c {
                b'#' => {
                    i += 1;
                    let st = i;
                    while i < b.len() && eh_ident_char(b[i]) { i += 1; }
                    simp.id = Some(s[st..i].to_string());
                }
                b'.' => {
                    i += 1;
                    let st = i;
                    while i < b.len() && eh_ident_char(b[i]) { i += 1; }
                    simp.classes.push(s[st..i].to_string());
                }
                b'[' => {
                    i += 1;
                    let st = i;
                    while i < b.len() && b[i] != b']' {
                        if b[i] == b'"' || b[i] == b'\'' { i = pular_string(b, i); } else { i += 1; }
                    }
                    let inner = s[st..i].trim();
                    if i < b.len() { i += 1; }
                    if let Some(a) = parse_seletor_attr(inner) {
                        simp.attrs.push(a);
                    }
                }
                b':' => {
                    i += 1;
                    if i < b.len() && b[i] == b':' {
                        // Ignora pseudo-elementos (::before, ::after, etc.) não suportados na fase atual
                        return None;
                    }
                    let st = i;
                    while i < b.len() && eh_ident_char(b[i]) { i += 1; }
                    let nome = s[st..i].to_ascii_lowercase();
                    let arg = if i < b.len() && b[i] == b'(' {
                        let a_st = i + 1;
                        let mut prof = 1usize;
                        i += 1;
                        while i < b.len() && prof > 0 {
                            if b[i] == b'(' { prof += 1; } else if b[i] == b')' { prof -= 1; }
                            i += 1;
                        }
                        Some(s[a_st..i.saturating_sub(1)].trim())
                    } else {
                        None
                    };
                    if let Some(pc) = parse_pseudo(&nome, arg) {
                        simp.pseudos.push(pc);
                    } else {
                        // Pseudo-classe desconhecida não deve casar falsamente
                        return None;
                    }
                }
                b'*' => {
                    simp.tag = Some("*".into());
                    i += 1;
                }
                _ => {
                    let st = i;
                    while i < b.len() && eh_ident_char(b[i]) { i += 1; }
                    if i > st {
                        simp.tag = Some(s[st..i].to_ascii_lowercase());
                    } else {
                        i += 1;
                    }
                }
            }
        }
        if i == inicio_simp {
            break;
        }
        if let Some(ult) = partes.last_mut() {
            ult.1 = Some(comb_pendente.unwrap_or(Combinador::Descendente));
        }
        comb_pendente = None;
        partes.push((simp, None));
    }

    if partes.is_empty() {
        return None;
    }
    let mut esp = Especificidade(0, 0, 0);
    for (p, _) in &partes {
        if p.id.is_some() { esp.0 += 1; }
        esp.1 += (p.classes.len() + p.attrs.len() + p.pseudos.len()) as u32;
        if let Some(ref t) = p.tag {
            if t != "*" { esp.2 += 1; }
        }
    }
    Some(SeletorComplexo { partes, especificidade: esp })
}

fn eh_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

fn parse_seletor_attr(s: &str) -> Option<SeletorAttr> {
    for op in ["^=", "$=", "*=", "~=", "="] {
        if let Some((k, v)) = s.split_once(op) {
            return Some(SeletorAttr {
                nome: k.trim().to_ascii_lowercase(),
                op: Some(op.to_string()),
                valor: Some(v.trim().trim_matches(&['"', '\''][..]).to_string()),
            });
        }
    }
    if !s.is_empty() {
        Some(SeletorAttr {
            nome: s.to_ascii_lowercase(),
            op: None,
            valor: None,
        })
    } else {
        None
    }
}

fn parse_pseudo(nome: &str, arg: Option<&str>) -> Option<PseudoClasse> {
    match nome {
        "hover" => Some(PseudoClasse::Hover),
        "focus" => Some(PseudoClasse::Focus),
        "active" => Some(PseudoClasse::Active),
        "checked" => Some(PseudoClasse::Checked),
        "disabled" => Some(PseudoClasse::Disabled),
        "first-child" => Some(PseudoClasse::FirstChild),
        "last-child" => Some(PseudoClasse::LastChild),
        "nth-child" => {
            let a = arg?.trim().to_ascii_lowercase();
            match a.as_str() {
                "odd" => Some(PseudoClasse::NthChild(2, 1)),
                "even" => Some(PseudoClasse::NthChild(2, 0)),
                _ => {
                    if let Ok(n) = a.parse::<i32>() {
                        Some(PseudoClasse::NthChild(0, n))
                    } else if let Some((l, r)) = a.split_once('n') {
                        let coef = match l.trim() {
                            "" | "+" => 1,
                            "-" => -1,
                            x => x.parse::<i32>().ok()?,
                        };
                        let off = if r.trim().is_empty() {
                            0
                        } else {
                            r.replace(' ', "").parse::<i32>().ok()?
                        };
                        Some(PseudoClasse::NthChild(coef, off))
                    } else {
                        None
                    }
                }
            }
        }
        "not" => {
            let inner = parse_seletor_complexo(arg?)?;
            Some(PseudoClasse::Not(Box::new(inner.partes.into_iter().next()?.0)))
        }
        _ => None,
    }
}

fn media_casa(query: &str, vp_w: f32, vp_h: f32) -> bool {
    let q = query.to_ascii_lowercase();
    for ramo in q.split(',') {
        let mut ok = true;
        for parte in ramo.split("and") {
            let p = parte.trim().trim_matches(&['(', ')'][..]).trim();
            if p.is_empty() || p == "all" || p == "screen" {
                continue;
            }
            if p == "print" {
                ok = false;
                break;
            }
            if let Some((k, v)) = p.split_once(':') {
                let kl = k.trim();
                let val = parse_comprimento(v.trim(), 16.0, 16.0, vp_w, vp_h).unwrap_or(0.0);
                match kl {
                    "min-width" => if vp_w < val { ok = false; },
                    "max-width" => if vp_w > val { ok = false; },
                    "min-height" => if vp_h < val { ok = false; },
                    "max-height" => if vp_h > val { ok = false; },
                    _ => {}
                }
            }
        }
        if ok {
            return true;
        }
    }
    false
}

pub fn parse_declaracoes(corpo: &str) -> Vec<Declaracao> {
    let mut out = Vec::new();
    let b = corpo.as_bytes();
    let mut i = 0;
    let mut inicio = 0;
    let mut prof_par = 0usize;
    while i <= b.len() {
        let fim = i == b.len();
        if !fim {
            match b[i] {
                b'"' | b'\'' => { i = pular_string(b, i); continue; }
                b'(' => { prof_par += 1; i += 1; continue; }
                b')' => { prof_par = prof_par.saturating_sub(1); i += 1; continue; }
                b';' if prof_par == 0 => {}
                _ => { i += 1; continue; }
            }
        }
        let trecho = corpo[inicio..i].trim();
        if let Some((k, v)) = trecho.split_once(':') {
            let prop = k.trim().to_ascii_lowercase();
            let mut val = v.trim().to_string();
            let mut importante = false;
            if let Some(pos) = val.to_ascii_lowercase().rfind("!important") {
                val = val[..pos].trim().to_string();
                importante = true;
            }
            if !prop.is_empty() && !val.is_empty() {
                out.push(Declaracao { prop, valor: val, importante });
            }
        }
        i += 1;
        inicio = i;
    }
    out
}

fn resolver_vars(valor: &str, vars: &HashMap<String, String>) -> String {
    if !valor.contains("var(") {
        return valor.to_string();
    }
    let mut out = valor.to_string();
    for _ in 0..5 {
        let Some(pos) = out.find("var(") else { break };
        let (fim_abs, subst) = {
            let resto = &out[pos + 4..];
            let mut prof = 1usize;
            let mut fim_rel = 0;
            for (idx, ch) in resto.char_indices() {
                if ch == '(' { prof += 1; } else if ch == ')' {
                    prof -= 1;
                    if prof == 0 { fim_rel = idx; break; }
                }
            }
            if prof != 0 {
                break;
            }
            let inner = resto[..fim_rel].trim();
            let (nome, fallback) = match inner.split_once(',') {
                Some((n, fb)) => (n.trim(), Some(fb.trim())),
                None => (inner, None),
            };
            let subst = vars
                .get(nome)
                .map(|s| s.as_str())
                .or(fallback)
                .unwrap_or("")
                .to_string();
            (pos + 4 + fim_rel + 1, subst)
        };
        out.replace_range(pos..fim_abs, &subst);
    }
    out
}

pub fn aplicar_declaracao(
    est: &mut EstiloComputado,
    prop: &str,
    valor: &str,
    em_fs: f32,
    root_fs: f32,
    vp_w: f32,
    vp_h: f32,
) {
    let vl = valor.trim().to_ascii_lowercase();
    match prop {
        "display" => {
            est.display = match vl.as_str() {
                "none" => Display::None,
                "block" => Display::Block,
                "inline" => Display::Inline,
                "inline-block" => Display::InlineBlock,
                "flex" => Display::Flex,
                "inline-flex" => Display::InlineFlex,
                "grid" | "inline-grid" => Display::Grid,
                "table" => Display::Table,
                "table-header-group" => Display::TableHeaderGroup,
                "table-row-group" => Display::TableRowGroup,
                "table-footer-group" => Display::TableFooterGroup,
                "table-row" => Display::TableRow,
                "table-cell" => Display::TableCell,
                _ => est.display,
            };
        }
        "position" => {
            est.position = match vl.as_str() {
                "relative" => Position::Relative,
                "absolute" => Position::Absolute,
                "fixed" => Position::Fixed,
                "sticky" => Position::Sticky,
                _ => Position::Static,
            };
        }
        "color" => {
            if let Some(c) = parse_cor(valor) { est.color = c; }
        }
        "background-color" => {
            if let Some(c) = parse_cor(valor) { est.background_color = c; }
        }
        "background" => {
            if vl == "none" || vl == "transparent" {
                est.background_color = Cor::TRANSPARENTE;
            } else {
                for tok in dividir_espacos_fora_paren(valor) {
                    if let Some(c) = parse_cor(tok) {
                        est.background_color = c;
                        break;
                    }
                }
            }
        }
        "font" => parse_font_shorthand(est, valor, em_fs, root_fs, vp_w, vp_h),
        "font-family" => {
            est.font_family = valor
                .split(',')
                .next()
                .unwrap_or("Segoe UI")
                .trim()
                .trim_matches(&['"', '\''][..])
                .to_string();
        }
        "font-size" => {
            if let Some(px) = parse_font_size(&vl, em_fs, root_fs, vp_w, vp_h) {
                est.font_size = px;
            }
        }
        "font-weight" => {
            est.font_weight = match vl.as_str() {
                "bold" | "bolder" => 700,
                "normal" => 400,
                "lighter" => 300,
                _ => vl.parse::<u16>().unwrap_or(est.font_weight),
            };
        }
        "font-style" => {
            est.font_italic = matches!(vl.as_str(), "italic" | "oblique");
        }
        "text-decoration" | "text-decoration-line" => {
            est.text_underline = vl.contains("underline");
        }
        "line-height" => {
            if vl == "normal" {
                est.line_height = 1.4;
            } else if let Ok(n) = vl.parse::<f32>() {
                est.line_height = n.max(0.8);
            } else if let Some(px) = parse_comprimento(&vl, em_fs, root_fs, vp_w, vp_h) {
                est.line_height = (px / est.font_size.max(1.0)).max(0.8);
            }
        }
        "text-align" => {
            est.text_align = match vl.as_str() {
                "center" => TextAlign::Center,
                "right" | "end" => TextAlign::Right,
                _ => TextAlign::Left,
            };
        }
        "white-space" => {
            est.white_space = match vl.as_str() {
                "nowrap" => WhiteSpace::Nowrap,
                "pre" => WhiteSpace::Pre,
                "pre-wrap" | "pre-line" => WhiteSpace::PreWrap,
                _ => WhiteSpace::Normal,
            };
        }
        "overflow" => {
            let o = parse_overflow(&vl);
            est.overflow_x = o;
            est.overflow_y = o;
        }
        "overflow-x" => est.overflow_x = parse_overflow(&vl),
        "overflow-y" => est.overflow_y = parse_overflow(&vl),
        "margin" => {
            let toks = dividir_espacos_fora_paren(&vl);
            let vals = expandir_4_lados(&toks);
            for i in 0..4 {
                if vals[i] == "auto" {
                    est.margin_auto[i] = true;
                    est.margin[i] = 0.0;
                } else if let Some(px) = parse_comprimento(vals[i], em_fs, root_fs, vp_w, vp_h) {
                    est.margin_auto[i] = false;
                    est.margin[i] = px;
                }
            }
        }
        "margin-top" => set_margin_lado(est, 0, &vl, em_fs, root_fs, vp_w, vp_h),
        "margin-right" => set_margin_lado(est, 1, &vl, em_fs, root_fs, vp_w, vp_h),
        "margin-bottom" => set_margin_lado(est, 2, &vl, em_fs, root_fs, vp_w, vp_h),
        "margin-left" => set_margin_lado(est, 3, &vl, em_fs, root_fs, vp_w, vp_h),
        "padding" => {
            let toks = dividir_espacos_fora_paren(&vl);
            let vals = expandir_4_lados(&toks);
            for i in 0..4 {
                if let Some(px) = parse_comprimento(vals[i], em_fs, root_fs, vp_w, vp_h) {
                    est.padding[i] = px.max(0.0);
                }
            }
        }
        "padding-top" => if let Some(px) = parse_comprimento(&vl, em_fs, root_fs, vp_w, vp_h) { est.padding[0] = px.max(0.0); },
        "padding-right" => if let Some(px) = parse_comprimento(&vl, em_fs, root_fs, vp_w, vp_h) { est.padding[1] = px.max(0.0); },
        "padding-bottom" => if let Some(px) = parse_comprimento(&vl, em_fs, root_fs, vp_w, vp_h) { est.padding[2] = px.max(0.0); },
        "padding-left" => if let Some(px) = parse_comprimento(&vl, em_fs, root_fs, vp_w, vp_h) { est.padding[3] = px.max(0.0); },
        "border" => parse_border_lado(est, None, valor, em_fs, root_fs, vp_w, vp_h),
        "border-top" => parse_border_lado(est, Some(0), valor, em_fs, root_fs, vp_w, vp_h),
        "border-right" => parse_border_lado(est, Some(1), valor, em_fs, root_fs, vp_w, vp_h),
        "border-bottom" => parse_border_lado(est, Some(2), valor, em_fs, root_fs, vp_w, vp_h),
        "border-left" => parse_border_lado(est, Some(3), valor, em_fs, root_fs, vp_w, vp_h),
        "border-width" => {
            let toks = dividir_espacos_fora_paren(&vl);
            let vals = expandir_4_lados(&toks);
            for i in 0..4 {
                if let Some(px) = parse_comprimento(vals[i], em_fs, root_fs, vp_w, vp_h) {
                    est.border_width[i] = px.max(0.0);
                }
            }
        }
        "border-color" => {
            if let Some(c) = parse_cor(valor) {
                est.border_color = [c; 4];
            }
        }
        "border-radius" => {
            if let Some(px) = parse_comprimento(dividir_espacos_fora_paren(&vl).first().copied().unwrap_or(""), em_fs, root_fs, vp_w, vp_h) {
                est.border_radius = px.max(0.0);
            }
        }
        "border-collapse" => {
            est.border_collapse = if vl == "collapse" { BorderCollapse::Collapse } else { BorderCollapse::Separate };
        }
        "box-sizing" => {
            est.box_sizing = if vl == "border-box" { BoxSizing::BorderBox } else { BoxSizing::ContentBox };
        }
        "width" => est.width = parse_dimensao(&vl, em_fs, root_fs, vp_w, vp_h),
        "height" => est.height = parse_dimensao(&vl, em_fs, root_fs, vp_w, vp_h),
        "min-width" => est.min_width = parse_dimensao(&vl, em_fs, root_fs, vp_w, vp_h),
        "max-width" => est.max_width = parse_dimensao(&vl, em_fs, root_fs, vp_w, vp_h),
        "min-height" => est.min_height = parse_dimensao(&vl, em_fs, root_fs, vp_w, vp_h),
        "max-height" => est.max_height = parse_dimensao(&vl, em_fs, root_fs, vp_w, vp_h),
        "top" => est.top = parse_dimensao(&vl, em_fs, root_fs, vp_w, vp_h),
        "right" => est.right = parse_dimensao(&vl, em_fs, root_fs, vp_w, vp_h),
        "bottom" => est.bottom = parse_dimensao(&vl, em_fs, root_fs, vp_w, vp_h),
        "left" => est.left = parse_dimensao(&vl, em_fs, root_fs, vp_w, vp_h),
        "flex-direction" => {
            est.flex_direction = match vl.as_str() {
                "column" => FlexDirection::Column,
                "row-reverse" => FlexDirection::RowReverse,
                "column-reverse" => FlexDirection::ColumnReverse,
                _ => FlexDirection::Row,
            };
        }
        "flex-wrap" => {
            est.flex_wrap = if vl.starts_with("wrap") { FlexWrap::Wrap } else { FlexWrap::NoWrap };
        }
        "flex-flow" => {
            for t in dividir_espacos_fora_paren(&vl) {
                match t {
                    "column" => est.flex_direction = FlexDirection::Column,
                    "row" => est.flex_direction = FlexDirection::Row,
                    "wrap" => est.flex_wrap = FlexWrap::Wrap,
                    "nowrap" => est.flex_wrap = FlexWrap::NoWrap,
                    _ => {}
                }
            }
        }
        "justify-content" => {
            est.justify_content = match vl.as_str() {
                "center" => JustifyContent::Center,
                "flex-end" | "end" | "right" => JustifyContent::End,
                "space-between" => JustifyContent::SpaceBetween,
                "space-around" => JustifyContent::SpaceAround,
                "space-evenly" => JustifyContent::SpaceEvenly,
                _ => JustifyContent::Start,
            };
        }
        "align-items" => {
            est.align_items = match vl.as_str() {
                "center" => AlignItems::Center,
                "flex-start" | "start" => AlignItems::Start,
                "flex-end" | "end" => AlignItems::End,
                _ => AlignItems::Stretch,
            };
        }
        "flex" => {
            let toks = dividir_espacos_fora_paren(&vl);
            if toks.len() == 1 {
                match toks[0] {
                    "none" => { est.flex_grow = 0.0; est.flex_shrink = 0.0; est.flex_basis = Dimensao::Auto; }
                    "auto" => { est.flex_grow = 1.0; est.flex_shrink = 1.0; est.flex_basis = Dimensao::Auto; }
                    x => if let Ok(g) = x.parse::<f32>() { est.flex_grow = g; est.flex_shrink = 1.0; est.flex_basis = Dimensao::Px(0.0); },
                }
            } else {
                if let Some(g) = toks.first().and_then(|s| s.parse::<f32>().ok()) { est.flex_grow = g; }
                if let Some(sh) = toks.get(1).and_then(|s| s.parse::<f32>().ok()) { est.flex_shrink = sh; }
                if let Some(b) = toks.get(2) { est.flex_basis = parse_dimensao(b, em_fs, root_fs, vp_w, vp_h); }
            }
        }
        "flex-grow" => if let Ok(g) = vl.parse::<f32>() { est.flex_grow = g; },
        "flex-shrink" => if let Ok(s) = vl.parse::<f32>() { est.flex_shrink = s; },
        "flex-basis" => est.flex_basis = parse_dimensao(&vl, em_fs, root_fs, vp_w, vp_h),
        "gap" => {
            let toks = dividir_espacos_fora_paren(&vl);
            let r = toks.first().and_then(|s| parse_comprimento(s, em_fs, root_fs, vp_w, vp_h)).unwrap_or(0.0);
            let c = toks.get(1).and_then(|s| parse_comprimento(s, em_fs, root_fs, vp_w, vp_h)).unwrap_or(r);
            est.row_gap = r.max(0.0);
            est.col_gap = c.max(0.0);
        }
        "row-gap" => if let Some(px) = parse_comprimento(&vl, em_fs, root_fs, vp_w, vp_h) { est.row_gap = px.max(0.0); },
        "column-gap" => if let Some(px) = parse_comprimento(&vl, em_fs, root_fs, vp_w, vp_h) { est.col_gap = px.max(0.0); },
        "grid-template-columns" => est.grid_template_columns = valor.trim().to_string(),
        "grid-template-rows" => est.grid_template_rows = valor.trim().to_string(),
        "grid-column" => est.grid_column = valor.trim().to_string(),
        "grid-row" => est.grid_row = valor.trim().to_string(),
        "z-index" => if let Ok(z) = vl.parse::<i32>() { est.z_index = z; },
        "visibility" => est.visibility_hidden = vl == "hidden",
        "opacity" => if let Ok(o) = vl.parse::<f32>() { est.opacity = o.clamp(0.0, 1.0); },
        _ => {}
    }
}

fn parse_font_shorthand(
    est: &mut EstiloComputado,
    valor: &str,
    em_fs: f32,
    root_fs: f32,
    vp_w: f32,
    vp_h: f32,
) {
    let toks = dividir_espacos_fora_paren(valor);
    let mut size_idx = None;
    for (i, t) in toks.iter().enumerate() {
        let tl = t.to_ascii_lowercase();
        if tl == "italic" || tl == "oblique" {
            est.font_italic = true;
        } else if tl == "bold" || tl == "bolder" {
            est.font_weight = 700;
        } else if matches!(tl.as_str(), "100" | "200" | "300" | "400" | "500" | "600" | "700" | "800" | "900") {
            est.font_weight = tl.parse().unwrap_or(400);
        } else if tl.as_bytes().first().is_some_and(|b| b.is_ascii_digit() || *b == b'.') {
            if let Some((sz, lh)) = tl.split_once('/') {
                if let Some(px) = parse_font_size(sz, em_fs, root_fs, vp_w, vp_h) {
                    est.font_size = px;
                }
                if let Ok(n) = lh.parse::<f32>() {
                    est.line_height = n.max(0.8);
                } else if let Some(px) = parse_comprimento(lh, est.font_size, root_fs, vp_w, vp_h) {
                    est.line_height = (px / est.font_size.max(1.0)).max(0.8);
                }
                size_idx = Some(i);
                break;
            } else if let Some(px) = parse_font_size(&tl, em_fs, root_fs, vp_w, vp_h) {
                est.font_size = px;
                size_idx = Some(i);
                break;
            }
        }
    }
    if let Some(i) = size_idx {
        if i + 1 < toks.len() {
            let fam = toks[i + 1..].join(" ");
            est.font_family = fam
                .split(',')
                .next()
                .unwrap_or("Segoe UI")
                .trim()
                .trim_matches(&['"', '\''][..])
                .to_string();
        }
    }
}

fn parse_overflow(v: &str) -> Overflow {
    match v {
        "hidden" | "clip" => Overflow::Hidden,
        "scroll" => Overflow::Scroll,
        "auto" => Overflow::Auto,
        _ => Overflow::Visible,
    }
}

fn set_margin_lado(est: &mut EstiloComputado, lado: usize, vl: &str, em_fs: f32, root_fs: f32, vp_w: f32, vp_h: f32) {
    if vl == "auto" {
        est.margin_auto[lado] = true;
        est.margin[lado] = 0.0;
    } else if let Some(px) = parse_comprimento(vl, em_fs, root_fs, vp_w, vp_h) {
        est.margin_auto[lado] = false;
        est.margin[lado] = px;
    }
}

fn parse_border_lado(
    est: &mut EstiloComputado,
    lado: Option<usize>,
    valor: &str,
    em_fs: f32,
    root_fs: f32,
    vp_w: f32,
    vp_h: f32,
) {
    let vl = valor.trim().to_ascii_lowercase();
    let (mut w, mut c) = (0.0f32, Cor::PRETO);
    if vl != "none" && vl != "0" {
        let mut tem_largura = false;
        for tok in dividir_espacos_fora_paren(valor) {
            let tl = tok.to_ascii_lowercase();
            if tl == "none" || tl == "hidden" {
                w = 0.0;
                break;
            } else if matches!(tl.as_str(), "solid" | "dashed" | "dotted" | "double") {
                if !tem_largura { w = 1.0; }
            } else if tl == "thin" { w = 1.0; tem_largura = true; }
            else if tl == "medium" { w = 2.0; tem_largura = true; }
            else if tl == "thick" { w = 4.0; tem_largura = true; }
            else if let Some(px) = parse_comprimento(&tl, em_fs, root_fs, vp_w, vp_h) {
                w = px.max(0.0);
                tem_largura = true;
            } else if let Some(cor) = parse_cor(tok) {
                c = cor;
            }
        }
    }
    match lado {
        Some(i) => { est.border_width[i] = w; est.border_color[i] = c; }
        None => { est.border_width = [w; 4]; est.border_color = [c; 4]; }
    }
}

fn expandir_4_lados<'a>(toks: &[&'a str]) -> [&'a str; 4] {
    match toks.len() {
        0 => ["0", "0", "0", "0"],
        1 => [toks[0], toks[0], toks[0], toks[0]],
        2 => [toks[0], toks[1], toks[0], toks[1]],
        3 => [toks[0], toks[1], toks[2], toks[1]],
        _ => [toks[0], toks[1], toks[2], toks[3]],
    }
}

fn dividir_espacos_fora_paren(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() { i += 1; }
        if i >= b.len() { break; }
        let st = i;
        let mut prof = 0usize;
        while i < b.len() && (prof > 0 || !b[i].is_ascii_whitespace()) {
            match b[i] {
                b'"' | b'\'' => { i = pular_string(b, i); continue; }
                b'(' => prof += 1,
                b')' => prof = prof.saturating_sub(1),
                _ => {}
            }
            i += 1;
        }
        out.push(&s[st..i]);
    }
    out
}

pub fn parse_font_size(v: &str, em_fs: f32, root_fs: f32, vp_w: f32, vp_h: f32) -> Option<f32> {
    match v {
        "xx-small" => Some(9.0),
        "x-small" => Some(10.0),
        "small" => Some(13.0),
        "medium" => Some(16.0),
        "large" => Some(18.0),
        "x-large" => Some(24.0),
        "xx-large" => Some(32.0),
        "smaller" => Some(em_fs * 0.85),
        "larger" => Some(em_fs * 1.2),
        _ => {
            if let Some(p) = v.strip_suffix('%') {
                p.parse::<f32>().ok().map(|x| em_fs * x / 100.0)
            } else {
                parse_comprimento(v, em_fs, root_fs, vp_w, vp_h)
            }
        }
    }
}

pub fn parse_dimensao(v: &str, em_fs: f32, root_fs: f32, vp_w: f32, vp_h: f32) -> Dimensao {
    let vl = v.trim();
    if vl == "auto" || vl == "none" || vl == "initial" {
        return Dimensao::Auto;
    }
    if let Some(p) = vl.strip_suffix('%') {
        if let Ok(x) = p.trim().parse::<f32>() {
            return Dimensao::Pct(x);
        }
    }
    parse_comprimento(vl, em_fs, root_fs, vp_w, vp_h)
        .map(Dimensao::Px)
        .unwrap_or(Dimensao::Auto)
}

pub fn parse_comprimento(v: &str, em_fs: f32, root_fs: f32, vp_w: f32, vp_h: f32) -> Option<f32> {
    let s = v.trim().to_ascii_lowercase();
    if s == "0" {
        return Some(0.0);
    }
    if let Some(inner) = s.strip_prefix("calc(").and_then(|r| r.strip_suffix(')')) {
        return eval_calc(inner, em_fs, root_fs, vp_w, vp_h);
    }
    if let Some(n) = s.strip_suffix("px") { return n.trim().parse().ok(); }
    if let Some(n) = s.strip_suffix("pt") { return n.trim().parse::<f32>().ok().map(|x| x * (4.0 / 3.0)); }
    if let Some(n) = s.strip_suffix("rem") { return n.trim().parse::<f32>().ok().map(|x| x * root_fs); }
    if let Some(n) = s.strip_suffix("em") { return n.trim().parse::<f32>().ok().map(|x| x * em_fs); }
    if let Some(n) = s.strip_suffix("vw") { return n.trim().parse::<f32>().ok().map(|x| x * vp_w / 100.0); }
    if let Some(n) = s.strip_suffix("vh") { return n.trim().parse::<f32>().ok().map(|x| x * vp_h / 100.0); }
    if let Some(n) = s.strip_suffix("ch") { return n.trim().parse::<f32>().ok().map(|x| x * em_fs * 0.55); }
    s.parse::<f32>().ok()
}

fn eval_calc(expr: &str, em_fs: f32, root_fs: f32, vp_w: f32, vp_h: f32) -> Option<f32> {
    let mut soma = 0.0f32;
    let mut sinal = 1.0f32;
    for tok in expr.split_ascii_whitespace() {
        match tok {
            "+" => sinal = 1.0,
            "-" => sinal = -1.0,
            _ => {
                if let Some(v) = parse_comprimento(tok, em_fs, root_fs, vp_w, vp_h) {
                    soma += sinal * v;
                }
            }
        }
    }
    Some(soma)
}

pub fn parse_cor(s: &str) -> Option<Cor> {
    let vl = s.trim().to_ascii_lowercase();
    if let Some(h) = vl.strip_prefix('#') {
        return match h.len() {
            3 => {
                let r = u8::from_str_radix(&h[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&h[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&h[2..3], 16).ok()? * 17;
                Some(Cor::rgb(r, g, b))
            }
            6 => {
                let r = u8::from_str_radix(&h[0..2], 16).ok()?;
                let g = u8::from_str_radix(&h[2..4], 16).ok()?;
                let b = u8::from_str_radix(&h[4..6], 16).ok()?;
                Some(Cor::rgb(r, g, b))
            }
            8 => {
                let r = u8::from_str_radix(&h[0..2], 16).ok()?;
                let g = u8::from_str_radix(&h[2..4], 16).ok()?;
                let b = u8::from_str_radix(&h[4..6], 16).ok()?;
                let a = u8::from_str_radix(&h[6..8], 16).ok()?;
                Some(Cor { r, g, b, a })
            }
            _ => None,
        };
    }
    if let Some(inner) = vl.strip_prefix("rgb(").or_else(|| vl.strip_prefix("rgba(")).and_then(|r| r.strip_suffix(')')) {
        let partes: Vec<&str> = inner.split(&[',', '/'][..]).flat_map(|p| p.split_ascii_whitespace()).filter(|p| !p.is_empty()).collect();
        if partes.len() >= 3 {
            let r = partes[0].parse::<f32>().ok()?.clamp(0.0, 255.0) as u8;
            let g = partes[1].parse::<f32>().ok()?.clamp(0.0, 255.0) as u8;
            let b = partes[2].parse::<f32>().ok()?.clamp(0.0, 255.0) as u8;
            let a = if let Some(ap) = partes.get(3) {
                (ap.parse::<f32>().ok()?.clamp(0.0, 1.0) * 255.0) as u8
            } else {
                255
            };
            return Some(Cor { r, g, b, a });
        }
    }
    match vl.as_str() {
        "transparent" => Some(Cor::TRANSPARENTE),
        "black" => Some(Cor::rgb(0, 0, 0)),
        "white" => Some(Cor::rgb(255, 255, 255)),
        "red" => Some(Cor::rgb(255, 0, 0)),
        "green" => Some(Cor::rgb(0, 128, 0)),
        "blue" => Some(Cor::rgb(0, 0, 255)),
        "gray" | "grey" => Some(Cor::rgb(128, 128, 128)),
        "lightgray" | "lightgrey" => Some(Cor::rgb(211, 211, 211)),
        "darkgray" | "darkgrey" => Some(Cor::rgb(169, 169, 169)),
        "silver" => Some(Cor::rgb(192, 192, 192)),
        "navy" => Some(Cor::rgb(0, 0, 128)),
        "teal" => Some(Cor::rgb(0, 128, 128)),
        "orange" => Some(Cor::rgb(255, 165, 0)),
        "yellow" => Some(Cor::rgb(255, 255, 0)),
        "purple" => Some(Cor::rgb(128, 0, 128)),
        "brown" => Some(Cor::rgb(165, 42, 42)),
        "darkred" => Some(Cor::rgb(139, 0, 0)),
        "darkgreen" => Some(Cor::rgb(0, 100, 0)),
        "darkblue" => Some(Cor::rgb(0, 0, 139)),
        "whitesmoke" => Some(Cor::rgb(245, 245, 245)),
        _ => None,
    }
}
