//! Runtime JavaScript (boa_engine 0.20.0) com bindings enxutos de DOM, Eventos, Timers,
//! Clipboard, Blob/URL, localStorage/sessionStorage, Fetch e XMLHttpRequest.

use crate::css::{self, FolhaEstilos};
use crate::dom::{Documento, NoId, TipoNo};
use crate::rede::ClienteRede;
use base64::Engine;
use boa_engine::object::builtins::JsArray;
use boa_engine::object::{FunctionObjectBuilder, ObjectInitializer};
use boa_engine::property::Attribute;
use boa_engine::{js_string, Context, JsArgs, JsError, JsObject, JsResult, JsValue, NativeFunction, Source};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub enum AcaoHost {
    TituloMudou(String),
    CopiarArea { html: Option<String>, texto: Option<String> },
    BaixarArquivo { nome_sugerido: String, dados: Vec<u8> },
    Navegar(String),
    Alerta(String),
    Redesenhar,
}

#[derive(Clone, Debug)]
struct TimerEntry {
    id: u32,
    vence: Instant,
    intervalo: Option<Duration>,
    callback: JsObject,
}

#[derive(Clone, Debug)]
struct ListenerEntry {
    tipo: String,
    callback: JsObject,
}

pub struct EstadoJs {
    pub doc: Documento,
    pub rede: ClienteRede,
    pub url_atual: String,
    pub ready_state: String,
    pub acoes: Vec<AcaoHost>,
    pub local_storage: BTreeMap<String, String>,
    pub session_storage: BTreeMap<String, String>,
    pub folhas: FolhaEstilos,
    pub vp_w: f32,
    pub vp_h: f32,
    pub inicio: Instant,
    pub rects_cache: HashMap<NoId, (f32, f32, f32, f32)>,
    listeners: HashMap<usize, Vec<ListenerEntry>>, // 0=doc, usize::MAX=window, resto=NoId.0
    timers: Vec<TimerEntry>,
    proximo_timer: u32,
    wrappers: HashMap<NoId, JsObject>,
    proto_elem: Option<JsObject>,
    clipboard_pendente: Option<(Option<String>, Option<String>)>,
}

const ALVO_WINDOW: usize = usize::MAX;

impl EstadoJs {
    pub fn novo(url: String, doc: Documento, rede: ClienteRede, folhas: FolhaEstilos, vp_w: f32, vp_h: f32) -> Self {
        Self {
            doc,
            rede,
            url_atual: url,
            ready_state: "loading".into(),
            acoes: Vec::new(),
            local_storage: BTreeMap::new(),
            session_storage: BTreeMap::new(),
            folhas,
            vp_w,
            vp_h,
            inicio: Instant::now(),
            rects_cache: HashMap::new(),
            listeners: HashMap::new(),
            timers: Vec::new(),
            proximo_timer: 1,
            wrappers: HashMap::new(),
            proto_elem: None,
            clipboard_pendente: None,
        }
    }

    pub fn proximo_prazo_timer(&self) -> Option<Instant> {
        self.timers.iter().map(|t| t.vence).min()
    }
}

pub struct MotorJs {
    pub ctx: Context,
    pub estado: Rc<RefCell<EstadoJs>>,
}

fn obter_nid(this: &JsValue, ctx: &mut Context) -> Option<NoId> {
    let obj = this.as_object()?;
    let v = obj.get(js_string!("__nid"), ctx).ok()?;
    let n = v.as_number()?;
    if n >= 0.0 { Some(NoId(n as usize)) } else { None }
}

fn envolver_no(estado: &Rc<RefCell<EstadoJs>>, nid: NoId, ctx: &mut Context) -> JsObject {
    if let Some(obj) = estado.borrow().wrappers.get(&nid) {
        return obj.clone();
    }
    let proto = estado.borrow().proto_elem.clone().expect("proto_elem inicializado");
    let obj = JsObject::from_proto_and_data(proto, ());
    let _ = obj.set(js_string!("__nid"), JsValue::new(nid.0 as f64), false, ctx);
    estado.borrow_mut().wrappers.insert(nid, obj.clone());
    obj
}

fn envolver_no_ou_null(estado: &Rc<RefCell<EstadoJs>>, opt: Option<NoId>, ctx: &mut Context) -> JsValue {
    match opt {
        Some(id) => JsValue::from(envolver_no(estado, id, ctx)),
        None => JsValue::null(),
    }
}

fn lista_para_array(estado: &Rc<RefCell<EstadoJs>>, ids: Vec<NoId>, ctx: &mut Context) -> JsValue {
    let arr = JsArray::new(ctx);
    for id in ids {
        let obj = envolver_no(estado, id, ctx);
        let _ = arr.push(obj, ctx);
    }
    arr.into()
}

fn arg_str(args: &[JsValue], idx: usize, ctx: &mut Context) -> String {
    args.get_or_undefined(idx)
        .to_string(ctx)
        .map(|s| s.to_std_string_escaped())
        .unwrap_or_default()
}

fn ler_bytes_de_js(v: &JsValue, ctx: &mut Context) -> Vec<u8> {
    if let Some(s) = v.as_string() {
        return s.to_std_string_escaped().into_bytes();
    }
    if let Some(obj) = v.as_object() {
        if let Ok(bval) = obj.get(js_string!("__blob_bytes"), ctx) {
            if let Some(s) = bval.as_string() {
                if let Ok(d) = base64::engine::general_purpose::STANDARD.decode(s.to_std_string_escaped()) {
                    return d;
                }
            }
        }
        // Array/Uint8Array fallback
        if let Ok(len_v) = obj.get(js_string!("length"), ctx) {
            if let Some(len) = len_v.as_number() {
                let mut out = Vec::with_capacity((len as usize).min(16 << 20));
                for i in 0..(len as usize).min(16 << 20) {
                    if let Ok(item) = obj.get(i, ctx) {
                        if let Some(b) = item.as_number() {
                            out.push(b as u8);
                        }
                    }
                }
                return out;
            }
        }
    }
    v.to_string(ctx)
        .map(|s| s.to_std_string_escaped().into_bytes())
        .unwrap_or_default()
}

fn criar_blob_obj(bytes: Vec<u8>, mime: String, ctx: &mut Context) -> JsObject {
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    let tam = bytes.len() as f64;
    let b64_text = b64.clone();
    let b64_arr = b64.clone();
    let text_fn = unsafe {
        NativeFunction::from_closure(move |this, _, ctx| {
            let s = this
                .as_object()
                .and_then(|o| o.get(js_string!("__blob_bytes"), ctx).ok())
                .and_then(|v| v.to_string(ctx).ok())
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_else(|| b64_text.clone());
            let raw = base64::engine::general_purpose::STANDARD.decode(&s).unwrap_or_default();
            let txt = String::from_utf8_lossy(&raw).into_owned();
            resolver_promise_valor(JsValue::from(js_string!(txt)), ctx)
        })
    };
    let _ = b64_arr;
    ObjectInitializer::new(ctx)
        .property(js_string!("size"), JsValue::new(tam), Attribute::READONLY)
        .property(js_string!("type"), JsValue::from(js_string!(mime)), Attribute::READONLY)
        .property(js_string!("__blob_bytes"), JsValue::from(js_string!(b64)), Attribute::empty())
        .function(text_fn, js_string!("text"), 0)
        .build()
}

fn resolver_promise_valor(valor: JsValue, ctx: &mut Context) -> JsResult<JsValue> {
    let promise_ctor = ctx.global_object().get(js_string!("Promise"), ctx)?;
    let resolve_fn = promise_ctor
        .as_object()
        .ok_or_else(|| JsError::from_opaque(JsValue::from(js_string!("sem Promise"))))?
        .get(js_string!("resolve"), ctx)?;
    resolve_fn
        .as_callable()
        .ok_or_else(|| JsError::from_opaque(JsValue::from(js_string!("sem Promise.resolve"))))?
        .call(&promise_ctor, &[valor], ctx)
}

fn rejeitar_promise_valor(motivo: JsValue, ctx: &mut Context) -> JsResult<JsValue> {
    let promise_ctor = ctx.global_object().get(js_string!("Promise"), ctx)?;
    let reject_fn = promise_ctor
        .as_object()
        .ok_or_else(|| JsError::from_opaque(JsValue::from(js_string!("sem Promise"))))?
        .get(js_string!("reject"), ctx)?;
    reject_fn
        .as_callable()
        .ok_or_else(|| JsError::from_opaque(JsValue::from(js_string!("sem Promise.reject"))))?
        .call(&promise_ctor, &[motivo], ctx)
}

fn criar_getter_setter(
    proto: &JsObject,
    nome: &str,
    getter: Option<NativeFunction>,
    setter: Option<NativeFunction>,
    ctx: &mut Context,
) {
    let g = getter.map(|f| f.to_js_function(ctx.realm()));
    let s = setter.map(|f| f.to_js_function(ctx.realm()));
    let desc = boa_engine::property::PropertyDescriptor::builder()
        .maybe_get(g)
        .maybe_set(s)
        .enumerable(true)
        .configurable(true)
        .build();
    let _ = proto.define_property_or_throw(js_string!(nome), desc, ctx);
}

