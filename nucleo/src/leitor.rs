// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Abre os arquivos para a tela do leitor.

use std::ops::Deref;
use std::path::Path;

use mupdf::{Colorspace, Device, DisplayList, Document, IRect, Matrix, Pixmap, Rect};

use crate::arquivo::nome;
use crate::conv::formatos::{Origem, extensao, origem};
use crate::conversor::{da_imagem, folhas, varias_folhas};
use crate::editor::Editor;
use crate::pdf::{conferir, desenhar, web};
use crate::{Erro, Imagem};

/// Como um arquivo é mostrado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    /// Em folhas, com o MuPDF.
    Paginas,
    /// Texto corrido.
    Texto,
    /// É de outro programa: Office, AutoCAD e parecidos.
    Externo,
    Desconhecido,
}

const TEXTOS: &str = "txt log json xml yaml yml toml ini cfg conf properties env sql sh bat cmd ps1 psm1 py rs c h cpp hpp cc cs java kt kts \
    js mjs ts tsx jsx css scss go rb php pl lua r m swift dart vb bas lsp scr gradle cmake diff patch tex bib nfo";
const EXTERNOS: &str = "doc docx docm dot dotx rtf odt xls xlsx xlsm xlsb xltx ods ppt pptx pptm pps ppsx potx odp odg vsd vsdx pub mpp one \
    accdb mdb msg dwg dxf dwt dwf dwfx rvt rfa skp ifc cdr ai psd";

/// Decide pelo nome e, se ele não diz nada, pelos primeiros bytes do arquivo.
pub fn tipo(nome: &str, comeco: &[u8]) -> Tipo {
    let e = extensao(nome);
    let em = |l: &str| l.split_ascii_whitespace().any(|x| x == e);
    if comeco.windows(5).take(1024).any(|b| b == b"%PDF-") {
        return Tipo::Paginas;
    }
    if em(TEXTOS) {
        return Tipo::Texto;
    }
    if em(EXTERNOS) {
        return Tipo::Externo;
    }
    match origem(nome) {
        Some(_) => Tipo::Paginas,
        None if !comeco.is_empty() && !comeco.contains(&0) => Tipo::Texto,
        None => Tipo::Desconhecido,
    }
}

/// Um documento aberto na tela. Só o PDF pode ser mudado.
pub enum Aberto {
    Pdf(Box<Editor>),
    Outro(Document),
}

impl Deref for Aberto {
    type Target = Document;
    fn deref(&self) -> &Document {
        match self {
            Aberto::Pdf(e) => e,
            Aberto::Outro(d) => d,
        }
    }
}

/// Abre o arquivo para ler. Ele é copiado para a memória, para outros programas poderem mexer nele enquanto está na tela.
pub fn abrir(p: &Path, senha: &str) -> Result<Aberto, Erro> {
    let bytes = std::fs::read(p).map_err(|e| Erro::NaoAbre(e.to_string()))?;
    if bytes.windows(5).take(1024).any(|b| b == b"%PDF-") {
        return Editor::abrir(p, senha).map(|e| Aberto::Pdf(Box::new(e)));
    }
    let n = nome(p);
    Ok(Aberto::Outro(match origem(&n) {
        Some(Origem::Imagem) if !varias_folhas(p) => {
            let d = da_imagem(p)?;
            Document::clone(&d)
        }
        Some(Origem::Texto | Origem::Markdown | Origem::Html | Origem::Tabela | Origem::Json | Origem::Legenda) => folhas(p)?,
        _ => {
            // O MuPDF usa o nome só para reconhecer o formato
            let mut d = Document::from_copied_bytes(&bytes, &format!("a.{}", extensao(&n))).map_err(|e| Erro::NaoAbre(e.to_string()))?;
            if d.needs_password()? && !d.authenticate(senha)? {
                return Err(Erro::Senha);
            }
            conferir(d)?
        }
    }))
}

/// Desenha só um pedaço da página. [area] é esquerda, alto, largura e altura em pontos da imagem na [escala] pedida.
pub fn recorte(l: &DisplayList, escala: f32, area: [i32; 4]) -> Result<Imagem, Erro> {
    let [x, y, w, h] = area;
    let r = IRect::new(x, y, x + w.max(1), y + h.max(1));
    let mut p = Pixmap::new_with_rect(&Colorspace::device_rgb(), r, false)?;
    p.clear_with(255)?;
    let dev = Device::from_pixmap(&p)?;
    l.run(&dev, &Matrix::new_scale(escala, escala), Rect::new(x as f32, y as f32, (x + w) as f32, (y + h) as f32))?;
    drop(dev);
    Ok(Imagem::do_mapa(&p))
}

/// Desenha um SVG guardado no programa, sobre branco.
pub fn desenho(svg: &str, escala: f32) -> Result<Imagem, Erro> {
    desenhar(&Document::from_copied_bytes(svg.as_bytes(), "a.svg")?, 0, escala)
}

/// A página pronta para desenhar várias vezes, com as anotações.
pub fn lista(d: &Document, pagina: usize) -> Result<DisplayList, Erro> {
    Ok(d.load_page(pagina as i32)?.to_display_list(true)?)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Destino {
    Pagina(usize),
    /// Endereço da internet ou de e-mail, para abrir em outro programa.
    Fora(String),
}

/// Os links da página: esquerda, alto, direita e baixo de cada um, em pontos.
pub fn links(d: &Document, pagina: usize) -> Result<Vec<([f32; 4], Destino)>, Erro> {
    let l = d.load_page(pagina as i32)?.links()?;
    Ok(l.filter_map(|l| {
        let destino = match l.dest {
            Some(x) => Destino::Pagina(x.loc.page_number as usize),
            None if web(&l.uri) => Destino::Fora(l.uri),
            None => return None,
        };
        Some(([l.bounds.x0, l.bounds.y0, l.bounds.x1, l.bounds.y1], destino))
    })
    .collect())
}
