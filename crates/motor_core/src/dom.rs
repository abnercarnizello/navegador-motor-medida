//! Árvore DOM em arena com parser HTML5 via html5ever (documento e fragmentos).

use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::tree_builder::{ElementFlags, NodeOrText, QuirksMode, TreeSink};
use html5ever::{parse_document, parse_fragment, Attribute, ParseOpts, QualName};
use markup5ever::{local_name, namespace_url, ns};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NoId(pub usize);

#[derive(Clone, Debug)]
pub struct DadosElemento {
    pub tag: String,
    pub atributos: Vec<(String, String)>,
    pub id_cache: Option<String>,
    pub classes_cache: Vec<String>,
    pub valor_input: Option<String>,
    pub checked: Option<bool>,
    pub selected: Option<bool>,
    pub scroll_top: f32,
    pub scroll_left: f32,
    pub sujo_valor: bool,
}

impl DadosElemento {
    pub fn novo(tag: String, atributos: Vec<(String, String)>) -> Self {
        let mut d = Self {
            tag: tag.to_ascii_lowercase(),
            atributos: Vec::with_capacity(atributos.len()),
            id_cache: None,
            classes_cache: Vec::new(),
            valor_input: None,
            checked: None,
            selected: None,
            scroll_top: 0.0,
            scroll_left: 0.0,
            sujo_valor: false,
        };
        for (k, v) in atributos {
            d.definir_attr_raw(k.to_ascii_lowercase(), v);
        }
        d
    }

    pub fn obter_attr(&self, nome: &str) -> Option<&str> {
        let n = nome.to_ascii_lowercase();
        self.atributos.iter().find(|(k, _)| *k == n).map(|(_, v)| v.as_str())
    }

    pub fn tem_attr(&self, nome: &str) -> bool {
        let n = nome.to_ascii_lowercase();
        self.atributos.iter().any(|(k, _)| *k == n)
    }

    pub fn definir_attr_raw(&mut self, nome_lower: String, valor: String) {
        if let Some((_, v)) = self.atributos.iter_mut().find(|(k, _)| *k == nome_lower) {
            *v = valor.clone();
        } else {
            self.atributos.push((nome_lower.clone(), valor.clone()));
        }
        match nome_lower.as_str() {
            "id" => {
                self.id_cache = if valor.is_empty() { None } else { Some(valor) };
            }
            "class" => {
                self.classes_cache = valor
                    .split_ascii_whitespace()
                    .map(|s| s.to_string())
                    .collect();
            }
            "value" if !self.sujo_valor => {
                self.valor_input = Some(valor);
            }
            "checked" => {
                self.checked = Some(true);
            }
            "selected" => {
                self.selected = Some(true);
            }
            _ => {}
        }
    }

    pub fn remover_attr_raw(&mut self, nome_lower: &str) {
        self.atributos.retain(|(k, _)| k != nome_lower);
        match nome_lower {
            "id" => self.id_cache = None,
            "class" => self.classes_cache.clear(),
            "checked" => self.checked = Some(false),
            "selected" => self.selected = Some(false),
            _ => {}
        }
    }

    pub fn tem_classe(&self, classe: &str) -> bool {
        self.classes_cache.iter().any(|c| c == classe)
    }

    pub fn input_type(&self) -> &str {
        self.obter_attr("type").unwrap_or("text")
    }

    pub fn esta_desabilitado(&self) -> bool {
        self.tem_attr("disabled")
    }

    pub fn esta_checked(&self) -> bool {
        self.checked.unwrap_or_else(|| self.tem_attr("checked"))
    }

    pub fn esta_selected(&self) -> bool {
        self.selected.unwrap_or_else(|| self.tem_attr("selected"))
    }
}

#[derive(Clone, Debug)]
pub enum TipoNo {
    Document,
    DocumentFragment,
    Element(DadosElemento),
    Text(String),
    Comment(String),
}

#[derive(Clone, Debug)]
pub struct No {
    pub id: NoId,
    pub tipo: TipoNo,
    pub pai: Option<NoId>,
    pub filhos: Vec<NoId>,
}

impl No {
    pub fn elem(&self) -> Option<&DadosElemento> {
        match &self.tipo {
            TipoNo::Element(e) => Some(e),
            _ => None,
        }
    }

    pub fn elem_mut(&mut self) -> Option<&mut DadosElemento> {
        match &mut self.tipo {
            TipoNo::Element(e) => Some(e),
            _ => None,
        }
    }

