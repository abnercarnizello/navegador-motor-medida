//! Display list com viewport culling, camadas sticky/fixed e controles de formulário.

use crate::css::{Cor, EstiloFonte, Position};
use crate::dom::Documento;
use crate::layout::{ArvoreLayout, CaixaLayout, Retangulo, TipoControle};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct ImagemDecodificada {
    pub largura: u32,
    pub altura: u32,
    /// Pixels BGRA (ordem nativa DIB 32-bit GDI no Windows).
    pub bgra: Vec<u8>,
}

#[derive(Clone, Debug)]
pub enum ComandoPintura {
    PreencherRetangulo {
        rect: Retangulo,
        cor: Cor,
    },
    BordaRetangulo {
        rect: Retangulo,
        largura: [f32; 4],
        cor: [Cor; 4],
    },
    Texto {
        rect: Retangulo,
        texto: String,
        fonte: EstiloFonte,
        cor: Cor,
    },
    Linha {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        cor: Cor,
    },
    Imagem {
        rect: Retangulo,
        src: String,
    },
    ClipInicio {
        rect: Retangulo,
    },
    ClipFim,
}

pub fn gerar_display_list(
    doc: &Documento,
    layout: &ArvoreLayout,
    scroll_y: f32,
    scroll_x: f32,
    imagens: &HashMap<String, ImagemDecodificada>,
) -> Vec<ComandoPintura> {
    let mut cmds = Vec::with_capacity(512);
    let _ = imagens;
    let vp_h = layout.vp_h;
    let y_min = scroll_y - 64.0;
    let y_max = scroll_y + vp_h + 64.0;

    cmds.push(ComandoPintura::PreencherRetangulo {
        rect: Retangulo {
            x: 0.0,
            y: 0.0,
            w: layout.vp_w,
            h: vp_h,
        },
        cor: Cor::BRANCO,
    });

    let mut sticky_fixed = Vec::new();
    if !layout.caixas.is_empty() {
        emitir_caixa(doc, layout, 0, scroll_x, scroll_y, y_min, y_max, false, &mut cmds, &mut sticky_fixed);
    }

    // Camadas sticky/fixed por cima do conteúdo rolado
    for idx in sticky_fixed {
        let c = &layout.caixas[idx];
        let dy = layout.deslocamento_y(c, scroll_y);
        emitir_caixa(doc, layout, idx, scroll_x, scroll_y - dy, -1e6, 1e6, true, &mut cmds, &mut Vec::new());
    }

    // Dropdown de <select> aberto por cima de tudo
    if let Some(sel_id) = doc.select_aberto {
        if let Some(&idx) = layout.mapa_no.get(&sel_id) {
            let c = &layout.caixas[idx];
            let r = Retangulo {
                x: c.rect.x - scroll_x,
                y: c.rect.y - scroll_y + c.rect.h,
                w: c.rect.w.max(120.0),
                h: 22.0,
            };
            let opcoes = doc.opcoes_select(sel_id);
            let selecionado = doc.select_selected_index(sel_id);
            let total_h = opcoes.len() as f32 * 22.0;
            let drop_rect = Retangulo { x: r.x, y: r.y, w: r.w, h: total_h };
            cmds.push(ComandoPintura::PreencherRetangulo { rect: drop_rect, cor: Cor::BRANCO });
            cmds.push(ComandoPintura::BordaRetangulo {
                rect: drop_rect,
                largura: [1.0; 4],
                cor: [Cor::rgb(100, 100, 100); 4],
            });
            let fonte = EstiloFonte::nova("Segoe UI", 13.0, 400, false, false);
            for (i, oid) in opcoes.iter().enumerate() {
                let oy = r.y + i as f32 * 22.0;
                let ir = Retangulo { x: r.x + 1.0, y: oy, w: r.w - 2.0, h: 22.0 };
                let (bg, fg) = if i as i32 == selecionado {
                    (Cor::rgb(0, 120, 215), Cor::BRANCO)
                } else {
                    (Cor::TRANSPARENTE, Cor::PRETO)
                };
                if bg.eh_visivel() {
                    cmds.push(ComandoPintura::PreencherRetangulo { rect: ir, cor: bg });
                }
                cmds.push(ComandoPintura::Texto {
                    rect: Retangulo { x: ir.x + 6.0, y: ir.y + 3.0, w: ir.w - 10.0, h: 18.0 },
                    texto: doc.text_content(*oid).trim().to_string(),
                    fonte,
                    cor: fg,
                });
            }
        }
    }

    cmds
}