fn construir_proto_elemento(estado: &Rc<RefCell<EstadoJs>>, ctx: &mut Context) -> JsObject {
    let proto = JsObject::with_object_proto(ctx.intrinsics());

    // Métodos DOM principais
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(pai) = obter_nid(this, ctx) else { return Ok(JsValue::undefined()) };
                let Some(filho) = args.get_or_undefined(0).as_object().and_then(|o| obter_nid(&JsValue::from(o.clone()), ctx)) else {
                    return Ok(args.get_or_undefined(0).clone());
                };
                est.borrow_mut().doc.append_child(pai, filho);
                Ok(args.get_or_undefined(0).clone())
            })
        };
        let _ = proto.set(js_string!("appendChild"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(pai) = obter_nid(this, ctx) else { return Ok(JsValue::undefined()) };
                for a in args {
                    if let Some(id) = obter_nid(a, ctx) {
                        est.borrow_mut().doc.append_child(pai, id);
                    } else if !a.is_undefined() && !a.is_null() {
                        let txt = a.to_string(ctx)?.to_std_string_escaped();
                        let mut b = est.borrow_mut();
                        let tid = b.doc.criar_texto(&txt);
                        b.doc.append_child(pai, tid);
                    }
                }
                Ok(JsValue::undefined())
            })
        };
        let _ = proto.set(js_string!("append"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(pai) = obter_nid(this, ctx) else { return Ok(JsValue::undefined()) };
                for a in args.iter().rev() {
                    if let Some(id) = obter_nid(a, ctx) {
                        est.borrow_mut().doc.prepend_child(pai, id);
                    } else if !a.is_undefined() && !a.is_null() {
                        let txt = a.to_string(ctx)?.to_std_string_escaped();
                        let mut b = est.borrow_mut();
                        let tid = b.doc.criar_texto(&txt);
                        b.doc.prepend_child(pai, tid);
                    }
                }
                Ok(JsValue::undefined())
            })
        };
        let _ = proto.set(js_string!("prepend"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(pai) = obter_nid(this, ctx) else { return Ok(JsValue::undefined()) };
                let mut novos = Vec::with_capacity(args.len());
                for a in args {
                    if let Some(id) = obter_nid(a, ctx) {
                        novos.push(id);
                    } else if !a.is_undefined() && !a.is_null() {
                        let txt = a.to_string(ctx)?.to_std_string_escaped();
                        let tid = est.borrow_mut().doc.criar_texto(&txt);
                        novos.push(tid);
                    }
                }
                est.borrow_mut().doc.replace_children(pai, novos);
                Ok(JsValue::undefined())
            })
        };
        let _ = proto.set(js_string!("replaceChildren"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(pai) = obter_nid(this, ctx) else { return Ok(JsValue::undefined()) };
                let Some(novo) = obter_nid(args.get_or_undefined(0), ctx) else {
                    return Ok(args.get_or_undefined(0).clone());
                };
                let ref_id = obter_nid(args.get_or_undefined(1), ctx);
                est.borrow_mut().doc.insert_before(pai, novo, ref_id);
                Ok(args.get_or_undefined(0).clone())
            })
        };
        let _ = proto.set(js_string!("insertBefore"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(pai) = obter_nid(this, ctx) else { return Ok(JsValue::undefined()) };
                if let Some(filho) = obter_nid(args.get_or_undefined(0), ctx) {
                    est.borrow_mut().doc.remove_child(pai, filho);
                }
                Ok(args.get_or_undefined(0).clone())
            })
        };
        let _ = proto.set(js_string!("removeChild"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, _, ctx| {
                if let Some(id) = obter_nid(this, ctx) {
                    est.borrow_mut().doc.remover_de_pai(id);
                }
                Ok(JsValue::undefined())
            })
        };
        let _ = proto.set(js_string!("remove"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::null()) };
                let prof = args.get_or_undefined(0).to_boolean();
                let clone_id = est.borrow_mut().doc.clone_node(id, prof);
                Ok(JsValue::from(envolver_no(&est, clone_id, ctx)))
            })
        };
        let _ = proto.set(js_string!("cloneNode"), f.to_js_function(ctx.realm()), false, ctx);
    }
    // Tabelas: tr.insertCell(idx) / table.insertRow(idx)
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(tr) = obter_nid(this, ctx) else { return Ok(JsValue::null()) };
                let idx = args.get(0).and_then(|v| v.as_number()).map(|n| n as i32).unwrap_or(-1);
                let td = est.borrow_mut().doc.insert_cell(tr, idx);
                Ok(JsValue::from(envolver_no(&est, td, ctx)))
            })
        };
        let _ = proto.set(js_string!("insertCell"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(tbl) = obter_nid(this, ctx) else { return Ok(JsValue::null()) };
                let idx = args.get(0).and_then(|v| v.as_number()).map(|n| n as i32).unwrap_or(-1);
                let tr = est.borrow_mut().doc.insert_row(tbl, idx);
                Ok(JsValue::from(envolver_no(&est, tr, ctx)))
            })
        };
        let _ = proto.set(js_string!("insertRow"), f.to_js_function(ctx.realm()), false, ctx);
    }
    // select.add(option)
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(sel) = obter_nid(this, ctx) else { return Ok(JsValue::undefined()) };
                if let Some(opt) = obter_nid(args.get_or_undefined(0), ctx) {
                    est.borrow_mut().doc.append_child(sel, opt);
                }
                Ok(JsValue::undefined())
            })
        };
        let _ = proto.set(js_string!("add"), f.to_js_function(ctx.realm()), false, ctx);
    }
    // Atributos
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::null()) };
                let nome = arg_str(args, 0, ctx);
                let val = est
                    .borrow()
                    .doc
                    .nos
                    .get(id.0)
                    .and_then(|n| n.elem())
                    .and_then(|e| e.obter_attr(&nome).map(|s| s.to_string()));
                Ok(match val {
                    Some(v) => JsValue::from(js_string!(v)),
                    None => JsValue::null(),
                })
            })
        };
        let _ = proto.set(js_string!("getAttribute"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::undefined()) };
                let nome = arg_str(args, 0, ctx);
                let valor = arg_str(args, 1, ctx);
                est.borrow_mut().doc.definir_attr(id, &nome, &valor);
                Ok(JsValue::undefined())
            })
        };
        let _ = proto.set(js_string!("setAttribute"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::undefined()) };
                let nome = arg_str(args, 0, ctx);
                est.borrow_mut().doc.remover_attr(id, &nome);
                Ok(JsValue::undefined())
            })
        };
        let _ = proto.set(js_string!("removeAttribute"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::new(false)) };
                let nome = arg_str(args, 0, ctx);
                let tem = est
                    .borrow()
                    .doc
                    .nos
                    .get(id.0)
                    .and_then(|n| n.elem())
                    .is_some_and(|e| e.tem_attr(&nome));
                Ok(JsValue::new(tem))
            })
        };
        let _ = proto.set(js_string!("hasAttribute"), f.to_js_function(ctx.realm()), false, ctx);
    }
    // Seletores
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::null()) };
                let sel = arg_str(args, 0, ctx);
                let achado = css::query_selector_all(&est.borrow().doc, id, &sel).into_iter().next();
                Ok(envolver_no_ou_null(&est, achado, ctx))
            })
        };
        let _ = proto.set(js_string!("querySelector"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsArray::new(ctx).into()) };
                let sel = arg_str(args, 0, ctx);
                let ids = css::query_selector_all(&est.borrow().doc, id, &sel);
                Ok(lista_para_array(&est, ids, ctx))
            })
        };
        let _ = proto.set(js_string!("querySelectorAll"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::new(false)) };
                let sel = arg_str(args, 0, ctx);
                Ok(JsValue::new(css::casa_seletor_str(&est.borrow().doc, id, &sel)))
            })
        };
        let _ = proto.set(js_string!("matches"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(mut cur) = obter_nid(this, ctx) else { return Ok(JsValue::null()) };
                let sel = arg_str(args, 0, ctx);
                for _ in 0..256 {
                    if css::casa_seletor_str(&est.borrow().doc, cur, &sel) {
                        return Ok(JsValue::from(envolver_no(&est, cur, ctx)));
                    }
                    let pai = est.borrow().doc.nos.get(cur.0).and_then(|n| n.pai);
                    match pai {
                        Some(p) => cur = p,
                        None => break,
                    }
                }
                Ok(JsValue::null())
            })
        };
        let _ = proto.set(js_string!("closest"), f.to_js_function(ctx.realm()), false, ctx);
    }
    // Eventos
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::undefined()) };
                let tipo = arg_str(args, 0, ctx).to_ascii_lowercase();
                if let Some(cb) = args.get_or_undefined(1).as_object() {
                    est.borrow_mut()
                        .listeners
                        .entry(id.0)
                        .or_default()
                        .push(ListenerEntry { tipo, callback: cb.clone() });
                }
                Ok(JsValue::undefined())
            })
        };
        let _ = proto.set(js_string!("addEventListener"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::undefined()) };
                let tipo = arg_str(args, 0, ctx).to_ascii_lowercase();
                if let Some(cb) = args.get_or_undefined(1).as_object() {
                    if let Some(v) = est.borrow_mut().listeners.get_mut(&id.0) {
                        v.retain(|e| !(e.tipo == tipo && e.callback == *cb));
                    }
                }
                Ok(JsValue::undefined())
            })
        };
        let _ = proto.set(js_string!("removeEventListener"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, args, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::new(true)) };
                let Some(ev) = args.get_or_undefined(0).as_object() else { return Ok(JsValue::new(true)) };
                let tipo = ev.get(js_string!("type"), ctx)?.to_string(ctx)?.to_std_string_escaped().to_ascii_lowercase();
                let ok = disparar_evento_no(&est, id, &tipo, Some(ev.clone()), ctx);
                Ok(JsValue::new(ok))
            })
        };
        let _ = proto.set(js_string!("dispatchEvent"), f.to_js_function(ctx.realm()), false, ctx);
    }
    // click(), focus(), blur(), getBoundingClientRect()
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, _, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::undefined()) };
                executar_acao_clique(&est, id, ctx);
                Ok(JsValue::undefined())
            })
        };
        let _ = proto.set(js_string!("click"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, _, ctx| {
                if let Some(id) = obter_nid(this, ctx) {
                    est.borrow_mut().doc.foco = Some(id);
                    est.borrow_mut().acoes.push(AcaoHost::Redesenhar);
                }
                Ok(JsValue::undefined())
            })
        };
        let _ = proto.set(js_string!("focus"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, _, ctx| {
                if let Some(id) = obter_nid(this, ctx) {
                    let mut b = est.borrow_mut();
                    if b.doc.foco == Some(id) {
                        b.doc.foco = None;
                        b.acoes.push(AcaoHost::Redesenhar);
                    }
                }
                Ok(JsValue::undefined())
            })
        };
        let _ = proto.set(js_string!("blur"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |this, _, ctx| {
                let (x, y, w, h) = obter_nid(this, ctx)
                    .and_then(|id| est.borrow().rects_cache.get(&id).copied())
                    .unwrap_or((0.0, 0.0, 0.0, 0.0));
                let obj = ObjectInitializer::new(ctx)
                    .property(js_string!("x"), JsValue::new(x as f64), Attribute::all())
                    .property(js_string!("y"), JsValue::new(y as f64), Attribute::all())
                    .property(js_string!("left"), JsValue::new(x as f64), Attribute::all())
                    .property(js_string!("top"), JsValue::new(y as f64), Attribute::all())
                    .property(js_string!("width"), JsValue::new(w as f64), Attribute::all())
                    .property(js_string!("height"), JsValue::new(h as f64), Attribute::all())
                    .property(js_string!("right"), JsValue::new((x + w) as f64), Attribute::all())
                    .property(js_string!("bottom"), JsValue::new((y + h) as f64), Attribute::all())
                    .build();
                Ok(obj.into())
            })
        };
        let _ = proto.set(js_string!("getBoundingClientRect"), f.to_js_function(ctx.realm()), false, ctx);
    }

    // Getters/Setters de propriedades comuns
    let est = estado.clone();
    criar_getter_setter(
        &proto,
        "textContent",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::from(js_string!(""))) };
                Ok(JsValue::from(js_string!(e.borrow().doc.text_content(id))))
            })
        }),
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, args, ctx| {
                if let Some(id) = obter_nid(this, ctx) {
                    let s = if args.get_or_undefined(0).is_null_or_undefined() {
                        String::new()
                    } else {
                        arg_str(args, 0, ctx)
                    };
                    e.borrow_mut().doc.set_text_content(id, &s);
                }
                Ok(JsValue::undefined())
            })
        }),
        ctx,
    );
    criar_getter_setter(
        &proto,
        "innerText",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::from(js_string!(""))) };
                Ok(JsValue::from(js_string!(e.borrow().doc.text_content(id))))
            })
        }),
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, args, ctx| {
                if let Some(id) = obter_nid(this, ctx) {
                    let s = arg_str(args, 0, ctx);
                    e.borrow_mut().doc.set_text_content(id, &s);
                }
                Ok(JsValue::undefined())
            })
        }),
        ctx,
    );
    criar_getter_setter(
        &proto,
        "innerHTML",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::from(js_string!(""))) };
                Ok(JsValue::from(js_string!(e.borrow().doc.serializar_inner_html(id))))
            })
        }),
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, args, ctx| {
                if let Some(id) = obter_nid(this, ctx) {
                    let html = arg_str(args, 0, ctx);
                    e.borrow_mut().doc.set_inner_html(id, &html);
                }
                Ok(JsValue::undefined())
            })
        }),
        ctx,
    );
    criar_getter_setter(
        &proto,
        "outerHTML",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::from(js_string!(""))) };
                Ok(JsValue::from(js_string!(e.borrow().doc.serializar_outer_html(id))))
            })
        }),
        None,
        ctx,
    );
    for (prop, attr) in [
        ("id", "id"),
        ("className", "class"),
        ("href", "href"),
        ("download", "download"),
        ("src", "src"),
        ("type", "type"),
        ("name", "name"),
        ("placeholder", "placeholder"),
    ] {
        let e1 = est.clone();
        let e2 = est.clone();
        let a1 = attr;
        let a2 = attr;
        criar_getter_setter(
            &proto,
            prop,
            Some(unsafe {
                NativeFunction::from_closure(move |this, _, ctx| {
                    let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::from(js_string!(""))) };
                    let v = e1.borrow().doc.nos.get(id.0)
                        .and_then(|n| n.elem())
                        .and_then(|el| el.obter_attr(a1))
                        .unwrap_or("")
                        .to_string();
                    Ok(JsValue::from(js_string!(v)))
                })
            }),
            Some(unsafe {
                NativeFunction::from_closure(move |this, args, ctx| {
                    if let Some(id) = obter_nid(this, ctx) {
                        let s = arg_str(args, 0, ctx);
                        e2.borrow_mut().doc.definir_attr(id, a2, &s);
                    }
                    Ok(JsValue::undefined())
                })
            }),
            ctx,
        );
    }
    criar_getter_setter(
        &proto,
        "value",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::from(js_string!(""))) };
                Ok(JsValue::from(js_string!(e.borrow().doc.valor_controle(id))))
            })
        }),
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, args, ctx| {
                if let Some(id) = obter_nid(this, ctx) {
                    let v = arg_str(args, 0, ctx);
                    e.borrow_mut().doc.set_valor_controle(id, v);
                }
                Ok(JsValue::undefined())
            })
        }),
        ctx,
    );
    criar_getter_setter(
        &proto,
        "checked",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let c = obter_nid(this, ctx)
                    .and_then(|id| e.borrow().doc.nos.get(id.0).and_then(|n| n.elem()).map(|el| el.esta_checked()))
                    .unwrap_or(false);
                Ok(JsValue::new(c))
            })
        }),
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, args, ctx| {
                if let Some(id) = obter_nid(this, ctx) {
                    let b = args.get_or_undefined(0).to_boolean();
                    if let Some(el) = e.borrow_mut().doc.nos.get_mut(id.0).and_then(|n| n.elem_mut()) {
                        el.checked = Some(b);
                    }
                    e.borrow_mut().doc.marcar_sujo(true);
                }
                Ok(JsValue::undefined())
            })
        }),
        ctx,
    );
    criar_getter_setter(
        &proto,
        "selectedIndex",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let idx = obter_nid(this, ctx)
                    .map(|id| e.borrow().doc.select_selected_index(id))
                    .unwrap_or(-1);
                Ok(JsValue::new(idx))
            })
        }),
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, args, ctx| {
                if let Some(id) = obter_nid(this, ctx) {
                    let idx = args.get_or_undefined(0).as_number().unwrap_or(0.0) as i32;
                    e.borrow_mut().doc.set_select_selected_index(id, idx);
                }
                Ok(JsValue::undefined())
            })
        }),
        ctx,
    );
    criar_getter_setter(
        &proto,
        "tagName",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let t = obter_nid(this, ctx)
                    .and_then(|id| e.borrow().doc.nos.get(id.0).and_then(|n| n.tag()).map(|s| s.to_ascii_uppercase()))
                    .unwrap_or_default();
                Ok(JsValue::from(js_string!(t)))
            })
        }),
        None,
        ctx,
    );
    criar_getter_setter(
        &proto,
        "nodeName",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let t = obter_nid(this, ctx)
                    .and_then(|id| e.borrow().doc.nos.get(id.0).map(|n| match &n.tipo {
                        TipoNo::Element(el) => el.tag.to_ascii_uppercase(),
                        TipoNo::Text(_) => "#text".into(),
                        TipoNo::Comment(_) => "#comment".into(),
                        TipoNo::Document => "#document".into(),
                        TipoNo::DocumentFragment => "#document-fragment".into(),
                    }))
                    .unwrap_or_default();
                Ok(JsValue::from(js_string!(t)))
            })
        }),
        None,
        ctx,
    );
    criar_getter_setter(
        &proto,
        "nodeType",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let nt = obter_nid(this, ctx)
                    .and_then(|id| e.borrow().doc.nos.get(id.0).map(|n| match &n.tipo {
                        TipoNo::Element(_) => 1,
                        TipoNo::Text(_) => 3,
                        TipoNo::Comment(_) => 8,
                        TipoNo::Document => 9,
                        TipoNo::DocumentFragment => 11,
                    }))
                    .unwrap_or(0);
                Ok(JsValue::new(nt))
            })
        }),
        None,
        ctx,
    );
    criar_getter_setter(
        &proto,
        "parentNode",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let p = obter_nid(this, ctx).and_then(|id| e.borrow().doc.nos.get(id.0).and_then(|n| n.pai));
                Ok(envolver_no_ou_null(&e, p, ctx))
            })
        }),
        None,
        ctx,
    );
    criar_getter_setter(
        &proto,
        "parentElement",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let p = obter_nid(this, ctx)
                    .and_then(|id| e.borrow().doc.nos.get(id.0).and_then(|n| n.pai))
                    .filter(|p| e.borrow().doc.nos.get(p.0).is_some_and(|n| n.elem().is_some()));
                Ok(envolver_no_ou_null(&e, p, ctx))
            })
        }),
        None,
        ctx,
    );
    criar_getter_setter(
        &proto,
        "children",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsArray::new(ctx).into()) };
                let filhos = e.borrow().doc.filhos_elementos(id);
                Ok(lista_para_array(&e, filhos, ctx))
            })
        }),
        None,
        ctx,
    );
    criar_getter_setter(
        &proto,
        "childNodes",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsArray::new(ctx).into()) };
                let filhos = e.borrow().doc.nos.get(id.0).map(|n| n.filhos.clone()).unwrap_or_default();
                Ok(lista_para_array(&e, filhos, ctx))
            })
        }),
        None,
        ctx,
    );
    criar_getter_setter(
        &proto,
        "firstChild",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let f = obter_nid(this, ctx).and_then(|id| e.borrow().doc.nos.get(id.0).and_then(|n| n.filhos.first().copied()));
                Ok(envolver_no_ou_null(&e, f, ctx))
            })
        }),
        None,
        ctx,
    );
    criar_getter_setter(
        &proto,
        "lastChild",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let f = obter_nid(this, ctx).and_then(|id| e.borrow().doc.nos.get(id.0).and_then(|n| n.filhos.last().copied()));
                Ok(envolver_no_ou_null(&e, f, ctx))
            })
        }),
        None,
        ctx,
    );
    criar_getter_setter(
        &proto,
        "options",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsArray::new(ctx).into()) };
                let opts = e.borrow().doc.opcoes_select(id);
                Ok(lista_para_array(&e, opts, ctx))
            })
        }),
        None,
        ctx,
    );
    // style (acesso via setProperty/getProperty e propriedades mais usadas)
    criar_getter_setter(
        &proto,
        "style",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::undefined()) };
                Ok(criar_objeto_style(&e, id, ctx).into())
            })
        }),
        None,
        ctx,
    );
    // classList
    criar_getter_setter(
        &proto,
        "classList",
        Some(unsafe {
            let e = est.clone();
            NativeFunction::from_closure(move |this, _, ctx| {
                let Some(id) = obter_nid(this, ctx) else { return Ok(JsValue::undefined()) };
                Ok(criar_objeto_classlist(&e, id, ctx).into())
            })
        }),
        None,
        ctx,
    );

    proto
}