    pub fn tag(&self) -> Option<&str> {
        self.elem().map(|e| e.tag.as_str())
    }
}

#[derive(Clone, Debug)]
pub struct Documento {
    pub nos: Vec<No>,
    pub indice_id: HashMap<String, NoId>,
    pub sujo_estilo: bool,
    pub sujo_layout: bool,
    pub geracao_dom: u64,
    pub foco: Option<NoId>,
    pub hover: Option<NoId>,
    pub ativo: Option<NoId>,
    pub select_aberto: Option<NoId>,
    pub titulo_override: Option<String>,
    pub quirks_mode: QuirksMode,
}

impl Default for Documento {
    fn default() -> Self {
        Self::novo()
    }
}

impl Documento {
    pub fn novo() -> Self {
        let raiz = No {
            id: NoId(0),
            tipo: TipoNo::Document,
            pai: None,
            filhos: Vec::new(),
        };
        Self {
            nos: vec![raiz],
            indice_id: HashMap::new(),
            sujo_estilo: true,
            sujo_layout: true,
            geracao_dom: 1,
            foco: None,
            hover: None,
            ativo: None,
            select_aberto: None,
            titulo_override: None,
            quirks_mode: QuirksMode::NoQuirks,
        }
    }

    pub fn raiz(&self) -> NoId {
        NoId(0)
    }

    pub fn marcar_sujo(&mut self, estilo: bool) {
        if estilo {
            self.sujo_estilo = true;
        }
        self.sujo_layout = true;
        self.geracao_dom = self.geracao_dom.wrapping_add(1);
    }

    pub fn parse_html(html: &str) -> Self {
        let sink = ArenaSink::novo(Documento::novo());
        let opts = ParseOpts::default();
        parse_document(sink, opts).one(html)
    }

    pub fn parse_fragmento(&mut self, contexto_tag: &str, html: &str) -> Vec<NoId> {
        let doc_temp = Documento::novo();
        let sink = ArenaSink::novo(doc_temp);
        let qn = QualName::new(None, ns!(html), markup5ever::LocalName::from(contexto_tag.to_ascii_lowercase()));
        let frag_doc = parse_fragment(sink, ParseOpts::default(), qn, Vec::new()).one(html);
        // parse_fragment coloca os filhos sob o primeiro filho <html> da raiz
        let raiz_frag = frag_doc.nos[0]
            .filhos
            .first()
            .copied()
            .unwrap_or(NoId(0));
        let filhos_temp = frag_doc.nos[raiz_frag.0].filhos.clone();
        let mut saida = Vec::with_capacity(filhos_temp.len());
        for tid in filhos_temp {
            let novo = self.importar_subarvore(&frag_doc, tid);
            saida.push(novo);
        }
        saida
    }

    fn importar_subarvore(&mut self, origem: &Documento, id: NoId) -> NoId {
        let src = &origem.nos[id.0];
        let tipo = src.tipo.clone();
        let novo_id = self.criar_no(tipo);
        for &filho in &src.filhos {
            let f_novo = self.importar_subarvore(origem, filho);
            self.append_child(novo_id, f_novo);
        }
        novo_id
    }

    pub fn criar_no(&mut self, tipo: TipoNo) -> NoId {
        let id = NoId(self.nos.len());
        if let TipoNo::Element(ref e) = tipo {
            if let Some(ref elem_id) = e.id_cache {
                // Será indexado quando anexado à árvore conectada (ou consultado diretamente)
                let _ = elem_id;
            }
        }
        self.nos.push(No {
            id,
            tipo,
            pai: None,
            filhos: Vec::new(),
        });
        id
    }

    pub fn criar_elemento(&mut self, tag: &str, atributos: Vec<(String, String)>) -> NoId {
        self.criar_no(TipoNo::Element(DadosElemento::novo(tag.to_string(), atributos)))
    }

    pub fn criar_texto(&mut self, texto: &str) -> NoId {
        self.criar_no(TipoNo::Text(texto.to_string()))
    }

    pub fn criar_fragmento(&mut self) -> NoId {
        self.criar_no(TipoNo::DocumentFragment)
    }

    pub fn criar_comentario(&mut self, texto: &str) -> NoId {
        self.criar_no(TipoNo::Comment(texto.to_string()))
    }