#[allow(clippy::too_many_arguments)]
fn emitir_caixa(
    doc: &Documento,
    layout: &ArvoreLayout,
    idx: usize,
    scroll_x: f32,
    scroll_y: f32,
    y_min: f32,
    y_max: f32,
    em_camada_topo: bool,
    cmds: &mut Vec<ComandoPintura>,
    sticky_fixed: &mut Vec<usize>,
) {
    let c = &layout.caixas[idx];
    if c.visibility_hidden {
        return;
    }
    if !em_camada_topo && matches!(c.position, Position::Sticky | Position::Fixed) {
        sticky_fixed.push(idx);
        return;
    }
    if !em_camada_topo && c.tag != "#document" && c.tag != "html" && c.tag != "body" && !c.rect.intersecta_y(y_min, y_max) {
        return;
    }

    let sr = Retangulo {
        x: c.rect.x - scroll_x,
        y: c.rect.y - scroll_y,
        w: c.rect.w,
        h: c.rect.h,
    };

    if c.bg.eh_visivel() && c.tag != "#document" {
        cmds.push(ComandoPintura::PreencherRetangulo { rect: sr, cor: c.bg });
    }
    if c.border_width.iter().any(|&w| w > 0.0) {
        cmds.push(ComandoPintura::BordaRetangulo {
            rect: sr,
            largura: c.border_width,
            cor: c.border_color,
        });
    }

    if let Some(ref ctrl) = c.controle {
        emitir_controle(doc, c, sr, ctrl, cmds);
        return;
    }

    for run in &c.runs {
        if !em_camada_topo && !run.rect.intersecta_y(y_min, y_max) {
            continue;
        }
        let rr = Retangulo {
            x: run.rect.x - scroll_x,
            y: run.rect.y - scroll_y,
            w: run.rect.w,
            h: run.rect.h,
        };
        if run.bg.eh_visivel() {
            cmds.push(ComandoPintura::PreencherRetangulo { rect: rr, cor: run.bg });
        }
        if !run.texto.is_empty() {
            cmds.push(ComandoPintura::Texto {
                rect: Retangulo {
                    x: rr.x + run.pad_x,
                    y: rr.y + run.pad_y,
                    w: rr.w,
                    h: rr.h,
                },
                texto: run.texto.clone(),
                fonte: run.fonte,
                cor: run.cor,
            });
        }
    }

    for &f in &c.filhos {
        emitir_caixa(doc, layout, f, scroll_x, scroll_y, y_min, y_max, em_camada_topo, cmds, sticky_fixed);
    }
}

