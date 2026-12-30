// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Lê letras, posições, links e figuras das páginas, para montar um documento editável.

use std::ops::Deref;
use std::path::Path;
use std::sync::Arc;

use mupdf::pdf::PdfDocument;
use mupdf::{ColorParams, Colorspace, Device, Document, Image, Matrix, Page, Pixmap, Rect, TextPageFlags};

use crate::conv::paginas::{FiguraPag, Letra, LinhaPag, PaginaLida};
use crate::pdf::{A4, abrir_sem_senha, web};
use crate::{Erro, Imagem, imagem};

/// Lado maior de uma figura tirada da página, em pixels.
const LADO: f32 = 1800.0;

/// Documento aberto só para ler o conteúdo.
pub enum Leitura {
    Pdf(PdfDocument),
    Outro(Document),
}

impl Deref for Leitura {
    type Target = Document;
    fn deref(&self) -> &Document {
        match self {
            Leitura::Pdf(d) => d,
            Leitura::Outro(d) => d,
        }
    }
}

/// Abre o arquivo para tirar o conteúdo. As respostas de um formulário e as notas viram parte da página, porque o MuPDF
/// só lê o texto que está nela. O arquivo não muda.
pub fn abrir(p: &Path) -> Result<Leitura, Erro> {
    let mut d = abrir_sem_senha(p)?;
    if d.is_pdf() {
        let mut d = PdfDocument::try_from(d)?;
        if d.bake(true, true).is_err() {
            // Uma anotação estragada não impede de ler o resto
            d = PdfDocument::try_from(abrir_sem_senha(p)?)?;
        }
        return Ok(Leitura::Pdf(d));
    }
    if d.is_reflowable()? {
        d.layout(A4.0, A4.1, 11.0)?;
    }
    Ok(Leitura::Outro(d))
}

/// Lê todas as páginas. Sem [figuras], as imagens só contam para a cobertura.
pub fn paginas(d: &Document, figuras: bool, progresso: &mut dyn FnMut(usize, usize) -> bool) -> Result<Vec<PaginaLida>, Erro> {
    let n = d.page_count()?;
    (0..n)
        .map(|i| {
            if !progresso(i as usize, n as usize) {
                return Err(Erro::Cancelado);
            }
            pagina(&d.load_page(i)?, figuras)
        })
        .collect()
}

/// Negrito, itálico e largura fixa de uma fonte.
#[derive(Default)]
struct Estilo {
    nome: String,
    negrito: bool,
    italico: bool,
    mono: bool,
}

impl Estilo {
    fn de(f: &mupdf::Font) -> Self {
        // Muitos PDFs só dizem o peso no nome da fonte
        let n = f.name().to_lowercase();
        Estilo {
            nome: f.name().into(),
            negrito: f.is_bold() || ["bold", "black", "heavy"].iter().any(|p| n.contains(p)),
            italico: f.is_italic() || n.contains("italic") || n.contains("oblique"),
            mono: f.is_monospaced(),
        }
    }
}

fn pagina(p: &Page, com_figuras: bool) -> Result<PaginaLida, Erro> {
    let b = p.bounds()?;
    let links: Vec<(Rect, Arc<str>)> =
        p.links().into_iter().flatten().filter(|l| web(&l.uri)).map(|l| (l.bounds, l.uri.as_str().into())).collect();
    let (mut linhas, mut figuras, mut maior) = (Vec::new(), Vec::new(), 0f32);
    let mut estilo = Estilo::default();
    let t = p.to_text_page(TextPageFlags::PRESERVE_IMAGES | TextPageFlags::PRESERVE_WHITESPACE)?;
    for bloco in t.blocks() {
        if let (Some(m), Some(img)) = (bloco.ctm(), bloco.image()) {
            let r = bloco.bounds();
            let (w, h) = (r.width(), r.height());
            maior = maior.max(w * h);
            // Uma figura que o motor não consegue desenhar não impede de ler o resto
            if com_figuras
                && w >= 12.0
                && h >= 12.0
                && let Ok((bytes, ext)) = figura(r, &m, &img)
            {
                figuras.push(FiguraPag { x0: r.x0 - b.x0, y0: r.y0 - b.y0, x1: r.x1 - b.x0, y1: r.y1 - b.y0, bytes, ext });
            }
        }
        // Texto na vertical (carimbos e margens) atrapalha a ordem de leitura
        for l in bloco.lines().filter(|l| l.dir().y.abs() <= 0.3) {
            let letras = l.chars().map(|c| {
                if let Some(f) = c.font()
                    && f.name() != estilo.nome
                {
                    estilo = Estilo::de(&f);
                }
                let q = c.quad();
                let (x0, x1) = (q.ul.x.min(q.ll.x), q.ur.x.max(q.lr.x));
                let (y0, y1) = (q.ul.y.min(q.ur.y), q.ll.y.max(q.lr.y));
                let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
                let link = links.iter().find(|(r, _)| cx >= r.x0 && cx <= r.x1 && cy >= r.y0 && cy <= r.y1);
                Letra {
                    c: c.char().unwrap_or('\u{FFFD}'),
                    x0: x0 - b.x0,
                    y0: y0 - b.y0,
                    x1: x1 - b.x0,
                    y1: y1 - b.y0,
                    tamanho: c.size(),
                    negrito: estilo.negrito,
                    italico: estilo.italico,
                    mono: estilo.mono,
                    cor: c.argb() & 0xFFFFFF,
                    link: link.map(|(_, u)| u.clone()),
                }
            });
            linhas.extend(LinhaPag::nova(letras.collect()));
        }
    }
    let area = (b.width() * b.height()).max(1.0);
    // Digitalização que já veio com o texto reconhecido: a imagem da folha inteira só repetiria o texto
    if linhas.iter().map(|l| l.letras.len()).sum::<usize>() >= 100 {
        figuras.retain(|f: &FiguraPag| f.area() < area * 0.85);
    }
    Ok(PaginaLida { largura: b.width(), altura: b.height(), linhas, figuras, cobertura: maior / area })
}

/// Redesenha a imagem como aparece na página: girada, com a máscara e em RGB.
fn figura(r: Rect, m: &Matrix, img: &Image) -> Result<(Vec<u8>, &'static str), Erro> {
    let lado = r.width().max(r.height());
    let k = (img.width().max(img.height()) as f32 / lado).min(LADO / lado).max(1.0);
    let (w, h) = (((r.width() * k) as i32).max(1), ((r.height() * k) as i32).max(1));
    let mut p = Pixmap::new_with_w_h(&Colorspace::device_rgb(), w, h, false)?;
    p.clear_with(255)?;
    let t = Matrix::new(m.a * k, m.b * k, m.c * k, m.d * k, (m.e - r.x0) * k, (m.f - r.y0) * k);
    let dev = Device::from_pixmap(&p)?;
    dev.fill_image(img, &t, 1.0, ColorParams::default())?;
    drop(dev);
    imagem::compacta(&imagem::de_rgb(Imagem::do_mapa(&p))?, 88)
}

/// Uma página em SVG, com o texto como contorno, para ficar igual em qualquer programa.
pub fn svg(d: &Document, pagina: i32) -> Result<String, Erro> {
    let p = d.load_page(pagina)?;
    let b = p.bounds()?;
    Ok(p.to_svg(&Matrix::new_translate(-b.x0, -b.y0))?)
}