    pub fn esta_conectado(&self, mut id: NoId) -> bool {
        let mut guard = 0;
        while guard < self.nos.len() {
            if id.0 == 0 {
                return true;
            }
            match self.nos.get(id.0).and_then(|n| n.pai) {
                Some(p) => id = p,
                None => return false,
            }
            guard += 1;
        }
        false
    }

    fn indexar_subarvore_ids(&mut self, id: NoId) {
        let (id_opt, filhos) = {
            let n = &self.nos[id.0];
            (n.elem().and_then(|e| e.id_cache.clone()), n.filhos.clone())
        };
        if let Some(eid) = id_opt {
            self.indice_id.entry(eid).or_insert(id);
        }
        for f in filhos {
            self.indexar_subarvore_ids(f);
        }
    }

    fn desindexar_subarvore_ids(&mut self, id: NoId) {
        let (id_opt, filhos) = {
            let n = &self.nos[id.0];
            (n.elem().and_then(|e| e.id_cache.clone()), n.filhos.clone())
        };
        if let Some(eid) = id_opt {
            if self.indice_id.get(&eid) == Some(&id) {
                self.indice_id.remove(&eid);
            }
        }
        for f in filhos {
            self.desindexar_subarvore_ids(f);
        }
    }

    pub fn reconstruir_indice_ids(&mut self) {
        self.indice_id.clear();
        self.indexar_subarvore_ids(NoId(0));
    }

    pub fn append_child(&mut self, pai: NoId, filho: NoId) -> NoId {
        if pai == filho {
            return filho;
        }
        // Expande DocumentFragment
        let eh_frag = matches!(self.nos.get(filho.0).map(|n| &n.tipo), Some(TipoNo::DocumentFragment));
        if eh_frag {
            let filhos = std::mem::take(&mut self.nos[filho.0].filhos);
            for f in filhos {
                self.nos[f.0].pai = None;
                self.append_child(pai, f);
            }
            return filho;
        }
        if let Some(pai_antigo) = self.nos[filho.0].pai.take() {
            if self.esta_conectado(pai_antigo) {
                self.desindexar_subarvore_ids(filho);
            }
            self.nos[pai_antigo.0].filhos.retain(|&c| c != filho);
        }
        self.nos[filho.0].pai = Some(pai);
        self.nos[pai.0].filhos.push(filho);
        if self.esta_conectado(pai) {
            self.indexar_subarvore_ids(filho);
            self.marcar_sujo(true);
        }
        filho
    }

    pub fn insert_before(&mut self, pai: NoId, novo: NoId, referencia: Option<NoId>) -> NoId {
        let Some(ref_id) = referencia else {
            return self.append_child(pai, novo);
        };
        if ref_id == novo {
            return novo;
        }
        let eh_frag = matches!(self.nos.get(novo.0).map(|n| &n.tipo), Some(TipoNo::DocumentFragment));
        if eh_frag {
            let filhos = std::mem::take(&mut self.nos[novo.0].filhos);
            for f in filhos {
                self.nos[f.0].pai = None;
                self.insert_before(pai, f, Some(ref_id));
            }
            return novo;
        }
        if let Some(pai_antigo) = self.nos[novo.0].pai.take() {
            if self.esta_conectado(pai_antigo) {
                self.desindexar_subarvore_ids(novo);
            }
            self.nos[pai_antigo.0].filhos.retain(|&c| c != novo);
        }
        self.nos[novo.0].pai = Some(pai);
        if let Some(pos) = self.nos[pai.0].filhos.iter().position(|&c| c == ref_id) {
            self.nos[pai.0].filhos.insert(pos, novo);
        } else {
            self.nos[pai.0].filhos.push(novo);
        }
        if self.esta_conectado(pai) {
            self.indexar_subarvore_ids(novo);
            self.marcar_sujo(true);
        }
        novo
    }

    pub fn prepend_child(&mut self, pai: NoId, novo: NoId) -> NoId {
        let primeiro = self.nos[pai.0].filhos.first().copied();
        self.insert_before(pai, novo, primeiro)
    }

    pub fn remove_child(&mut self, pai: NoId, filho: NoId) -> Option<NoId> {
        let pos = self.nos.get(pai.0)?.filhos.iter().position(|&c| c == filho)?;
        let conectado = self.esta_conectado(pai);
        if conectado {
            self.desindexar_subarvore_ids(filho);
        }
        self.nos[pai.0].filhos.remove(pos);
        self.nos[filho.0].pai = None;
        if conectado {
            self.marcar_sujo(true);
        }
        Some(filho)
    }