fn emitir_controle(
    doc: &Documento,
    c: &CaixaLayout,
    sr: Retangulo,
    ctrl: &TipoControle,
    cmds: &mut Vec<ComandoPintura>,
) {
    let focado = doc.foco == Some(c.no_id);
    let hover = doc.hover == Some(c.no_id);
    match ctrl {
        TipoControle::Button { texto } => {
            if hover && c.bg == Cor::rgb(240, 240, 240) {
                cmds.push(ComandoPintura::PreencherRetangulo { rect: sr, cor: Cor::rgb(225, 225, 225) });
            } else if !c.bg.eh_visivel() {
                cmds.push(ComandoPintura::PreencherRetangulo { rect: sr, cor: Cor::rgb(240, 240, 240) });
            }
            let b_cor = if focado { Cor::rgb(0, 120, 215) } else { c.border_color[0] };
            cmds.push(ComandoPintura::BordaRetangulo {
                rect: sr,
                largura: [c.border_width[0].max(1.0); 4],
                cor: [b_cor; 4],
            });
            cmds.push(ComandoPintura::Texto {
                rect: Retangulo {
                    x: sr.x + c.padding[3] + c.border_width[3],
                    y: sr.y + c.padding[0] + c.border_width[0],
                    w: (sr.w - c.padding[1] - c.padding[3]).max(0.0),
                    h: (sr.h - c.padding[0] - c.padding[2]).max(0.0),
                },
                texto: texto.clone(),
                fonte: c.fonte,
                cor: c.cor,
            });
        }
        TipoControle::InputText { texto, placeholder, password } => {
            cmds.push(ComandoPintura::PreencherRetangulo { rect: sr, cor: Cor::BRANCO });
            let b_cor = if focado { Cor::rgb(0, 120, 215) } else { Cor::rgb(153, 153, 153) };
            cmds.push(ComandoPintura::BordaRetangulo {
                rect: sr,
                largura: [1.0; 4],
                cor: [b_cor; 4],
            });
            let (exibir, cor_txt) = if texto.is_empty() {
                (placeholder.clone(), Cor::rgb(130, 130, 130))
            } else if *password {
                ("*".repeat(texto.chars().count()), c.cor)
            } else {
                (texto.clone(), c.cor)
            };
            cmds.push(ComandoPintura::ClipInicio { rect: sr });
            cmds.push(ComandoPintura::Texto {
                rect: Retangulo {
                    x: sr.x + c.padding[3] + 1.0,
                    y: sr.y + c.padding[0] + 1.0,
                    w: sr.w - 4.0,
                    h: sr.h - 2.0,
                },
                texto: exibir,
                fonte: c.fonte,
                cor: cor_txt,
            });
            if focado {
                let cx = sr.x + c.padding[3] + 2.0 + texto.chars().count() as f32 * c.fonte.tamanho_px() * 0.5;
                cmds.push(ComandoPintura::Linha {
                    x1: cx.min(sr.x + sr.w - 3.0),
                    y1: sr.y + 3.0,
                    x2: cx.min(sr.x + sr.w - 3.0),
                    y2: sr.y + sr.h - 3.0,
                    cor: Cor::PRETO,
                });
            }
            cmds.push(ComandoPintura::ClipFim);
        }
        TipoControle::InputCheckbox { checked } => {
            cmds.push(ComandoPintura::PreencherRetangulo { rect: sr, cor: Cor::BRANCO });
            cmds.push(ComandoPintura::BordaRetangulo {
                rect: sr,
                largura: [1.0; 4],
                cor: [if focado { Cor::rgb(0, 120, 215) } else { Cor::rgb(100, 100, 100) }; 4],
            });
            if *checked {
                cmds.push(ComandoPintura::Linha {
                    x1: sr.x + 3.0, y1: sr.y + 7.0,
                    x2: sr.x + 6.0, y2: sr.y + 10.0,
                    cor: Cor::rgb(0, 100, 0),
                });
                cmds.push(ComandoPintura::Linha {
                    x1: sr.x + 6.0, y1: sr.y + 10.0,
                    x2: sr.x + 11.0, y2: sr.y + 3.0,
                    cor: Cor::rgb(0, 100, 0),
                });
            }
        }
        TipoControle::InputRadio { checked } => {
            cmds.push(ComandoPintura::PreencherRetangulo { rect: sr, cor: Cor::BRANCO });
            cmds.push(ComandoPintura::BordaRetangulo {
                rect: sr,
                largura: [1.0; 4],
                cor: [Cor::rgb(100, 100, 100); 4],
            });
            if *checked {
                cmds.push(ComandoPintura::PreencherRetangulo {
                    rect: Retangulo { x: sr.x + 4.0, y: sr.y + 4.0, w: sr.w - 8.0, h: sr.h - 8.0 },
                    cor: Cor::rgb(0, 120, 215),
                });
            }
        }
        TipoControle::Select { texto } => {
            cmds.push(ComandoPintura::PreencherRetangulo { rect: sr, cor: Cor::BRANCO });
            cmds.push(ComandoPintura::BordaRetangulo {
                rect: sr,
                largura: [1.0; 4],
                cor: [if focado { Cor::rgb(0, 120, 215) } else { Cor::rgb(153, 153, 153) }; 4],
            });
            cmds.push(ComandoPintura::ClipInicio { rect: sr });
            cmds.push(ComandoPintura::Texto {
                rect: Retangulo {
                    x: sr.x + c.padding[3] + 1.0,
                    y: sr.y + c.padding[0] + 1.0,
                    w: (sr.w - 20.0).max(0.0),
                    h: sr.h - 2.0,
                },
                texto: texto.clone(),
                fonte: c.fonte,
                cor: c.cor,
            });
            // Seta dropdown
            let ax = sr.x + sr.w - 13.0;
            let ay = sr.y + sr.h * 0.45;
            cmds.push(ComandoPintura::Linha { x1: ax, y1: ay, x2: ax + 4.0, y2: ay + 4.0, cor: Cor::rgb(60, 60, 60) });
            cmds.push(ComandoPintura::Linha { x1: ax + 4.0, y1: ay + 4.0, x2: ax + 8.0, y2: ay, cor: Cor::rgb(60, 60, 60) });
            cmds.push(ComandoPintura::ClipFim);
        }
        TipoControle::TextArea { texto } => {
            cmds.push(ComandoPintura::PreencherRetangulo { rect: sr, cor: Cor::BRANCO });
            cmds.push(ComandoPintura::BordaRetangulo {
                rect: sr,
                largura: [1.0; 4],
                cor: [if focado { Cor::rgb(0, 120, 215) } else { Cor::rgb(153, 153, 153) }; 4],
            });
            cmds.push(ComandoPintura::ClipInicio { rect: sr });
            let lh = (c.fonte.tamanho_px() * 1.35).ceil();
            for (i, line) in texto.lines().enumerate() {
                cmds.push(ComandoPintura::Texto {
                    rect: Retangulo {
                        x: sr.x + 5.0,
                        y: sr.y + 4.0 + i as f32 * lh,
                        w: (sr.w - 10.0).max(0.0),
                        h: lh,
                    },
                    texto: line.to_string(),
                    fonte: c.fonte,
                    cor: c.cor,
                });
            }
            cmds.push(ComandoPintura::ClipFim);
        }
        TipoControle::Img { src } => {
            if !src.is_empty() {
                cmds.push(ComandoPintura::Imagem { rect: sr, src: src.clone() });
            }
        }
    }
}

pub fn decodificar_imagem(bytes: &[u8]) -> Option<ImagemDecodificada> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let (largura, altura) = rgba.dimensions();
    let mut bgra = rgba.into_raw();
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    Some(ImagemDecodificada { largura, altura, bgra })
}