fn criar_objeto_style(estado: &Rc<RefCell<EstadoJs>>, id: NoId, ctx: &mut Context) -> JsObject {
    let e_set = estado.clone();
    let e_get = estado.clone();
    let e_csst = estado.clone();
    let set_prop = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            let prop = arg_str(args, 0, ctx).to_ascii_lowercase();
            let val = arg_str(args, 1, ctx);
            atualizar_estilo_inline(&e_set, id, &prop, &val);
            Ok(JsValue::undefined())
        })
    };
    let get_prop = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            let prop = arg_str(args, 0, ctx).to_ascii_lowercase();
            Ok(JsValue::from(js_string!(ler_estilo_inline(&e_get, id, &prop))))
        })
    };
    let obj = ObjectInitializer::new(ctx)
        .function(set_prop, js_string!("setProperty"), 2)
        .function(get_prop, js_string!("getPropertyValue"), 1)
        .build();
    for (camel, kebab) in [
        ("display", "display"),
        ("color", "color"),
        ("backgroundColor", "background-color"),
        ("background", "background"),
        ("fontSize", "font-size"),
        ("fontWeight", "font-weight"),
        ("width", "width"),
        ("height", "height"),
        ("visibility", "visibility"),
        ("textAlign", "text-align"),
        ("margin", "margin"),
        ("padding", "padding"),
    ] {
        let eg = estado.clone();
        let es = estado.clone();
        criar_getter_setter(
            &obj,
            camel,
            Some(unsafe {
                NativeFunction::from_closure(move |_, _, _ctx| {
                    Ok(JsValue::from(js_string!(ler_estilo_inline(&eg, id, kebab))))
                })
            }),
            Some(unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let v = arg_str(args, 0, ctx);
                    atualizar_estilo_inline(&es, id, kebab, &v);
                    Ok(JsValue::undefined())
                })
            }),
            ctx,
        );
    }
    criar_getter_setter(
        &obj,
        "cssText",
        Some(unsafe {
            let e = e_csst.clone();
            NativeFunction::from_closure(move |_, _, _ctx| {
                let s = e.borrow().doc.nos.get(id.0).and_then(|n| n.elem()).and_then(|el| el.obter_attr("style")).unwrap_or("").to_string();
                Ok(JsValue::from(js_string!(s)))
            })
        }),
        Some(unsafe {
            let e = e_csst.clone();
            NativeFunction::from_closure(move |_, args, ctx| {
                let s = arg_str(args, 0, ctx);
                e.borrow_mut().doc.definir_attr(id, "style", &s);
                Ok(JsValue::undefined())
            })
        }),
        ctx,
    );
    obj
}