    pub fn remover_de_pai(&mut self, filho: NoId) {
        if let Some(pai) = self.nos.get(filho.0).and_then(|n| n.pai) {
            self.remove_child(pai, filho);
        }
    }

    pub fn replace_children(&mut self, pai: NoId, novos: Vec<NoId>) {
        let antigos = std::mem::take(&mut self.nos[pai.0].filhos);
        let conectado = self.esta_conectado(pai);
        for a in antigos {
            if conectado {
                self.desindexar_subarvore_ids(a);
            }
            self.nos[a.0].pai = None;
        }
        for n in novos {
            self.append_child(pai, n);
        }
        if conectado {
            self.marcar_sujo(true);
        }
    }

    pub fn clone_node(&mut self, id: NoId, profundo: bool) -> NoId {
        let (tipo, filhos) = {
            let n = &self.nos[id.0];
            (n.tipo.clone(), n.filhos.clone())
        };
        let novo = self.criar_no(tipo);
        if profundo {
            for f in filhos {
                let fc = self.clone_node(f, true);
                self.append_child(novo, fc);
            }
        }
        novo
    }

    pub fn get_element_by_id(&self, id: &str) -> Option<NoId> {
        if let Some(&nid) = self.indice_id.get(id) {
            if self
                .nos
                .get(nid.0)
                .and_then(|n| n.elem())
                .and_then(|e| e.id_cache.as_deref())
                == Some(id)
                && self.esta_conectado(nid)
            {
                return Some(nid);
            }
        }
        self.buscar_id_linear(NoId(0), id)
    }

    fn buscar_id_linear(&self, atual: NoId, alvo: &str) -> Option<NoId> {
        let n = self.nos.get(atual.0)?;
        if n.elem().and_then(|e| e.id_cache.as_deref()) == Some(alvo) {
            return Some(atual);
        }
        for &f in &n.filhos {
            if let Some(achado) = self.buscar_id_linear(f, alvo) {
                return Some(achado);
            }
        }
        None
    }

    pub fn definir_attr(&mut self, id: NoId, nome: &str, valor: &str) {
        let lower = nome.to_ascii_lowercase();
        let conectado = self.esta_conectado(id);
        let id_antigo = if lower == "id" {
            self.nos[id.0].elem().and_then(|e| e.id_cache.clone())
        } else {
            None
        };
        if let Some(e) = self.nos[id.0].elem_mut() {
            e.definir_attr_raw(lower.clone(), valor.to_string());
        } else {
            return;
        }
        if lower == "id" && conectado {
            if let Some(ant) = id_antigo {
                if self.indice_id.get(&ant) == Some(&id) {
                    self.indice_id.remove(&ant);
                }
            }
            if !valor.is_empty() {
                self.indice_id.insert(valor.to_string(), id);
            }
        }
        if conectado {
            self.marcar_sujo(true);
        }
    }

    pub fn remover_attr(&mut self, id: NoId, nome: &str) {
        let lower = nome.to_ascii_lowercase();
        let conectado = self.esta_conectado(id);
        let id_antigo = if lower == "id" {
            self.nos[id.0].elem().and_then(|e| e.id_cache.clone())
        } else {
            None
        };
        if let Some(e) = self.nos[id.0].elem_mut() {
            e.remover_attr_raw(&lower);
        } else {
            return;
        }
        if lower == "id" && conectado {
            if let Some(ant) = id_antigo {
                if self.indice_id.get(&ant) == Some(&id) {
                    self.indice_id.remove(&ant);
                }
            }
        }
        if conectado {
            self.marcar_sujo(true);
        }
    }

    pub fn text_content(&self, id: NoId) -> String {
        let mut s = String::new();
        self.coletar_texto(id, &mut s);
        s
    }

    fn coletar_texto(&self, id: NoId, out: &mut String) {
        let Some(n) = self.nos.get(id.0) else { return };
        match &n.tipo {
            TipoNo::Text(t) => out.push_str(t),
            TipoNo::Comment(_) => {}
            _ => {
                for &f in &n.filhos {
                    self.coletar_texto(f, out);
                }
            }
        }
    }

    pub fn set_text_content(&mut self, id: NoId, texto: &str) {
        if let Some(TipoNo::Text(ref mut t)) = self.nos.get_mut(id.0).map(|n| &mut n.tipo) {
            *t = texto.to_string();
            if self.esta_conectado(id) {
                self.marcar_sujo(true);
            }
            return;
        }
        let novos = if texto.is_empty() {
            Vec::new()
        } else {
            vec![self.criar_texto(texto)]
        };
        self.replace_children(id, novos);
    }

