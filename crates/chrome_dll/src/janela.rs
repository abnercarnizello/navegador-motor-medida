//! Janela Win32 (classe Chrome_WidgetWin_1), pintura double-buffered GDI, cache HFONT e loop de eventos.

#![cfg(windows)]

use crate::area_win;
use crate::cli::OpcoesInicio;
use crate::coord;
use motor_core::css::{Cor, EstiloFonte};
use motor_core::{AcaoHost, ComandoPintura, MedidorTexto, Pagina};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};
use windows_sys::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, VK_BACK, VK_CONTROL, VK_DOWN, VK_END, VK_F5, VK_HOME, VK_LEFT, VK_NEXT,
    VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const ID_TIMER_JS: usize = 1;

static TOTAL_JANELAS: AtomicUsize = AtomicUsize::new(0);
static COORD_HWND: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static OPCOES_GLOBAL: RefCell<Option<OpcoesInicio>> = const { RefCell::new(None) };
    static FONTES_CACHE: RefCell<HashMap<EstiloFonte, HFONT>> = RefCell::new(HashMap::new());
}

fn utf16_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn obter_ou_criar_hfont(fonte: &EstiloFonte) -> HFONT {
    FONTES_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(&hf) = map.get(fonte) {
            return hf;
        }
        let nome = utf16_nul(fonte.nome_win32());
        let hf = unsafe {
            CreateFontW(
                -(fonte.tamanho_px().round() as i32),
                0,
                0,
                0,
                fonte.peso as i32,
                if fonte.italico { 1 } else { 0 },
                if fonte.sublinhado { 1 } else { 0 },
                0,
                DEFAULT_CHARSET.into(),
                OUT_DEFAULT_PRECIS.into(),
                CLIP_DEFAULT_PRECIS.into(),
                CLEARTYPE_QUALITY.into(),
                (DEFAULT_PITCH | FF_DONTCARE).into(),
                nome.as_ptr(),
            )
        };
        if !hf.is_null() {
            map.insert(*fonte, hf);
        }
        hf
    })
}

struct MedidorGdi {
    hdc: HDC,
}

impl MedidorTexto for MedidorGdi {
    fn medir(&mut self, texto: &str, fonte: &EstiloFonte) -> (f32, f32) {
        if texto.is_empty() {
            return (0.0, (fonte.tamanho_px() * 1.25).ceil());
        }
        let wide: Vec<u16> = texto.encode_utf16().collect();
        let hf = obter_ou_criar_hfont(fonte);
        unsafe {
            let ant = SelectObject(self.hdc, hf as *mut c_void);
            let mut sz = windows_sys::Win32::Foundation::SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(self.hdc, wide.as_ptr(), wide.len() as i32, &mut sz);
            SelectObject(self.hdc, ant);
            (sz.cx as f32, (sz.cy as f32).max((fonte.tamanho_px() * 1.2).ceil()))
        }
    }
}

struct BackBuffer {
    hdc: HDC,
    hbmp: HBITMAP,
    w: i32,
    h: i32,
}

impl BackBuffer {
    fn novo() -> Self {
        Self { hdc: null_mut(), hbmp: null_mut(), w: 0, h: 0 }
    }

    fn garantir(&mut self, tela_hdc: HDC, w: i32, h: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        if !self.hdc.is_null() && self.w == w && self.h == h {
            return;
        }
        self.liberar();
        unsafe {
            self.hdc = CreateCompatibleDC(tela_hdc);
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [RGBQUAD { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbReserved: 0 }],
            };
            let mut bits: *mut c_void = null_mut();
            self.hbmp = CreateDIBSection(self.hdc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if !self.hbmp.is_null() {
                SelectObject(self.hdc, self.hbmp as *mut c_void);
            }
            self.w = w;
            self.h = h;
        }
    }

    fn liberar(&mut self) {
        unsafe {
            if !self.hbmp.is_null() {
                DeleteObject(self.hbmp as *mut c_void);
                self.hbmp = null_mut();
            }
            if !self.hdc.is_null() {
                DeleteDC(self.hdc);
                self.hdc = null_mut();
            }
        }
        self.w = 0;
        self.h = 0;
    }
}

impl Drop for BackBuffer {
    fn drop(&mut self) {
        self.liberar();
    }
}

struct EstadoJanela {
    hwnd: HWND,
    pagina: Pagina,
    buffer: BackBuffer,
    downloads: PathBuf,
    largura: i32,
    altura: i32,
}