fn ler_estilo_inline(estado: &Rc<RefCell<EstadoJs>>, id: NoId, prop: &str) -> String {
    let raw = estado
        .borrow()
        .doc
        .nos
        .get(id.0)
        .and_then(|n| n.elem())
        .and_then(|e| e.obter_attr("style"))
        .unwrap_or("")
        .to_string();
    css::parse_declaracoes(&raw)
        .into_iter()
        .rev()
        .find(|d| d.prop == prop)
        .map(|d| d.valor)
        .unwrap_or_default()
}

fn atualizar_estilo_inline(estado: &Rc<RefCell<EstadoJs>>, id: NoId, prop: &str, val: &str) {
    let raw = estado
        .borrow()
        .doc
        .nos
        .get(id.0)
        .and_then(|n| n.elem())
        .and_then(|e| e.obter_attr("style"))
        .unwrap_or("")
        .to_string();
    let mut decls = css::parse_declaracoes(&raw);
    decls.retain(|d| d.prop != prop);
    if !val.trim().is_empty() {
        decls.push(css::Declaracao { prop: prop.to_string(), valor: val.to_string(), importante: false });
    }
    let novo = decls
        .iter()
        .map(|d| format!("{}: {}", d.prop, d.valor))
        .collect::<Vec<_>>()
        .join("; ");
    estado.borrow_mut().doc.definir_attr(id, "style", &novo);
}

fn criar_objeto_classlist(estado: &Rc<RefCell<EstadoJs>>, id: NoId, ctx: &mut Context) -> JsObject {
    let ea = estado.clone();
    let er = estado.clone();
    let et = estado.clone();
    let ec = estado.clone();
    let add = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            let mut b = ea.borrow_mut();
            let mut cls = b.doc.nos.get(id.0).and_then(|n| n.elem()).map(|e| e.classes_cache.clone()).unwrap_or_default();
            for a in args {
                let s = a.to_string(ctx)?.to_std_string_escaped();
                if !s.is_empty() && !cls.contains(&s) { cls.push(s); }
            }
            b.doc.definir_attr(id, "class", &cls.join(" "));
            Ok(JsValue::undefined())
        })
    };
    let rem = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            let mut b = er.borrow_mut();
            let mut cls = b.doc.nos.get(id.0).and_then(|n| n.elem()).map(|e| e.classes_cache.clone()).unwrap_or_default();
            for a in args {
                let s = a.to_string(ctx)?.to_std_string_escaped();
                cls.retain(|c| c != &s);
            }
            b.doc.definir_attr(id, "class", &cls.join(" "));
            Ok(JsValue::undefined())
        })
    };
    let tog = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            let s = arg_str(args, 0, ctx);
            let mut b = et.borrow_mut();
            let mut cls = b.doc.nos.get(id.0).and_then(|n| n.elem()).map(|e| e.classes_cache.clone()).unwrap_or_default();
            let tem = if let Some(pos) = cls.iter().position(|c| c == &s) {
                cls.remove(pos);
                false
            } else {
                cls.push(s);
                true
            };
            b.doc.definir_attr(id, "class", &cls.join(" "));
            Ok(JsValue::new(tem))
        })
    };
    let con = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            let s = arg_str(args, 0, ctx);
            let ok = ec.borrow().doc.nos.get(id.0).and_then(|n| n.elem()).is_some_and(|e| e.tem_classe(&s));
            Ok(JsValue::new(ok))
        })
    };
    ObjectInitializer::new(ctx)
        .function(add, js_string!("add"), 1)
        .function(rem, js_string!("remove"), 1)
        .function(tog, js_string!("toggle"), 1)
        .function(con, js_string!("contains"), 1)
        .build()
}

fn executar_acao_clique(estado: &Rc<RefCell<EstadoJs>>, id: NoId, ctx: &mut Context) {
    let ok = disparar_evento_no(estado, id, "click", None, ctx);
    if !ok {
        return;
    }
    let (tag, href, download, tipo_in, form_id) = {
        let b = estado.borrow();
        let Some(e) = b.doc.nos.get(id.0).and_then(|n| n.elem()) else { return };
        let f = b.doc.ancestrais(id).into_iter().find(|a| b.doc.nos[a.0].tag() == Some("form"));
        (
            e.tag.clone(),
            e.obter_attr("href").map(|s| s.to_string()),
            e.obter_attr("download").map(|s| s.to_string()),
            e.input_type().to_ascii_lowercase(),
            f,
        )
    };
    if tag == "a" {
        if let Some(dl_nome) = download {
            if let Some(h) = href {
                let url_res = {
                    let b = estado.borrow();
                    b.rede.resolver_url(&b.url_atual, &h)
                };
                let dados = estado.borrow_mut().rede.buscar(&url_res).map(|r| r.corpo);
                if let Ok(bytes) = dados {
                    let nome = if dl_nome.trim().is_empty() {
                        "download.bin".to_string()
                    } else {
                        dl_nome
                    };
                    estado.borrow_mut().acoes.push(AcaoHost::BaixarArquivo {
                        nome_sugerido: nome,
                        dados: bytes,
                    });
                }
            }
            return;
        }
        if let Some(h) = href {
            if !h.starts_with('#') && !h.to_ascii_lowercase().starts_with("javascript:") {
                let url_res = {
                    let b = estado.borrow();
                    b.rede.resolver_url(&b.url_atual, &h)
                };
                estado.borrow_mut().acoes.push(AcaoHost::Navegar(url_res));
            }
        }
        return;
    }
    if tag == "input" && tipo_in == "checkbox" {
        let novo = {
            let mut b = estado.borrow_mut();
            let cur = b.doc.nos[id.0].elem().is_some_and(|e| e.esta_checked());
            if let Some(e) = b.doc.nos[id.0].elem_mut() { e.checked = Some(!cur); }
            b.doc.marcar_sujo(true);
            !cur
        };
        let _ = novo;
        disparar_evento_no(estado, id, "input", None, ctx);
        disparar_evento_no(estado, id, "change", None, ctx);
        return;
    }
    if (tag == "button" && tipo_in != "button" && tipo_in != "reset")
        || (tag == "input" && tipo_in == "submit")
    {
        if let Some(fid) = form_id {
            submeter_form(estado, fid, ctx);
        }
    }
}