    pub fn set_inner_html(&mut self, id: NoId, html: &str) {
        let ctx_tag = self
            .nos
            .get(id.0)
            .and_then(|n| n.tag())
            .unwrap_or("div")
            .to_string();
        let novos = self.parse_fragmento(&ctx_tag, html);
        self.replace_children(id, novos);
    }

    pub fn serializar_inner_html(&self, id: NoId) -> String {
        let mut out = String::new();
        if let Some(n) = self.nos.get(id.0) {
            for &f in &n.filhos {
                self.serializar_no(f, &mut out);
            }
        }
        out
    }

    pub fn serializar_outer_html(&self, id: NoId) -> String {
        let mut out = String::new();
        self.serializar_no(id, &mut out);
        out
    }

    fn serializar_no(&self, id: NoId, out: &mut String) {
        let Some(n) = self.nos.get(id.0) else { return };
        match &n.tipo {
            TipoNo::Text(t) => escapar_html(t, out),
            TipoNo::Comment(c) => {
                out.push_str("<!--");
                out.push_str(c);
                out.push_str("-->");
            }
            TipoNo::Document | TipoNo::DocumentFragment => {
                for &f in &n.filhos {
                    self.serializar_no(f, out);
                }
            }
            TipoNo::Element(e) => {
                out.push('<');
                out.push_str(&e.tag);
                for (k, v) in &e.atributos {
                    out.push(' ');
                    out.push_str(k);
                    out.push_str("=\"");
                    escapar_attr(v, out);
                    out.push('"');
                }
                out.push('>');
                if eh_void(&e.tag) {
                    return;
                }
                if matches!(e.tag.as_str(), "script" | "style") {
                    for &f in &n.filhos {
                        if let TipoNo::Text(t) = &self.nos[f.0].tipo {
                            out.push_str(t);
                        }
                    }
                } else {
                    for &f in &n.filhos {
                        self.serializar_no(f, out);
                    }
                }
                out.push_str("</");
                out.push_str(&e.tag);
                out.push('>');
            }
        }
    }

    pub fn primeiro_por_tag(&self, raiz: NoId, tag: &str) -> Option<NoId> {
        let alvo = tag.to_ascii_lowercase();
        self.buscar_tag(raiz, &alvo)
    }

    fn buscar_tag(&self, id: NoId, alvo: &str) -> Option<NoId> {
        let n = self.nos.get(id.0)?;
        if n.tag() == Some(alvo) {
            return Some(id);
        }
        for &f in &n.filhos {
            if let Some(a) = self.buscar_tag(f, alvo) {
                return Some(a);
            }
        }
        None
    }

    pub fn coletar_por_tag(&self, raiz: NoId, tag: &str, incluir_raiz: bool) -> Vec<NoId> {
        let alvo = tag.to_ascii_lowercase();
        let mut out = Vec::new();
        self.coletar_tag_rec(raiz, &alvo, incluir_raiz, &mut out);
        out
    }

    fn coletar_tag_rec(&self, id: NoId, alvo: &str, testar_este: bool, out: &mut Vec<NoId>) {
        let Some(n) = self.nos.get(id.0) else { return };
        if testar_este && n.elem().is_some_and(|e| alvo == "*" || e.tag == alvo) {
            out.push(id);
        }
        for &f in &n.filhos {
            self.coletar_tag_rec(f, alvo, true, out);
        }
    }

    pub fn coletar_por_classe(&self, raiz: NoId, classes: &[&str]) -> Vec<NoId> {
        let mut out = Vec::new();
        self.coletar_classe_rec(raiz, classes, false, &mut out);
        out
    }

    fn coletar_classe_rec(&self, id: NoId, classes: &[&str], testar: bool, out: &mut Vec<NoId>) {
        let Some(n) = self.nos.get(id.0) else { return };
        if testar {
            if let Some(e) = n.elem() {
                if !classes.is_empty() && classes.iter().all(|c| e.tem_classe(c)) {
                    out.push(id);
                }
            }
        }
        for &f in &n.filhos {
            self.coletar_classe_rec(f, classes, true, out);
        }
    }