impl EstadoJanela {
    fn atualizar_layout_gdi(&mut self) {
        unsafe {
            let hdc = GetDC(self.hwnd);
            if !hdc.is_null() {
                let mut med = MedidorGdi { hdc };
                self.pagina.atualizar_layout(&mut med);
                ReleaseDC(self.hwnd, hdc);
            } else {
                self.pagina.atualizar_layout_sintetico();
            }
        }
    }

    fn processar_acoes(&mut self) {
        let mut navegar: Option<String> = None;
        let acoes = self.pagina.drenar_acoes();
        for a in acoes {
            match a {
                AcaoHost::TituloMudou(t) => {
                    let wt = utf16_nul(&t);
                    unsafe { SetWindowTextW(self.hwnd, wt.as_ptr()) };
                }
                AcaoHost::CopiarArea { html, texto } => {
                    area_win::copiar_para_clipboard(self.hwnd, html.as_deref(), texto.as_deref());
                }
                AcaoHost::BaixarArquivo { nome_sugerido, dados } => {
                    let _ = area_win::salvar_download_atomico(&self.downloads, &nome_sugerido, &dados);
                }
                AcaoHost::Navegar(u) => {
                    navegar = Some(u);
                }
                AcaoHost::Alerta(msg) => {
                    let m = utf16_nul(&msg);
                    let tit = utf16_nul(&self.pagina.titulo());
                    unsafe { MessageBoxW(self.hwnd, m.as_ptr(), tit.as_ptr(), MB_OK | MB_ICONINFORMATION) };
                }
                AcaoHost::Redesenhar => {}
            }
        }
        if let Some(url) = navegar {
            self.carregar_url(&url);
        }
        if self.pagina.precisa_layout() {
            self.atualizar_layout_gdi();
        }
        self.agendar_timer();
    }

    fn carregar_url(&mut self, url: &str) {
        match self.pagina.navegar(url) {
            Ok(()) => {
                let t = self.pagina.titulo();
                if !t.is_empty() {
                    let wt = utf16_nul(&t);
                    unsafe { SetWindowTextW(self.hwnd, wt.as_ptr()) };
                }
                self.atualizar_layout_gdi();
                self.processar_acoes();
                unsafe { InvalidateRect(self.hwnd, null(), 0) };
            }
            Err(e) => {
                let msg = format!("<!doctype html><meta charset=utf-8><title>Erro ao abrir</title><body style='font-family:Segoe UI;padding:16px'><h2>Não foi possível carregar</h2><p>{e}</p></body>");
                let encoded = format!("data:text/html;charset=utf-8,{}", msg.replace('%', "%25").replace('#', "%23"));
                if let Ok(p) = Pagina::carregar(&encoded, self.largura.max(1) as f32, self.altura.max(1) as f32, None, None) {
                    self.pagina = p;
                    let wt = utf16_nul("Erro ao abrir");
                    unsafe { SetWindowTextW(self.hwnd, wt.as_ptr()) };
                    self.atualizar_layout_gdi();
                    unsafe { InvalidateRect(self.hwnd, null(), 0) };
                }
            }
        }
    }

    fn agendar_timer(&self) {
        if let Some(prazo) = self.pagina.proximo_prazo_timer() {
            let agora = std::time::Instant::now();
            let ms = if prazo <= agora {
                10
            } else {
                prazo.duration_since(agora).as_millis().clamp(10, 60_000) as u32
            };
            unsafe { SetTimer(self.hwnd, ID_TIMER_JS, ms, None) };
        } else {
            unsafe { KillTimer(self.hwnd, ID_TIMER_JS) };
        }
    }