pub fn submeter_form(estado: &Rc<RefCell<EstadoJs>>, form_id: NoId, ctx: &mut Context) {
    if !disparar_evento_no(estado, form_id, "submit", None, ctx) {
        return;
    }
    let (action, metodo, campos) = {
        let b = estado.borrow();
        let e = b.doc.nos[form_id.0].elem();
        let act = e.and_then(|el| el.obter_attr("action")).unwrap_or("").to_string();
        let met = e.and_then(|el| el.obter_attr("method")).unwrap_or("GET").to_ascii_uppercase();
        let mut pares: Vec<(String, String)> = Vec::new();
        for tag in ["input", "select", "textarea"] {
            for cid in b.doc.coletar_por_tag(form_id, tag, false) {
                if let Some(ce) = b.doc.nos[cid.0].elem() {
                    if let Some(nome) = ce.obter_attr("name") {
                        if ce.tag == "input" && matches!(ce.input_type(), "checkbox" | "radio") && !ce.esta_checked() {
                            continue;
                        }
                        pares.push((nome.to_string(), b.doc.valor_controle(cid)));
                    }
                }
            }
        }
        (act, met, pares)
    };
    let encoded: String = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(campos.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .finish();
    let dest = {
        let b = estado.borrow();
        if action.is_empty() { b.url_atual.clone() } else { b.rede.resolver_url(&b.url_atual, &action) }
    };
    if metodo == "POST" {
        let headers = vec![("Content-Type".into(), "application/x-www-form-urlencoded".into())];
        let resp_res = estado.borrow_mut().rede.requisicao("POST", &dest, &headers, Some(encoded.as_bytes()));
        if let Ok(resp) = resp_res {
            estado.borrow_mut().acoes.push(AcaoHost::Navegar(resp.url_final));
        }
    } else {
        let sep = if dest.contains('?') { '&' } else { '?' };
        let url_final = if encoded.is_empty() { dest } else { format!("{dest}{sep}{encoded}") };
        estado.borrow_mut().acoes.push(AcaoHost::Navegar(url_final));
    }
}

fn criar_objeto_evento(tipo: &str, ctx: &mut Context) -> JsObject {
    let cancelado = Rc::new(RefCell::new(false));
    let parado = Rc::new(RefCell::new(false));
    let c1 = cancelado.clone();
    let c2 = cancelado.clone();
    let p1 = parado.clone();
    let prevent = unsafe {
        NativeFunction::from_closure(move |_, _, _| {
            *c1.borrow_mut() = true;
            Ok(JsValue::undefined())
        })
    };
    let stop = unsafe {
        NativeFunction::from_closure(move |_, _, _| {
            *p1.borrow_mut() = true;
            Ok(JsValue::undefined())
        })
    };
    let obj = ObjectInitializer::new(ctx)
        .property(js_string!("type"), JsValue::from(js_string!(tipo)), Attribute::all())
        .property(js_string!("bubbles"), JsValue::new(true), Attribute::all())
        .property(js_string!("cancelable"), JsValue::new(true), Attribute::all())
        .function(prevent, js_string!("preventDefault"), 0)
        .function(stop, js_string!("stopPropagation"), 0)
        .build();
    criar_getter_setter(
        &obj,
        "defaultPrevented",
        Some(unsafe {
            NativeFunction::from_closure(move |_, _, _| Ok(JsValue::new(*c2.borrow())))
        }),
        None,
        ctx,
    );
    let _ = parado;
    obj
}

pub fn disparar_evento_no(
    estado: &Rc<RefCell<EstadoJs>>,
    alvo: NoId,
    tipo: &str,
    ev_opt: Option<JsObject>,
    ctx: &mut Context,
) -> bool {
    let ev = ev_opt.unwrap_or_else(|| criar_objeto_evento(tipo, ctx));
    let alvo_obj = envolver_no(estado, alvo, ctx);
    let _ = ev.set(js_string!("target"), JsValue::from(alvo_obj.clone()), false, ctx);
    let prop_on = format!("on{tipo}");

    // Caminho de bubbling: alvo -> ancestrais -> document -> window
    let mut caminho = vec![alvo.0];
    for a in estado.borrow().doc.ancestrais(alvo) {
        if a.0 != 0 {
            caminho.push(a.0);
        }
    }
    caminho.push(0); // document
    caminho.push(ALVO_WINDOW); // window

    for chave in caminho {
        let this_val = if chave == ALVO_WINDOW {
            JsValue::from(ctx.global_object())
        } else if chave == 0 {
            ctx.global_object().get(js_string!("document"), ctx).unwrap_or(JsValue::undefined())
        } else {
            JsValue::from(envolver_no(estado, NoId(chave), ctx))
        };
        let _ = ev.set(js_string!("currentTarget"), this_val.clone(), false, ctx);

        // Handler inline (onclick, etc.)
        if let Some(obj) = this_val.as_object() {
            if let Ok(h) = obj.get(js_string!(prop_on.as_str()), ctx) {
                if let Some(cb) = h.as_callable() {
                    let _ = cb.call(&this_val, &[JsValue::from(ev.clone())], ctx);
                }
            }
        }
        let cbs: Vec<JsObject> = estado
            .borrow()
            .listeners
            .get(&chave)
            .map(|v| v.iter().filter(|e| e.tipo == tipo).map(|e| e.callback.clone()).collect())
            .unwrap_or_default();
        for cb in cbs {
            if cb.is_callable() {
                let _ = cb.call(&this_val, &[JsValue::from(ev.clone())], ctx);
            } else if let Ok(hl) = cb.get(js_string!("handleEvent"), ctx) {
                if let Some(f) = hl.as_callable() {
                    let _ = f.call(&JsValue::from(cb.clone()), &[JsValue::from(ev.clone())], ctx);
                }
            }
        }
    }

    let _ = ctx.run_jobs();
    !ev.get(js_string!("defaultPrevented"), ctx)
        .map(|v| v.to_boolean())
        .unwrap_or(false)
}

impl MotorJs {
    pub fn novo(url: String, doc: Documento, rede: ClienteRede, folhas: FolhaEstilos, vp_w: f32, vp_h: f32) -> Self {
        let mut ctx = Context::default();
        let estado = Rc::new(RefCell::new(EstadoJs::novo(url, doc, rede, folhas, vp_w, vp_h)));
        let proto = construir_proto_elemento(&estado, &mut ctx);
        estado.borrow_mut().proto_elem = Some(proto);
        instalar_globais(&estado, &mut ctx);
        Self { ctx, estado }
    }

    pub fn executar_script(&mut self, codigo: &str) {
        let _ = self.ctx.eval(Source::from_bytes(codigo.as_bytes()));
        let _ = self.ctx.run_jobs();
    }

    pub fn disparar_evento_window(&mut self, tipo: &str) {
        let ev = criar_objeto_evento(tipo, &mut self.ctx);
        let g = JsValue::from(self.ctx.global_object());
        let prop_on = format!("on{tipo}");
        if let Ok(h) = self.ctx.global_object().get(js_string!(prop_on.as_str()), &mut self.ctx) {
            if let Some(cb) = h.as_callable() {
                let _ = cb.call(&g, &[JsValue::from(ev.clone())], &mut self.ctx);
            }
        }
        let cbs: Vec<JsObject> = self
            .estado
            .borrow()
            .listeners
            .get(&ALVO_WINDOW)
            .map(|v| v.iter().filter(|e| e.tipo == tipo).map(|e| e.callback.clone()).collect())
            .unwrap_or_default();
        for cb in cbs {
            let _ = cb.call(&g, &[JsValue::from(ev.clone())], &mut self.ctx);
        }
        let _ = self.ctx.run_jobs();
    }

    pub fn disparar_evento_document(&mut self, tipo: &str) {
        let ev = criar_objeto_evento(tipo, &mut self.ctx);
        let doc_val = self.ctx.global_object().get(js_string!("document"), &mut self.ctx).unwrap_or(JsValue::undefined());
        let cbs: Vec<JsObject> = self
            .estado
            .borrow()
            .listeners
            .get(&0)
            .map(|v| v.iter().filter(|e| e.tipo == tipo).map(|e| e.callback.clone()).collect())
            .unwrap_or_default();
        for cb in cbs {
            let _ = cb.call(&doc_val, &[JsValue::from(ev.clone())], &mut self.ctx);
        }
        let _ = self.ctx.run_jobs();
    }

    pub fn disparar_clique(&mut self, alvo: NoId) {
        executar_acao_clique(&self.estado, alvo, &mut self.ctx);
    }

    pub fn disparar_input(&mut self, alvo: NoId) {
        disparar_evento_no(&self.estado, alvo, "input", None, &mut self.ctx);
    }

    pub fn disparar_change(&mut self, alvo: NoId) {
        disparar_evento_no(&self.estado, alvo, "change", None, &mut self.ctx);
    }

    pub fn disparar_tecla(&mut self, alvo: NoId, tipo: &str, key: &str, ctrl: bool, shift: bool, alt: bool) -> bool {
        let ev = criar_objeto_evento(tipo, &mut self.ctx);
        let _ = ev.set(js_string!("key"), JsValue::from(js_string!(key)), false, &mut self.ctx);
        let _ = ev.set(js_string!("code"), JsValue::from(js_string!(key)), false, &mut self.ctx);
        let _ = ev.set(js_string!("ctrlKey"), JsValue::new(ctrl), false, &mut self.ctx);
        let _ = ev.set(js_string!("shiftKey"), JsValue::new(shift), false, &mut self.ctx);
        let _ = ev.set(js_string!("altKey"), JsValue::new(alt), false, &mut self.ctx);
        disparar_evento_no(&self.estado, alvo, tipo, Some(ev), &mut self.ctx)
    }

    pub fn disparar_timers_vencidos(&mut self) -> bool {
        let agora = Instant::now();
        let mut prontos = Vec::new();
        {
            let mut b = self.estado.borrow_mut();
            let mut i = 0;
            while i < b.timers.len() {
                if b.timers[i].vence <= agora {
                    let mut t = b.timers.remove(i);
                    prontos.push(t.callback.clone());
                    if let Some(iv) = t.intervalo {
                        t.vence = agora + iv;
                        b.timers.push(t);
                    }
                } else {
                    i += 1;
                }
            }
        }
        if prontos.is_empty() {
            return false;
        }
        let g = JsValue::from(self.ctx.global_object());
        for cb in prontos {
            let _ = cb.call(&g, &[], &mut self.ctx);
        }
        let _ = self.ctx.run_jobs();
        true
    }
}

fn instalar_globais(estado: &Rc<RefCell<EstadoJs>>, ctx: &mut Context) {
    let global = ctx.global_object();
    let _ = global.set(js_string!("window"), JsValue::from(global.clone()), false, ctx);
    let _ = global.set(js_string!("self"), JsValue::from(global.clone()), false, ctx);

    // document
    let doc_obj = construir_document(estado, ctx);
    let _ = global.set(js_string!("document"), JsValue::from(doc_obj), false, ctx);

    // navigator + clipboard
    let nav = construir_navigator(estado, ctx);
    let _ = global.set(js_string!("navigator"), JsValue::from(nav), false, ctx);

    // window.addEventListener / removeEventListener
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |_, args, ctx| {
                let tipo = arg_str(args, 0, ctx).to_ascii_lowercase();
                if let Some(cb) = args.get_or_undefined(1).as_object() {
                    est.borrow_mut().listeners.entry(ALVO_WINDOW).or_default().push(ListenerEntry { tipo, callback: cb.clone() });
                }
                Ok(JsValue::undefined())
            })
        };
        let _ = global.set(js_string!("addEventListener"), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |_, args, ctx| {
                let tipo = arg_str(args, 0, ctx).to_ascii_lowercase();
                if let Some(cb) = args.get_or_undefined(1).as_object() {
                    if let Some(v) = est.borrow_mut().listeners.get_mut(&ALVO_WINDOW) {
                        v.retain(|e| !(e.tipo == tipo && e.callback == *cb));
                    }
                }
                Ok(JsValue::undefined())
            })
        };
        let _ = global.set(js_string!("removeEventListener"), f.to_js_function(ctx.realm()), false, ctx);
    }

    // Timers
    for (nome, eh_interval) in [("setTimeout", false), ("setInterval", true)] {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |_, args, _ctx| {
                let Some(cb) = args.get_or_undefined(0).as_object() else { return Ok(JsValue::new(0)) };
                let ms = args.get(1).and_then(|v| v.as_number()).unwrap_or(0.0).max(0.0) as u64;
                let dur = Duration::from_millis(ms);
                let mut b = est.borrow_mut();
                let id = b.proximo_timer;
                b.proximo_timer += 1;
                b.timers.push(TimerEntry {
                    id,
                    vence: Instant::now() + dur,
                    intervalo: if eh_interval { Some(dur.max(Duration::from_millis(16))) } else { None },
                    callback: cb.clone(),
                });
                Ok(JsValue::new(id))
            })
        };
        let _ = global.set(js_string!(nome), f.to_js_function(ctx.realm()), false, ctx);
    }
    for nome in ["clearTimeout", "clearInterval"] {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |_, args, _| {
                if let Some(id) = args.get(0).and_then(|v| v.as_number()) {
                    est.borrow_mut().timers.retain(|t| t.id != id as u32);
                }
                Ok(JsValue::undefined())
            })
        };
        let _ = global.set(js_string!(nome), f.to_js_function(ctx.realm()), false, ctx);
    }
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |_, args, _| {
                if let Some(cb) = args.get_or_undefined(0).as_object() {
                    let mut b = est.borrow_mut();
                    let id = b.proximo_timer;
                    b.proximo_timer += 1;
                    b.timers.push(TimerEntry {
                        id,
                        vence: Instant::now() + Duration::from_millis(16),
                        intervalo: None,
                        callback: cb.clone(),
                    });
                    return Ok(JsValue::new(id));
                }
                Ok(JsValue::new(0))
            })
        };
        let _ = global.set(js_string!("requestAnimationFrame"), f.to_js_function(ctx.realm()), false, ctx);
    }
    let _ = global.set(
        js_string!("cancelAnimationFrame"),
        NativeFunction::from_fn_ptr(|_, _, _| Ok(JsValue::undefined())).to_js_function(ctx.realm()),
        false,
        ctx,
    );

    // alert / confirm / prompt
    {
        let est = estado.clone();
        let f = unsafe {
            NativeFunction::from_closure(move |_, args, ctx| {
                let msg = arg_str(args, 0, ctx);
                est.borrow_mut().acoes.push(AcaoHost::Alerta(msg));
                Ok(JsValue::undefined())
            })
        };
        let _ = global.set(js_string!("alert"), f.to_js_function(ctx.realm()), false, ctx);
    }
    let _ = global.set(js_string!("confirm"), NativeFunction::from_fn_ptr(|_, _, _| Ok(JsValue::new(true))).to_js_function(ctx.realm()), false, ctx);
    let _ = global.set(js_string!("prompt"), NativeFunction::from_fn_ptr(|_, args, _| Ok(args.get(1).cloned().unwrap_or(JsValue::null()))).to_js_function(ctx.realm()), false, ctx);

    // atob / btoa
    let _ = global.set(
        js_string!("btoa"),
        NativeFunction::from_fn_ptr(|_, args, ctx| {
            let s = arg_str(args, 0, ctx);
            let bytes: Vec<u8> = s.chars().map(|c| c as u8).collect();
            Ok(JsValue::from(js_string!(base64::engine::general_purpose::STANDARD.encode(bytes))))
        }).to_js_function(ctx.realm()),
        false,
        ctx,
    );
    let _ = global.set(
        js_string!("atob"),
        NativeFunction::from_fn_ptr(|_, args, ctx| {
            let s = arg_str(args, 0, ctx);
            let bytes = base64::engine::general_purpose::STANDARD.decode(s.trim()).unwrap_or_default();
            let out: String = bytes.into_iter().map(|b| b as char).collect();
            Ok(JsValue::from(js_string!(out)))
        }).to_js_function(ctx.realm()),
        false,
        ctx,
    );

    // console
    let console = ObjectInitializer::new(ctx)
        .function(NativeFunction::from_fn_ptr(|_, _, _| Ok(JsValue::undefined())), js_string!("log"), 0)
        .function(NativeFunction::from_fn_ptr(|_, _, _| Ok(JsValue::undefined())), js_string!("warn"), 0)
        .function(NativeFunction::from_fn_ptr(|_, _, _| Ok(JsValue::undefined())), js_string!("error"), 0)
        .function(NativeFunction::from_fn_ptr(|_, _, _| Ok(JsValue::undefined())), js_string!("info"), 0)
        .build();
    let _ = global.set(js_string!("console"), JsValue::from(console), false, ctx);

    // performance.now()
    let est_p = estado.clone();
    let perf = ObjectInitializer::new(ctx)
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, _, _| {
                    Ok(JsValue::new(est_p.borrow().inicio.elapsed().as_secs_f64() * 1000.0))
                })
            },
            js_string!("now"),
            0,
        )
        .build();
    let _ = global.set(js_string!("performance"), JsValue::from(perf), false, ctx);

    // Option(text, value, defaultSelected, selected)
    {
        let est = estado.clone();
        let opt_ctor = unsafe {
            NativeFunction::from_closure(move |_, args, ctx| {
                let text = if args.is_empty() { String::new() } else { arg_str(args, 0, ctx) };
                let value = args.get(1).filter(|v| !v.is_undefined()).map(|v| v.to_string(ctx).map(|s| s.to_std_string_escaped()).unwrap_or_default());
                let selected = args.get(3).is_some_and(|v| v.to_boolean());
                let nid = {
                    let mut b = est.borrow_mut();
                    let mut attrs = Vec::new();
                    if let Some(v) = value { attrs.push(("value".into(), v)); }
                    if selected { attrs.push(("selected".into(), String::new())); }
                    let o = b.doc.criar_elemento("option", attrs);
                    if !text.is_empty() {
                        let t = b.doc.criar_texto(&text);
                        b.doc.append_child(o, t);
                    }
                    o
                };
                Ok(JsValue::from(envolver_no(&est, nid, ctx)))
            })
        };
        let opt_fn = FunctionObjectBuilder::new(ctx.realm(), opt_ctor).name(js_string!("Option")).length(4).constructor(true).build();
        let _ = global.set(js_string!("Option"), opt_fn, false, ctx);
    }

    // Blob(parts, options)
    {
        let blob_ctor = NativeFunction::from_fn_ptr(|_, args, ctx| {
            let mut bytes = Vec::new();
            if let Some(parts) = args.get(0).and_then(|v| v.as_object()) {
                let len = parts.get(js_string!("length"), ctx)?.as_number().unwrap_or(0.0) as usize;
                for i in 0..len {
                    let item = parts.get(i, ctx)?;
                    bytes.extend_from_slice(&ler_bytes_de_js(&item, ctx));
                }
            }
            let mime = args
                .get(1)
                .and_then(|v| v.as_object())
                .and_then(|o| o.get(js_string!("type"), ctx).ok())
                .filter(|v| !v.is_undefined())
                .and_then(|v| v.to_string(ctx).ok())
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            Ok(JsValue::from(criar_blob_obj(bytes, mime, ctx)))
        });
        let blob_fn = FunctionObjectBuilder::new(ctx.realm(), blob_ctor).name(js_string!("Blob")).length(2).constructor(true).build();
        let _ = global.set(js_string!("Blob"), blob_fn, false, ctx);
    }

    // ClipboardItem(items)
    {
        let ci_ctor = NativeFunction::from_fn_ptr(|_, args, ctx| {
            let mapa = JsObject::with_object_proto(ctx.intrinsics());
            let types = JsArray::new(ctx);
            if let Some(src) = args.get(0).and_then(|v| v.as_object()) {
                if let Ok(keys) = src.own_property_keys(ctx) {
                    for k in keys {
                        if let Ok(val) = src.get(k.clone(), ctx) {
                            let ks = match k {
                                boa_engine::property::PropertyKey::String(s) => s.to_std_string_escaped(),
                                boa_engine::property::PropertyKey::Index(i) => i.get().to_string(),
                                boa_engine::property::PropertyKey::Symbol(_) => continue,
                            };
                            let _ = types.push(js_string!(ks.clone()), ctx);
                            let _ = mapa.set(js_string!(ks), val, false, ctx);
                        }
                    }
                }
            }
            let m2 = mapa.clone();
            let get_type = unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let t = arg_str(args, 0, ctx);
                    let v = m2.get(js_string!(t), ctx)?;
                    resolver_promise_valor(v, ctx)
                })
            };
            let obj = ObjectInitializer::new(ctx)
                .property(js_string!("types"), types, Attribute::READONLY)
                .property(js_string!("__items"), mapa, Attribute::empty())
                .function(get_type, js_string!("getType"), 1)
                .build();
            Ok(obj.into())
        });
        let ci_fn = FunctionObjectBuilder::new(ctx.realm(), ci_ctor).name(js_string!("ClipboardItem")).length(1).constructor(true).build();
        let _ = global.set(js_string!("ClipboardItem"), ci_fn, false, ctx);
    }

    // URL + createObjectURL / revokeObjectURL
    {
        let est1 = estado.clone();
        let est2 = estado.clone();
        let create_obj_url = unsafe {
            NativeFunction::from_closure(move |_, args, ctx| {
                let Some(blob_obj) = args.get(0).and_then(|v| v.as_object()) else {
                    return Ok(JsValue::from(js_string!("")));
                };
                let mime = blob_obj.get(js_string!("type"), ctx).ok().and_then(|v| v.to_string(ctx).ok()).map(|s| s.to_std_string_escaped()).unwrap_or_default();
                let bytes = ler_bytes_de_js(&JsValue::from(blob_obj.clone()), ctx);
                let url = est1.borrow_mut().rede.registrar_blob(mime, bytes);
                Ok(JsValue::from(js_string!(url)))
            })
        };
        let revoke_obj_url = unsafe {
            NativeFunction::from_closure(move |_, args, ctx| {
                let u = arg_str(args, 0, ctx);
                est2.borrow_mut().rede.revogar_blob(&u);
                Ok(JsValue::undefined())
            })
        };
        let url_ctor = NativeFunction::from_fn_ptr(|_, args, ctx| {
            let s = arg_str(args, 0, ctx);
            let base = args.get(1).filter(|v| !v.is_undefined()).and_then(|v| v.to_string(ctx).ok()).map(|x| x.to_std_string_escaped());
            let parsed = match base {
                Some(b) => url::Url::parse(&b).and_then(|bu| bu.join(&s)),
                None => url::Url::parse(&s),
            };
            let Ok(u) = parsed else {
                return Err(JsError::from_opaque(JsValue::from(js_string!("URL inválida"))));
            };
            let obj = ObjectInitializer::new(ctx)
                .property(js_string!("href"), JsValue::from(js_string!(u.as_str())), Attribute::all())
                .property(js_string!("protocol"), JsValue::from(js_string!(format!("{}:", u.scheme()))), Attribute::all())
                .property(js_string!("host"), JsValue::from(js_string!(u.host_str().unwrap_or(""))), Attribute::all())
                .property(js_string!("hostname"), JsValue::from(js_string!(u.host_str().unwrap_or(""))), Attribute::all())
                .property(js_string!("pathname"), JsValue::from(js_string!(u.path())), Attribute::all())
                .property(js_string!("search"), JsValue::from(js_string!(u.query().map(|q| format!("?{q}")).unwrap_or_default())), Attribute::all())
                .property(js_string!("hash"), JsValue::from(js_string!(u.fragment().map(|f| format!("#{f}")).unwrap_or_default())), Attribute::all())
                .property(js_string!("origin"), JsValue::from(js_string!(u.origin().ascii_serialization())), Attribute::all())
                .function(NativeFunction::from_fn_ptr(|this, _, ctx| {
                    this.as_object().unwrap().get(js_string!("href"), ctx)
                }), js_string!("toString"), 0)
                .build();
            Ok(obj.into())
        });
        let url_fn = FunctionObjectBuilder::new(ctx.realm(), url_ctor).name(js_string!("URL")).length(1).constructor(true).build();
        let _ = url_fn.set(js_string!("createObjectURL"), create_obj_url.to_js_function(ctx.realm()), false, ctx);
        let _ = url_fn.set(js_string!("revokeObjectURL"), revoke_obj_url.to_js_function(ctx.realm()), false, ctx);
        let _ = global.set(js_string!("URL"), url_fn, false, ctx);
    }

    // localStorage / sessionStorage
    for (nome, eh_local) in [("localStorage", true), ("sessionStorage", false)] {
        let storage = construir_storage(estado, eh_local, ctx);
        let _ = global.set(js_string!(nome), JsValue::from(storage), false, ctx);
    }

    // location
    let loc = construir_location(estado, ctx);
    let _ = global.set(js_string!("location"), JsValue::from(loc), false, ctx);

    // Event / CustomEvent
    let ev_ctor = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let tipo = arg_str(args, 0, ctx);
        Ok(JsValue::from(criar_objeto_evento(&tipo, ctx)))
    });
    let ev_fn = FunctionObjectBuilder::new(ctx.realm(), ev_ctor.clone()).name(js_string!("Event")).length(1).constructor(true).build();
    let cev_fn = FunctionObjectBuilder::new(ctx.realm(), ev_ctor).name(js_string!("CustomEvent")).length(1).constructor(true).build();
    let _ = global.set(js_string!("Event"), ev_fn, false, ctx);
    let _ = global.set(js_string!("CustomEvent"), cev_fn, false, ctx);

    // fetch(url, init)
    {
        let est = estado.clone();
        let fetch_fn = unsafe {
            NativeFunction::from_closure(move |_, args, ctx| {
                let raw_url = arg_str(args, 0, ctx);
                let mut metodo = "GET".to_string();
                let mut headers = Vec::new();
                let mut corpo: Option<Vec<u8>> = None;
                if let Some(init) = args.get(1).and_then(|v| v.as_object()) {
                    if let Ok(m) = init.get(js_string!("method"), ctx) {
                        if !m.is_undefined() {
                            metodo = m.to_string(ctx)?.to_std_string_escaped().to_ascii_uppercase();
                        }
                    }
                    if let Ok(h) = init.get(js_string!("headers"), ctx) {
                        if let Some(ho) = h.as_object() {
                            if let Ok(keys) = ho.own_property_keys(ctx) {
                                for k in keys {
                                    if let boa_engine::property::PropertyKey::String(ks) = k {
                                        let kn = ks.to_std_string_escaped();
                                        let kv = ho.get(ks, ctx)?.to_string(ctx)?.to_std_string_escaped();
                                        headers.push((kn, kv));
                                    }
                                }
                            }
                        }
                    }
                    if let Ok(b) = init.get(js_string!("body"), ctx) {
                        if !b.is_undefined() && !b.is_null() {
                            corpo = Some(ler_bytes_de_js(&b, ctx));
                        }
                    }
                }
                let url_res = {
                    let b = est.borrow();
                    b.rede.resolver_url(&b.url_atual, &raw_url)
                };
                match est.borrow_mut().rede.requisicao(&metodo, &url_res, &headers, corpo.as_deref()) {
                    Ok(resp) => {
                        let txt = resp.texto();
                        let txt_j = txt.clone();
                        let status = resp.status;
                        let ok = (200..300).contains(&status);
                        let resp_obj = ObjectInitializer::new(ctx)
                            .property(js_string!("ok"), JsValue::new(ok), Attribute::READONLY)
                            .property(js_string!("status"), JsValue::new(status as i32), Attribute::READONLY)
                            .property(js_string!("url"), JsValue::from(js_string!(resp.url_final)), Attribute::READONLY)
                            .function(
                                NativeFunction::from_closure(move |_, _, ctx| resolver_promise_valor(JsValue::from(js_string!(txt.as_str())), ctx)),
                                js_string!("text"),
                                0,
                            )
                            .function(
                                NativeFunction::from_closure(move |_, _, ctx| {
                                    let json_fn = ctx.global_object().get(js_string!("JSON"), ctx)?;
                                    let parse = json_fn.as_object().unwrap().get(js_string!("parse"), ctx)?;
                                    let val = parse.as_callable().unwrap().call(&json_fn, &[JsValue::from(js_string!(txt_j.as_str()))], ctx)?;
                                    resolver_promise_valor(val, ctx)
                                }),
                                js_string!("json"),
                                0,
                            )
                            .build();
                        resolver_promise_valor(resp_obj.into(), ctx)
                    }
                    Err(e) => rejeitar_promise_valor(JsValue::from(js_string!(e)), ctx),
                }
            })
        };
        let _ = global.set(js_string!("fetch"), fetch_fn.to_js_function(ctx.realm()), false, ctx);
    }

    // XMLHttpRequest básico
    {
        let est = estado.clone();
        let xhr_ctor = unsafe {
            NativeFunction::from_closure(move |_, _, ctx| {
                let m_state = Rc::new(RefCell::new((String::from("GET"), String::new(), Vec::<(String, String)>::new())));
                let m1 = m_state.clone();
                let m2 = m_state.clone();
                let m3 = m_state.clone();
                let e_send = est.clone();
                let open_fn = NativeFunction::from_closure(move |_, args, ctx| {
                    let met = arg_str(args, 0, ctx).to_ascii_uppercase();
                    let url = arg_str(args, 1, ctx);
                    let mut st = m1.borrow_mut();
                    st.0 = met;
                    st.1 = url;
                    Ok(JsValue::undefined())
                });
                let hdr_fn = NativeFunction::from_closure(move |_, args, ctx| {
                    m2.borrow_mut().2.push((arg_str(args, 0, ctx), arg_str(args, 1, ctx)));
                    Ok(JsValue::undefined())
                });
                let send_fn = NativeFunction::from_closure(move |this, args, ctx| {
                    let (met, raw_url, hdrs) = m3.borrow().clone();
                    let corpo = args.get(0).filter(|v| !v.is_null_or_undefined()).map(|v| ler_bytes_de_js(v, ctx));
                    let url_res = {
                        let b = e_send.borrow();
                        b.rede.resolver_url(&b.url_atual, &raw_url)
                    };
                    if let Ok(resp) = e_send.borrow_mut().rede.requisicao(&met, &url_res, &hdrs, corpo.as_deref()) {
                        if let Some(obj) = this.as_object() {
                            let _ = obj.set(js_string!("readyState"), JsValue::new(4), false, ctx);
                            let _ = obj.set(js_string!("status"), JsValue::new(resp.status as i32), false, ctx);
                            let _ = obj.set(js_string!("responseText"), JsValue::from(js_string!(resp.texto())), false, ctx);
                            if let Ok(onload) = obj.get(js_string!("onload"), ctx) {
                                if let Some(cb) = onload.as_callable() {
                                    let _ = cb.call(this, &[], ctx);
                                }
                            }
                            if let Ok(orsc) = obj.get(js_string!("onreadystatechange"), ctx) {
                                if let Some(cb) = orsc.as_callable() {
                                    let _ = cb.call(this, &[], ctx);
                                }
                            }
                        }
                    }
                    Ok(JsValue::undefined())
                });
                let obj = ObjectInitializer::new(ctx)
                    .property(js_string!("readyState"), JsValue::new(0), Attribute::all())
                    .property(js_string!("status"), JsValue::new(0), Attribute::all())
                    .property(js_string!("responseText"), JsValue::from(js_string!("")), Attribute::all())
                    .function(open_fn, js_string!("open"), 2)
                    .function(hdr_fn, js_string!("setRequestHeader"), 2)
                    .function(send_fn, js_string!("send"), 1)
                    .build();
                Ok(obj.into())
            })
        };
        let xhr_fn = FunctionObjectBuilder::new(ctx.realm(), xhr_ctor).name(js_string!("XMLHttpRequest")).length(0).constructor(true).build();
        let _ = global.set(js_string!("XMLHttpRequest"), xhr_fn, false, ctx);
    }

    // window.getComputedStyle
    {
        let est = estado.clone();
        let gcs = unsafe {
            NativeFunction::from_closure(move |_, args, ctx| {
                let nid = obter_nid(args.get_or_undefined(0), ctx);
                let computed = nid.map(|id| {
                    let b = est.borrow();
                    let all = b.folhas.computar_arvore(&b.doc, b.vp_w, b.vp_h);
                    all.get(id.0).cloned().unwrap_or_default()
                }).unwrap_or_default();
                let obj = ObjectInitializer::new(ctx)
                    .function(
                        NativeFunction::from_closure(move |_, args, ctx| {
                            let p = arg_str(args, 0, ctx);
                            Ok(JsValue::from(js_string!(computed.to_css_prop(&p))))
                        }),
                        js_string!("getPropertyValue"),
                        1,
                    )
                    .build();
                Ok(obj.into())
            })
        };
        let _ = global.set(js_string!("getComputedStyle"), gcs.to_js_function(ctx.realm()), false, ctx);
    }

    // Shim de Function via indirect eval para contornar bug de escopo em CreateDynamicFunction do boa_engine 0.20.0.
    let _ = ctx.eval(Source::from_bytes(
        br#"(function() {
          const _OrigFunction = globalThis.Function;
          const _eval = globalThis.eval;
          function Function(...args) {
            const body = args.length ? String(args[args.length - 1]) : "";
            const params = args.slice(0, -1).map(String).join(",");
            return (0, _eval)("(function anonymous(" + params + "\n) {\n" + body + "\n})");
          }
          Function.prototype = _OrigFunction.prototype;
          Object.defineProperty(_OrigFunction.prototype, "constructor", {
            value: Function, writable: true, configurable: true
          });
          globalThis.Function = Function;
        })();"#,
    ));
}