    pub fn document_element(&self) -> Option<NoId> {
        self.nos[0]
            .filhos
            .iter()
            .copied()
            .find(|&f| self.nos[f.0].tag() == Some("html"))
    }

    pub fn head(&self) -> Option<NoId> {
        self.primeiro_por_tag(NoId(0), "head")
    }

    pub fn body(&self) -> Option<NoId> {
        self.primeiro_por_tag(NoId(0), "body")
    }

    pub fn titulo(&self) -> String {
        if let Some(ref t) = self.titulo_override {
            return t.clone();
        }
        self.primeiro_por_tag(NoId(0), "title")
            .map(|id| self.text_content(id).trim().to_string())
            .unwrap_or_default()
    }

    pub fn set_titulo(&mut self, t: String) {
        self.titulo_override = Some(t);
    }

    pub fn valor_controle(&self, id: NoId) -> String {
        let Some(n) = self.nos.get(id.0) else { return String::new() };
        let Some(e) = n.elem() else { return String::new() };
        match e.tag.as_str() {
            "textarea" => e
                .valor_input
                .clone()
                .unwrap_or_else(|| self.text_content(id)),
            "select" => {
                let opcoes = self.opcoes_select(id);
                if let Some(opt_id) = opcoes.iter().copied().find(|&o| self.nos[o.0].elem().is_some_and(|oe| oe.esta_selected())) {
                    return self.valor_option(opt_id);
                }
                opcoes.first().map(|&o| self.valor_option(o)).unwrap_or_default()
            }
            "option" => self.valor_option(id),
            _ => e
                .valor_input
                .clone()
                .or_else(|| e.obter_attr("value").map(|s| s.to_string()))
                .unwrap_or_default(),
        }
    }

    pub fn valor_option(&self, opt_id: NoId) -> String {
        self.nos[opt_id.0]
            .elem()
            .and_then(|e| e.obter_attr("value").map(|s| s.to_string()))
            .unwrap_or_else(|| self.text_content(opt_id).trim().to_string())
    }

    pub fn set_valor_controle(&mut self, id: NoId, valor: String) {
        let tag = self.nos.get(id.0).and_then(|n| n.tag()).unwrap_or("").to_string();
        if tag == "select" {
            let opcoes = self.opcoes_select(id);
            let mut achou = false;
            for o in opcoes {
                let bate = self.valor_option(o) == valor;
                if let Some(e) = self.nos[o.0].elem_mut() {
                    e.selected = Some(bate && !achou);
                }
                if bate {
                    achou = true;
                }
            }
        } else if let Some(e) = self.nos.get_mut(id.0).and_then(|n| n.elem_mut()) {
            e.valor_input = Some(valor);
            e.sujo_valor = true;
        }
        if self.esta_conectado(id) {
            self.marcar_sujo(false);
        }
    }

    pub fn opcoes_select(&self, select_id: NoId) -> Vec<NoId> {
        let mut out = Vec::new();
        self.coletar_opcoes_rec(select_id, &mut out);
        out
    }

    fn coletar_opcoes_rec(&self, id: NoId, out: &mut Vec<NoId>) {
        let Some(n) = self.nos.get(id.0) else { return };
        for &f in &n.filhos {
            match self.nos[f.0].tag() {
                Some("option") => out.push(f),
                Some("optgroup") => self.coletar_opcoes_rec(f, out),
                _ => {}
            }
        }
    }

    pub fn select_selected_index(&self, select_id: NoId) -> i32 {
        let opcoes = self.opcoes_select(select_id);
        if opcoes.is_empty() {
            return -1;
        }
        opcoes
            .iter()
            .position(|&o| self.nos[o.0].elem().is_some_and(|e| e.esta_selected()))
            .unwrap_or(0) as i32
    }

    pub fn set_select_selected_index(&mut self, select_id: NoId, idx: i32) {
        let opcoes = self.opcoes_select(select_id);
        for (i, o) in opcoes.into_iter().enumerate() {
            if let Some(e) = self.nos[o.0].elem_mut() {
                e.selected = Some(idx >= 0 && i == idx as usize);
            }
        }
        if self.esta_conectado(select_id) {
            self.marcar_sujo(false);
        }
    }

    pub fn insert_cell(&mut self, tr_id: NoId, idx: i32) -> NoId {
        let td = self.criar_elemento("td", Vec::new());
        if idx < 0 {
            self.append_child(tr_id, td);
        } else {
            let ref_node = self.nos[tr_id.0].filhos.get(idx as usize).copied();
            self.insert_before(tr_id, td, ref_node);
        }
        td
    }