    fn pintar(&mut self) {
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let tela = BeginPaint(self.hwnd, &mut ps);
            if tela.is_null() {
                return;
            }
            let w = self.largura.max(1);
            let h = self.altura.max(1);
            self.buffer.garantir(tela, w, h);
            let hdc = if !self.buffer.hdc.is_null() { self.buffer.hdc } else { tela };

            let cmds = self.pagina.display_list();
            SetBkMode(hdc, TRANSPARENT as i32);
            let mut clip_stack = 0usize;

            for cmd in cmds {
                match cmd {
                    ComandoPintura::PreencherRetangulo { rect, cor } => {
                        if !cor.eh_visivel() {
                            continue;
                        }
                        let r = RECT {
                            left: rect.x.round() as i32,
                            top: rect.y.round() as i32,
                            right: (rect.x + rect.w).round() as i32,
                            bottom: (rect.y + rect.h).round() as i32,
                        };
                        let brush = CreateSolidBrush(cor.colorref() as COLORREF);
                        FillRect(hdc, &r, brush);
                        DeleteObject(brush as *mut c_void);
                    }
                    ComandoPintura::BordaRetangulo { rect, largura, cor } => {
                        let x1 = rect.x.round() as i32;
                        let y1 = rect.y.round() as i32;
                        let x2 = (rect.x + rect.w).round() as i32;
                        let y2 = (rect.y + rect.h).round() as i32;
                        // Top, Right, Bottom, Left
                        let lados = [
                            (largura[0], cor[0], RECT { left: x1, top: y1, right: x2, bottom: y1 + largura[0].max(1.0).round() as i32 }),
                            (largura[1], cor[1], RECT { left: x2 - largura[1].max(1.0).round() as i32, top: y1, right: x2, bottom: y2 }),
                            (largura[2], cor[2], RECT { left: x1, top: y2 - largura[2].max(1.0).round() as i32, right: x2, bottom: y2 }),
                            (largura[3], cor[3], RECT { left: x1, top: y1, right: x1 + largura[3].max(1.0).round() as i32, bottom: y2 }),
                        ];
                        for (lw, lc, lr) in lados {
                            if lw > 0.0 && lc.eh_visivel() {
                                let b = CreateSolidBrush(lc.colorref() as COLORREF);
                                FillRect(hdc, &lr, b);
                                DeleteObject(b as *mut c_void);
                            }
                        }
                    }
                    ComandoPintura::Texto { rect, texto, fonte, cor } => {
                        let wide: Vec<u16> = texto.encode_utf16().collect();
                        if wide.is_empty() {
                            continue;
                        }
                        let hf = obter_ou_criar_hfont(&fonte);
                        let ant = SelectObject(hdc, hf as *mut c_void);
                        SetTextColor(hdc, cor.colorref() as COLORREF);
                        TextOutW(hdc, rect.x.round() as i32, rect.y.round() as i32, wide.as_ptr(), wide.len() as i32);
                        SelectObject(hdc, ant);
                    }
                    ComandoPintura::Linha { x1, y1, x2, y2, cor } => {
                        let pen = CreatePen(PS_SOLID, 1, cor.colorref() as COLORREF);
                        let ant = SelectObject(hdc, pen as *mut c_void);
                        MoveToEx(hdc, x1.round() as i32, y1.round() as i32, null_mut());
                        LineTo(hdc, x2.round() as i32, y2.round() as i32);
                        SelectObject(hdc, ant);
                        DeleteObject(pen as *mut c_void);
                    }
                    ComandoPintura::Imagem { rect, src } => {
                        if let Some(img) = self.pagina.imagens.get(&src) {
                            let bi = BITMAPINFO {
                                bmiHeader: BITMAPINFOHEADER {
                                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                                    biWidth: img.largura as i32,
                                    biHeight: -(img.altura as i32),
                                    biPlanes: 1,
                                    biBitCount: 32,
                                    biCompression: BI_RGB,
                                    biSizeImage: 0,
                                    biXPelsPerMeter: 0,
                                    biYPelsPerMeter: 0,
                                    biClrUsed: 0,
                                    biClrImportant: 0,
                                },
                                bmiColors: [RGBQUAD { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbReserved: 0 }],
                            };
                            StretchDIBits(
                                hdc,
                                rect.x.round() as i32,
                                rect.y.round() as i32,
                                rect.w.round() as i32,
                                rect.h.round() as i32,
                                0,
                                0,
                                img.largura as i32,
                                img.altura as i32,
                                img.bgra.as_ptr() as *const c_void,
                                &bi,
                                DIB_RGB_COLORS,
                                SRCCOPY,
                            );
                        }
                    }
                    ComandoPintura::ClipInicio { rect } => {
                        SaveDC(hdc);
                        IntersectClipRect(
                            hdc,
                            rect.x.round() as i32,
                            rect.y.round() as i32,
                            (rect.x + rect.w).round() as i32,
                            (rect.y + rect.h).round() as i32,
                        );
                        clip_stack += 1;
                    }
                    ComandoPintura::ClipFim => {
                        if clip_stack > 0 {
                            RestoreDC(hdc, -1);
                            clip_stack -= 1;
                        }
                    }
                }
            }
            while clip_stack > 0 {
                RestoreDC(hdc, -1);
                clip_stack -= 1;
            }
            if !self.buffer.hdc.is_null() {
                BitBlt(tela, 0, 0, w, h, self.buffer.hdc, 0, 0, SRCCOPY);
            }
            EndPaint(self.hwnd, &ps);
        }
    }
}