fn construir_document(estado: &Rc<RefCell<EstadoJs>>, ctx: &mut Context) -> JsObject {
    let e_gid = estado.clone();
    let e_qs = estado.clone();
    let e_qsa = estado.clone();
    let e_gt = estado.clone();
    let e_gc = estado.clone();
    let e_ce = estado.clone();
    let e_ct = estado.clone();
    let e_cf = estado.clone();
    let e_al = estado.clone();
    let e_rl = estado.clone();
    let e_exec = estado.clone();
    let e_title_g = estado.clone();
    let e_title_s = estado.clone();
    let e_cookie_g = estado.clone();
    let e_cookie_s = estado.clone();
    let e_body = estado.clone();
    let e_head = estado.clone();
    let e_de = estado.clone();
    let e_rs = estado.clone();

    let doc = ObjectInitializer::new(ctx)
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let id_s = arg_str(args, 0, ctx);
                    let achado = e_gid.borrow().doc.get_element_by_id(&id_s);
                    Ok(envolver_no_ou_null(&e_gid, achado, ctx))
                })
            },
            js_string!("getElementById"),
            1,
        )
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let sel = arg_str(args, 0, ctx);
                    let achado = css::query_selector_all(&e_qs.borrow().doc, NoId(0), &sel).into_iter().next();
                    Ok(envolver_no_ou_null(&e_qs, achado, ctx))
                })
            },
            js_string!("querySelector"),
            1,
        )
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let sel = arg_str(args, 0, ctx);
                    let ids = css::query_selector_all(&e_qsa.borrow().doc, NoId(0), &sel);
                    Ok(lista_para_array(&e_qsa, ids, ctx))
                })
            },
            js_string!("querySelectorAll"),
            1,
        )
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let tag = arg_str(args, 0, ctx);
                    let ids = e_gt.borrow().doc.coletar_por_tag(NoId(0), &tag, false);
                    Ok(lista_para_array(&e_gt, ids, ctx))
                })
            },
            js_string!("getElementsByTagName"),
            1,
        )
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let s = arg_str(args, 0, ctx);
                    let cls: Vec<&str> = s.split_ascii_whitespace().collect();
                    let ids = e_gc.borrow().doc.coletar_por_classe(NoId(0), &cls);
                    Ok(lista_para_array(&e_gc, ids, ctx))
                })
            },
            js_string!("getElementsByClassName"),
            1,
        )
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let tag = arg_str(args, 0, ctx);
                    let nid = e_ce.borrow_mut().doc.criar_elemento(&tag, Vec::new());
                    Ok(JsValue::from(envolver_no(&e_ce, nid, ctx)))
                })
            },
            js_string!("createElement"),
            1,
        )
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let t = arg_str(args, 0, ctx);
                    let nid = e_ct.borrow_mut().doc.criar_texto(&t);
                    Ok(JsValue::from(envolver_no(&e_ct, nid, ctx)))
                })
            },
            js_string!("createTextNode"),
            1,
        )
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, _, ctx| {
                    let nid = e_cf.borrow_mut().doc.criar_fragmento();
                    Ok(JsValue::from(envolver_no(&e_cf, nid, ctx)))
                })
            },
            js_string!("createDocumentFragment"),
            0,
        )
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let tipo = arg_str(args, 0, ctx).to_ascii_lowercase();
                    if let Some(cb) = args.get_or_undefined(1).as_object() {
                        e_al.borrow_mut().listeners.entry(0).or_default().push(ListenerEntry { tipo, callback: cb.clone() });
                    }
                    Ok(JsValue::undefined())
                })
            },
            js_string!("addEventListener"),
            2,
        )
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let tipo = arg_str(args, 0, ctx).to_ascii_lowercase();
                    if let Some(cb) = args.get_or_undefined(1).as_object() {
                        if let Some(v) = e_rl.borrow_mut().listeners.get_mut(&0) {
                            v.retain(|e| !(e.tipo == tipo && e.callback == *cb));
                        }
                    }
                    Ok(JsValue::undefined())
                })
            },
            js_string!("removeEventListener"),
            2,
        )
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let cmd = arg_str(args, 0, ctx).to_ascii_lowercase();
                    if cmd == "copy" {
                        e_exec.borrow_mut().clipboard_pendente = Some((None, None));
                        let ev = criar_objeto_evento("copy", ctx);
                        let e_sd = e_exec.clone();
                        let clip_data = ObjectInitializer::new(ctx)
                            .function(
                                NativeFunction::from_closure(move |_, args, ctx| {
                                    let fmt = arg_str(args, 0, ctx).to_ascii_lowercase();
                                    let val = arg_str(args, 1, ctx);
                                    let mut b = e_sd.borrow_mut();
                                    let entry = b.clipboard_pendente.get_or_insert((None, None));
                                    if fmt == "text/html" {
                                        entry.0 = Some(val);
                                    } else if fmt == "text/plain" || fmt == "text" {
                                        entry.1 = Some(val);
                                    }
                                    Ok(JsValue::undefined())
                                }),
                                js_string!("setData"),
                                2,
                            )
                            .build();
                        let _ = ev.set(js_string!("clipboardData"), JsValue::from(clip_data), false, ctx);
                        let doc_val = ctx.global_object().get(js_string!("document"), ctx)?;
                        let cbs: Vec<JsObject> = e_exec
                            .borrow()
                            .listeners
                            .get(&0)
                            .map(|v| v.iter().filter(|e| e.tipo == "copy").map(|e| e.callback.clone()).collect())
                            .unwrap_or_default();
                        for cb in cbs {
                            let _ = cb.call(&doc_val, &[JsValue::from(ev.clone())], ctx);
                        }
                        let pend = e_exec.borrow_mut().clipboard_pendente.take();
                        if let Some((html, texto)) = pend {
                            if html.is_some() || texto.is_some() {
                                e_exec.borrow_mut().acoes.push(AcaoHost::CopiarArea { html, texto });
                                return Ok(JsValue::new(true));
                            }
                        }
                        return Ok(JsValue::new(false));
                    }
                    Ok(JsValue::new(false))
                })
            },
            js_string!("execCommand"),
            1,
        )
        .build();

    criar_getter_setter(
        &doc,
        "title",
        Some(unsafe {
            NativeFunction::from_closure(move |_, _, _| Ok(JsValue::from(js_string!(e_title_g.borrow().doc.titulo()))))
        }),
        Some(unsafe {
            NativeFunction::from_closure(move |_, args, ctx| {
                let t = arg_str(args, 0, ctx);
                let mut b = e_title_s.borrow_mut();
                b.doc.set_titulo(t.clone());
                b.acoes.push(AcaoHost::TituloMudou(t));
                Ok(JsValue::undefined())
            })
        }),
        ctx,
    );
    criar_getter_setter(
        &doc,
        "cookie",
        Some(unsafe {
            NativeFunction::from_closure(move |_, _, _| {
                let mut b = e_cookie_g.borrow_mut();
                let u_s = b.url_atual.clone();
                let c = url::Url::parse(&u_s).ok().map(|u| b.rede.cookies.cabecalho_para_url(&u, false)).unwrap_or_default();
                Ok(JsValue::from(js_string!(c)))
            })
        }),
        Some(unsafe {
            NativeFunction::from_closure(move |_, args, ctx| {
                let s = arg_str(args, 0, ctx);
                let mut b = e_cookie_s.borrow_mut();
                if let Ok(u) = url::Url::parse(&b.url_atual) {
                    b.rede.cookies.definir_set_cookie(&u, &s);
                    b.rede.salvar_cookies();
                }
                Ok(JsValue::undefined())
            })
        }),
        ctx,
    );
    criar_getter_setter(
        &doc,
        "body",
        Some(unsafe {
            NativeFunction::from_closure(move |_, _, ctx| {
                let id = e_body.borrow().doc.body();
                Ok(envolver_no_ou_null(&e_body, id, ctx))
            })
        }),
        None,
        ctx,
    );
    criar_getter_setter(
        &doc,
        "head",
        Some(unsafe {
            NativeFunction::from_closure(move |_, _, ctx| {
                let id = e_head.borrow().doc.head();
                Ok(envolver_no_ou_null(&e_head, id, ctx))
            })
        }),
        None,
        ctx,
    );
    criar_getter_setter(
        &doc,
        "documentElement",
        Some(unsafe {
            NativeFunction::from_closure(move |_, _, ctx| {
                let id = e_de.borrow().doc.document_element();
                Ok(envolver_no_ou_null(&e_de, id, ctx))
            })
        }),
        None,
        ctx,
    );
    criar_getter_setter(
        &doc,
        "readyState",
        Some(unsafe {
            NativeFunction::from_closure(move |_, _, _| Ok(JsValue::from(js_string!(e_rs.borrow().ready_state.as_str()))))
        }),
        None,
        ctx,
    );

    doc
}