    pub fn insert_row(&mut self, table_ou_section: NoId, idx: i32) -> NoId {
        let tr = self.criar_elemento("tr", Vec::new());
        let alvo = if self.nos[table_ou_section.0].tag() == Some("table") {
            if let Some(tb) = self.nos[table_ou_section.0]
                .filhos
                .iter()
                .copied()
                .find(|&f| self.nos[f.0].tag() == Some("tbody"))
            {
                tb
            } else {
                let tb = self.criar_elemento("tbody", Vec::new());
                self.append_child(table_ou_section, tb);
                tb
            }
        } else {
            table_ou_section
        };
        if idx < 0 {
            self.append_child(alvo, tr);
        } else {
            let ref_node = self.nos[alvo.0].filhos.get(idx as usize).copied();
            self.insert_before(alvo, tr, ref_node);
        }
        tr
    }

    pub fn ancestrais(&self, mut id: NoId) -> Vec<NoId> {
        let mut v = Vec::new();
        let mut guard = 0;
        while let Some(p) = self.nos.get(id.0).and_then(|n| n.pai) {
            v.push(p);
            id = p;
            guard += 1;
            if guard > 1024 {
                break;
            }
        }
        v
    }

    pub fn eh_ancestral(&self, ancestral: NoId, mut id: NoId) -> bool {
        let mut guard = 0;
        while guard < self.nos.len() {
            if id == ancestral {
                return true;
            }
            match self.nos.get(id.0).and_then(|n| n.pai) {
                Some(p) => id = p,
                None => return false,
            }
            guard += 1;
        }
        false
    }

    pub fn irmao_elemento_anterior(&self, id: NoId) -> Option<NoId> {
        let pai = self.nos.get(id.0)?.pai?;
        let filhos = &self.nos[pai.0].filhos;
        let pos = filhos.iter().position(|&c| c == id)?;
        filhos[..pos]
            .iter()
            .rev()
            .copied()
            .find(|&c| self.nos[c.0].elem().is_some())
    }

    pub fn irmao_elemento_proximo(&self, id: NoId) -> Option<NoId> {
        let pai = self.nos.get(id.0)?.pai?;
        let filhos = &self.nos[pai.0].filhos;
        let pos = filhos.iter().position(|&c| c == id)?;
        filhos[pos + 1..]
            .iter()
            .copied()
            .find(|&c| self.nos[c.0].elem().is_some())
    }

    pub fn filhos_elementos(&self, id: NoId) -> Vec<NoId> {
        self.nos
            .get(id.0)
            .map(|n| {
                n.filhos
                    .iter()
                    .copied()
                    .filter(|&f| self.nos[f.0].elem().is_some())
                    .collect()
            })
            .unwrap_or_default()
    }
}

pub fn eh_void(tag: &str) -> bool {
    matches!(
        tag,
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "param" | "source" | "track" | "wbr"
    )
}

pub fn escapar_html(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
}

pub fn escapar_attr(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
}

// ---------- TreeSink para html5ever ----------

struct ArenaSinkInner {
    doc: Documento,
    nomes: Vec<Option<QualName>>,
}

impl ArenaSinkInner {
    fn garantir_nome(&mut self, id: NoId, qn: Option<QualName>) {
        if self.nomes.len() <= id.0 {
            self.nomes.resize(id.0 + 1, None);
        }
        self.nomes[id.0] = qn;
    }

    fn anexar_texto_ou_no(&mut self, pai: NoId, child: NodeOrText<NoId>) {
        match child {
            NodeOrText::AppendNode(cid) => {
                self.doc.append_child(pai, cid);
            }
            NodeOrText::AppendText(t) => {
                if let Some(&ultimo) = self.doc.nos[pai.0].filhos.last() {
                    if let TipoNo::Text(ref mut existente) = self.doc.nos[ultimo.0].tipo {
                        existente.push_str(&t);
                        return;
                    }
                }
                let tid = self.doc.criar_texto(&t);
                self.garantir_nome(tid, None);
                self.doc.append_child(pai, tid);
            }
        }
    }
}

struct ArenaSink {
    inner: std::cell::RefCell<ArenaSinkInner>,
}

impl ArenaSink {
    fn novo(doc: Documento) -> Self {
        Self {
            inner: std::cell::RefCell::new(ArenaSinkInner {
                doc,
                nomes: vec![None],
            }),
        }
    }
}