fn pegar_estado(hwnd: HWND) -> Option<Rc<RefCell<EstadoJanela>>> {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const RefCell<EstadoJanela>;
    if ptr.is_null() {
        None
    } else {
        unsafe {
            Rc::increment_strong_count(ptr);
            Some(Rc::from_raw(ptr))
        }
    }
}

fn vk_para_key(vk: u16) -> Option<&'static str> {
    match vk {
        x if x == VK_RETURN => Some("Enter"),
        x if x == VK_BACK => Some("Backspace"),
        x if x == VK_TAB => Some("Tab"),
        x if x == VK_UP => Some("ArrowUp"),
        x if x == VK_DOWN => Some("ArrowDown"),
        x if x == VK_LEFT => Some("ArrowLeft"),
        x if x == VK_RIGHT => Some("ArrowRight"),
        x if x == VK_HOME => Some("Home"),
        x if x == VK_END => Some("End"),
        x if x == VK_PRIOR => Some("PageUp"),
        x if x == VK_NEXT => Some("PageDown"),
        x if x == VK_F5 => Some("F5"),
        0x1B => Some("Escape"),
        0x2E => Some("Delete"),
        _ => None,
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            let w = (lparam & 0xFFFF) as u16 as i32;
            let h = ((lparam >> 16) & 0xFFFF) as u16 as i32;
            if let Some(st) = pegar_estado(hwnd) {
                let mut b = st.borrow_mut();
                b.largura = w.max(1);
                b.altura = h.max(1);
                let (nw, nh) = (b.largura as f32, b.altura as f32);
                b.pagina.redimensionar(nw, nh);
                b.atualizar_layout_gdi();
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_PAINT => {
            if let Some(st) = pegar_estado(hwnd) {
                st.borrow_mut().pintar();
            }
            0
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as f32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            if let Some(st) = pegar_estado(hwnd) {
                if st.borrow_mut().pagina.mover_mouse(x, y) {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as f32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            SetFocus(hwnd);
            if let Some(st) = pegar_estado(hwnd) {
                let mut b = st.borrow_mut();
                b.pagina.clique_esquerdo(x, y);
                b.processar_acoes();
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as f32;
            if let Some(st) = pegar_estado(hwnd) {
                st.borrow_mut().pagina.rolar(-delta * 0.5);
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_KEYDOWN => {
            let vk = wparam as u16;
            let ctrl = (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
            let shift = (GetKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0;
            if let Some(st) = pegar_estado(hwnd) {
                let mut b = st.borrow_mut();
                if vk == VK_F5 || (ctrl && vk == b'R' as u16) {
                    let u = b.pagina.url();
                    b.carregar_url(&u);
                    return 0;
                }
                if vk == VK_PRIOR {
                    let passo = b.altura as f32 * 0.85;
                    b.pagina.rolar(-passo);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if vk == VK_NEXT {
                    let passo = b.altura as f32 * 0.85;
                    b.pagina.rolar(passo);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if let Some(key) = vk_para_key(vk) {
                    b.pagina.tecla_pressionada(key, ctrl, shift, false);
                    b.processar_acoes();
                    InvalidateRect(hwnd, null(), 0);
                } else if (0x20..=0x7E).contains(&vk) && ctrl {
                    let ch = (vk as u8 as char).to_ascii_lowercase().to_string();
                    b.pagina.tecla_pressionada(&ch, ctrl, shift, false);
                    b.processar_acoes();
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_CHAR => {
            let ctrl = (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
            if !ctrl {
                if let Some(ch) = char::from_u32(wparam as u32) {
                    if let Some(st) = pegar_estado(hwnd) {
                        let mut b = st.borrow_mut();
                        b.pagina.inserir_caractere(ch);
                        b.processar_acoes();
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
            }
            0
        }
        WM_TIMER => {
            if wparam == ID_TIMER_JS {
                if let Some(st) = pegar_estado(hwnd) {
                    let mut b = st.borrow_mut();
                    let rodou = b.pagina.executar_timers();
                    b.processar_acoes();
                    if rodou {
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, ID_TIMER_JS);
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<EstadoJanela>;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Rc::from_raw(ptr));
            }
            let restantes = TOTAL_JANELAS.fetch_sub(1, Ordering::SeqCst).saturating_sub(1);
            if restantes == 0 {
                let ch = COORD_HWND.swap(0, Ordering::SeqCst) as HWND;
                if !ch.is_null() {
                    DestroyWindow(ch);
                }
                PostQuitMessage(0);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn coord_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_COPYDATA {
        let cds = lparam as *const COPYDATASTRUCT;
        if !cds.is_null() && (*cds).dwData == coord::COPYDATA_ABRIR_URL && !(*cds).lpData.is_null() {
            let slice = std::slice::from_raw_parts((*cds).lpData as *const u8, (*cds).cbData as usize);
            let url = String::from_utf8_lossy(slice).into_owned();
            let op_opt = OPCOES_GLOBAL.with(|c| c.borrow().clone());
            if let Some(op) = op_opt {
                abrir_janela_app(&url, &op.user_data_dir, &op.downloads_dir);
            }
            return 1;
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn registrar_classes(hinst: HINSTANCE, classe_coord: &[u16]) {
    let classe_app = utf16_nul("Chrome_WidgetWin_1");
    unsafe {
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: classe_app.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);

        let wc_c = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(coord_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: classe_coord.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc_c);
    }
}

pub fn abrir_janela_app(url: &str, perfil: &PathBuf, downloads: &PathBuf) {
    let classe = utf16_nul("Chrome_WidgetWin_1");
    let titulo_ini = utf16_nul("Carregando...");
    unsafe {
        let hinst = GetModuleHandleW(null());
        let hwnd = CreateWindowExW(
            0,
            classe.as_ptr(),
            titulo_ini.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1040,
            760,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        let w = (rc.right - rc.left).max(800);
        let h = (rc.bottom - rc.top).max(500);

        let pagina = match Pagina::carregar(url, w as f32, h as f32, Some(perfil.clone()), Some(downloads.clone())) {
            Ok(p) => p,
            Err(e) => {
                let err_url = format!(
                    "data:text/html;charset=utf-8,<meta charset=utf-8><title>Erro</title><body style='font-family:Segoe UI;padding:16px'><h2>Erro ao abrir página</h2><p>{}</p></body>",
                    e.replace('%', "%25").replace('#', "%23")
                );
                Pagina::carregar(&err_url, w as f32, h as f32, None, None).unwrap()
            }
        };

        let tit = pagina.titulo();
        if !tit.is_empty() {
            let wt = utf16_nul(&tit);
            SetWindowTextW(hwnd, wt.as_ptr());
        }

        let estado = Rc::new(RefCell::new(EstadoJanela {
            hwnd,
            pagina,
            buffer: BackBuffer::novo(),
            downloads: downloads.clone(),
            largura: w,
            altura: h,
        }));
        estado.borrow_mut().atualizar_layout_gdi();
        estado.borrow_mut().processar_acoes();

        let raw = Rc::into_raw(estado);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize);
        TOTAL_JANELAS.fetch_add(1, Ordering::SeqCst);

        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        InvalidateRect(hwnd, null(), 0);
    }
}

pub fn executar_loop_principal(opcoes: OpcoesInicio) -> i32 {
    unsafe {
        // Nível DPI compatível com Windows Vista/7+ (nunca usar SetProcessDpiAwarenessContext).
        SetProcessDPIAware();
    }

    // Se já há processo rodando com este --user-data-dir, encaminha a URL via WM_COPYDATA e encerra.
    if coord::tentar_encaminhar_url(&opcoes.user_data_dir, &opcoes.url) {
        return 0;
    }

    let _mutex = coord::adquirir_mutex(&opcoes.user_data_dir);
    if coord::tentar_encaminhar_url(&opcoes.user_data_dir, &opcoes.url) {
        return 0;
    }

    let classe_coord = coord::nome_classe_coord(&opcoes.user_data_dir);
    let hinst = unsafe { GetModuleHandleW(null()) };
    registrar_classes(hinst, &classe_coord);

    OPCOES_GLOBAL.with(|c| *c.borrow_mut() = Some(opcoes.clone()));

    let ch = unsafe {
        CreateWindowExW(
            0,
            classe_coord.as_ptr(),
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            hinst,
            null(),
        )
    };
    COORD_HWND.store(ch as isize, Ordering::SeqCst);

    abrir_janela_app(&opcoes.url, &opcoes.user_data_dir, &opcoes.downloads_dir);

    if TOTAL_JANELAS.load(Ordering::SeqCst) == 0 {
        return 1;
    }

    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        FONTES_CACHE.with(|cache| {
            for (_, hf) in cache.borrow_mut().drain() {
                DeleteObject(hf as *mut c_void);
            }
        });
    }
    let _ = Cor::PRETO;
    0
}