fn construir_navigator(estado: &Rc<RefCell<EstadoJs>>, ctx: &mut Context) -> JsObject {
    let e_write = estado.clone();
    let e_text = estado.clone();
    let clipboard = ObjectInitializer::new(ctx)
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let mut html: Option<String> = None;
                    let mut texto: Option<String> = None;
                    if let Some(arr) = args.get(0).and_then(|v| v.as_object()) {
                        let len = arr.get(js_string!("length"), ctx)?.as_number().unwrap_or(0.0) as usize;
                        for i in 0..len {
                            if let Some(ci) = arr.get(i, ctx)?.as_object() {
                                if let Some(items) = ci.get(js_string!("__items"), ctx)?.as_object() {
                                    for (mime, eh_html) in [("text/html", true), ("text/plain", false)] {
                                        if let Ok(blob_v) = items.get(js_string!(mime), ctx) {
                                            if !blob_v.is_undefined() && !blob_v.is_null() {
                                                let bytes = ler_bytes_de_js(&blob_v, ctx);
                                                let s = String::from_utf8_lossy(&bytes).into_owned();
                                                if eh_html { html = Some(s); } else { texto = Some(s); }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if html.is_some() || texto.is_some() {
                        e_write.borrow_mut().acoes.push(AcaoHost::CopiarArea { html, texto });
                    }
                    resolver_promise_valor(JsValue::undefined(), ctx)
                })
            },
            js_string!("write"),
            1,
        )
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let s = arg_str(args, 0, ctx);
                    e_text.borrow_mut().acoes.push(AcaoHost::CopiarArea { html: None, texto: Some(s) });
                    resolver_promise_valor(JsValue::undefined(), ctx)
                })
            },
            js_string!("writeText"),
            1,
        )
        .build();
    ObjectInitializer::new(ctx)
        .property(js_string!("userAgent"), JsValue::from(js_string!("Mozilla/5.0 (Windows NT 6.1; Win64; x64) MotorRust/0.1")), Attribute::READONLY)
        .property(js_string!("language"), JsValue::from(js_string!("pt-BR")), Attribute::READONLY)
        .property(js_string!("clipboard"), JsValue::from(clipboard), Attribute::READONLY)
        .build()
}