impl TreeSink for ArenaSink {
    type Handle = NoId;
    type Output = Documento;
    type ElemName<'a> = std::cell::Ref<'a, QualName>;

    fn finish(self) -> Documento {
        let mut s = self.inner.into_inner();
        s.doc.reconstruir_indice_ids();
        s.doc.sujo_estilo = true;
        s.doc.sujo_layout = true;
        s.doc
    }

    fn parse_error(&self, _msg: Cow<'static, str>) {}

    fn get_document(&self) -> NoId {
        NoId(0)
    }

    fn elem_name<'a>(&'a self, target: &'a NoId) -> Self::ElemName<'a> {
        std::cell::Ref::map(self.inner.borrow(), |s| {
            s.nomes[target.0]
                .as_ref()
                .expect("elem_name em nó sem QualName")
        })
    }

    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, _flags: ElementFlags) -> NoId {
        let mut s = self.inner.borrow_mut();
        let tag = name.local.to_string();
        let atributos = attrs
            .into_iter()
            .map(|a| (a.name.local.to_string(), a.value.to_string()))
            .collect();
        let id = s.doc.criar_elemento(&tag, atributos);
        s.garantir_nome(id, Some(name));
        id
    }

    fn create_comment(&self, text: StrTendril) -> NoId {
        let mut s = self.inner.borrow_mut();
        let id = s.doc.criar_comentario(&text);
        s.garantir_nome(id, None);
        id
    }

    fn create_pi(&self, target: StrTendril, data: StrTendril) -> NoId {
        let mut s = self.inner.borrow_mut();
        let id = s.doc.criar_comentario(&format!("?{target} {data}?"));
        s.garantir_nome(id, None);
        id
    }

    fn append(&self, parent: &NoId, child: NodeOrText<NoId>) {
        self.inner.borrow_mut().anexar_texto_ou_no(*parent, child);
    }

    fn append_based_on_parent_node(&self, element: &NoId, prev_element: &NoId, child: NodeOrText<NoId>) {
        let tem_pai = self.inner.borrow().doc.nos[element.0].pai.is_some();
        if tem_pai {
            self.append_before_sibling(element, child);
        } else {
            self.append(prev_element, child);
        }
    }

    fn append_doctype_to_document(&self, _name: StrTendril, _public_id: StrTendril, _system_id: StrTendril) {}

    fn get_template_contents(&self, target: &NoId) -> NoId {
        *target
    }

    fn same_node(&self, x: &NoId, y: &NoId) -> bool {
        x == y
    }

    fn set_quirks_mode(&self, mode: QuirksMode) {
        self.inner.borrow_mut().doc.quirks_mode = mode;
    }

    fn append_before_sibling(&self, sibling: &NoId, new_node: NodeOrText<NoId>) {
        let mut s = self.inner.borrow_mut();
        let Some(pai) = s.doc.nos[sibling.0].pai else { return };
        let cid = match new_node {
            NodeOrText::AppendNode(id) => id,
            NodeOrText::AppendText(t) => {
                let id = s.doc.criar_texto(&t);
                s.garantir_nome(id, None);
                id
            }
        };
        s.doc.insert_before(pai, cid, Some(*sibling));
    }

    fn add_attrs_if_missing(&self, target: &NoId, attrs: Vec<Attribute>) {
        let mut s = self.inner.borrow_mut();
        let existentes: HashSet<String> = s.doc.nos[target.0]
            .elem()
            .map(|e| e.atributos.iter().map(|(k, _)| k.clone()).collect())
            .unwrap_or_default();
        if let Some(e) = s.doc.nos[target.0].elem_mut() {
            for a in attrs {
                let k = a.name.local.to_string().to_ascii_lowercase();
                if !existentes.contains(&k) {
                    e.definir_attr_raw(k, a.value.to_string());
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &NoId) {
        self.inner.borrow_mut().doc.remover_de_pai(*target);
    }

    fn reparent_children(&self, node: &NoId, new_parent: &NoId) {
        let mut s = self.inner.borrow_mut();
        let filhos = s.doc.nos[node.0].filhos.clone();
        for f in filhos {
            s.doc.append_child(*new_parent, f);
        }
    }
}

#[allow(dead_code)]
fn _verificar_ns_html() {
    let _ = local_name!("div");
    let _ = namespace_url!("http://www.w3.org/1999/xhtml");
}