fn construir_storage(estado: &Rc<RefCell<EstadoJs>>, eh_local: bool, ctx: &mut Context) -> JsObject {
    let e_get = estado.clone();
    let e_set = estado.clone();
    let e_rem = estado.clone();
    let e_clr = estado.clone();
    let e_len = estado.clone();
    let obj = ObjectInitializer::new(ctx)
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let k = arg_str(args, 0, ctx);
                    let b = e_get.borrow();
                    let m = if eh_local { &b.local_storage } else { &b.session_storage };
                    Ok(match m.get(&k) {
                        Some(v) => JsValue::from(js_string!(v.as_str())),
                        None => JsValue::null(),
                    })
                })
            },
            js_string!("getItem"),
            1,
        )
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let k = arg_str(args, 0, ctx);
                    let v = arg_str(args, 1, ctx);
                    let mut b = e_set.borrow_mut();
                    let m = if eh_local { &mut b.local_storage } else { &mut b.session_storage };
                    m.insert(k, v);
                    Ok(JsValue::undefined())
                })
            },
            js_string!("setItem"),
            2,
        )
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let k = arg_str(args, 0, ctx);
                    let mut b = e_rem.borrow_mut();
                    let m = if eh_local { &mut b.local_storage } else { &mut b.session_storage };
                    m.remove(&k);
                    Ok(JsValue::undefined())
                })
            },
            js_string!("removeItem"),
            1,
        )
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, _, _| {
                    let mut b = e_clr.borrow_mut();
                    let m = if eh_local { &mut b.local_storage } else { &mut b.session_storage };
                    m.clear();
                    Ok(JsValue::undefined())
                })
            },
            js_string!("clear"),
            0,
        )
        .build();
    criar_getter_setter(
        &obj,
        "length",
        Some(unsafe {
            NativeFunction::from_closure(move |_, _, _| {
                let b = e_len.borrow();
                let m = if eh_local { &b.local_storage } else { &b.session_storage };
                Ok(JsValue::new(m.len() as i32))
            })
        }),
        None,
        ctx,
    );
    obj
}

fn construir_location(estado: &Rc<RefCell<EstadoJs>>, ctx: &mut Context) -> JsObject {
    let eh = estado.clone();
    let es = estado.clone();
    let ep = estado.clone();
    let e_rel = estado.clone();
    let e_asg = estado.clone();
    let obj = ObjectInitializer::new(ctx)
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, _, _| {
                    let mut b = e_rel.borrow_mut();
                    let u = b.url_atual.clone();
                    b.acoes.push(AcaoHost::Navegar(u));
                    Ok(JsValue::undefined())
                })
            },
            js_string!("reload"),
            0,
        )
        .function(
            unsafe {
                NativeFunction::from_closure(move |_, args, ctx| {
                    let raw = arg_str(args, 0, ctx);
                    let mut b = e_asg.borrow_mut();
                    let u = b.rede.resolver_url(&b.url_atual, &raw);
                    b.acoes.push(AcaoHost::Navegar(u));
                    Ok(JsValue::undefined())
                })
            },
            js_string!("assign"),
            1,
        )
        .build();
    criar_getter_setter(
        &obj,
        "href",
        Some(unsafe {
            NativeFunction::from_closure(move |_, _, _| Ok(JsValue::from(js_string!(eh.borrow().url_atual.as_str()))))
        }),
        Some(unsafe {
            NativeFunction::from_closure(move |_, args, ctx| {
                let raw = arg_str(args, 0, ctx);
                let mut b = es.borrow_mut();
                let u = b.rede.resolver_url(&b.url_atual, &raw);
                b.acoes.push(AcaoHost::Navegar(u));
                Ok(JsValue::undefined())
            })
        }),
        ctx,
    );
    criar_getter_setter(
        &obj,
        "pathname",
        Some(unsafe {
            NativeFunction::from_closure(move |_, _, _| {
                let p = url::Url::parse(&ep.borrow().url_atual).map(|u| u.path().to_string()).unwrap_or_default();
                Ok(JsValue::from(js_string!(p)))
            })
        }),
        None,
        ctx,
    );
    obj
}
