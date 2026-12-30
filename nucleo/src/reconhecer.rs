// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Reconhecimento de texto em páginas digitalizadas e fotos. Os modelos vêm com o programa e nada sai do computador.
//! Eles ocupam memória, então são carregados no começo de cada trabalho e soltos no fim.

use std::f32::consts::PI;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use image::DynamicImage;
use mupdf::pdf::{PdfDocument, PdfObject};
use mupdf::{Buffer, Document, Font, Matrix, Rect, TextPageFlags};

use crate::conv::paginas::{Letra, LinhaPag, PaginaLida};
use crate::imagem::{caber, sobre_branco};
use crate::ocr::{LinhaOcr, Ocr, PaginaOcr, angulo};
use crate::pdf::desenhar;
use crate::{Erro, Imagem};

/// Lado maior da imagem lida, em pixels: uma A4 fica perto de 220 pontos por polegada.
const LADO: f32 = 2600.0;
const DPI: f32 = 300.0;

/// Nome da fonte do texto invisível dentro do PDF. Marca as páginas que o programa já leu.
const FONTE: &str = "OcrF";

/// Onde estão a biblioteca e os dois modelos.
#[derive(Debug, Clone)]
pub struct Motores {
    pub biblioteca: PathBuf,
    pub deteccao: PathBuf,
    pub leitura: PathBuf,
}

impl Motores {
    /// Os arquivos com os nomes de sempre dentro de [pasta], que precisa ser um caminho completo.
    pub fn em(pasta: &Path) -> Self {
        let lib = if cfg!(windows) { "onnxruntime.dll" } else { "libonnxruntime.so" };
        Motores { biblioteca: pasta.join(lib), deteccao: pasta.join("deteccao.onnx"), leitura: pasta.join("leitura.onnx") }
    }

    fn ligar(&self) -> Result<Ocr, Erro> {
        Ocr::novo(&self.biblioteca, &self.deteccao, &self.leitura)
    }
}

type Progresso<'a> = &'a mut dyn FnMut(usize, usize) -> bool;

/// Desenha a página para o OCR e devolve quantos pixels vale cada ponto.
fn retrato(d: &Document, i: i32) -> Result<(Imagem, f32), Erro> {
    let b = d.load_page(i)?.bounds()?;
    let k = (DPI / 72.0).min(LADO / b.width().max(b.height()).max(1.0));
    Ok((desenhar(d, i, k)?, k))
}

// ---------- Para o conversor ----------

/// Pouco texto para o tamanho da imagem: é uma digitalização, com ou sem um carimbo por cima.
fn digitalizada(letras: usize, cobertura: f32) -> bool {
    letras < 8 || (cobertura > 0.6 && letras < 100)
}

/// A página é uma digitalização: quase não tem texto, ou é uma imagem inteira com pouca coisa por cima.
pub fn precisa(p: &PaginaLida) -> bool {
    digitalizada(p.linhas.iter().flat_map(|l| &l.letras).filter(|l| !l.c.is_whitespace()).count(), p.cobertura)
}

/// Troca as páginas digitalizadas de [ps], lidas de [d], pelo texto reconhecido nelas.
pub fn completar(d: &Document, mut ps: Vec<PaginaLida>, motores: &Motores, progresso: Progresso) -> Result<Vec<PaginaLida>, Erro> {
    let faltam: Vec<usize> = (0..ps.len()).filter(|i| precisa(&ps[*i])).collect();
    if faltam.is_empty() {
        return Ok(ps);
    }
    let mut ocr = motores.ligar()?;
    for (k, &i) in faltam.iter().enumerate() {
        let (img, escala) = retrato(d, i as i32)?;
        let o = ocr.ler(&img, &mut || progresso(k, faltam.len()))?;
        if !tem_texto(&o) {
            continue;
        }
        let mut n = para_pagina(&o, escala);
        let p = &mut ps[i];
        // As figuras pequenas continuam no lugar; a digitalização inteira sai, porque virou texto
        if (n.largura - p.largura).abs() < 2.0 {
            let area = p.largura * p.altura;
            n.figuras = std::mem::take(&mut p.figuras);
            n.figuras.retain(|f| f.area() < area * 0.6);
        }
        *p = n;
    }
    Ok(ps)
}

/// Texto de uma foto como página de documento, ou nada se não houver texto nela.
pub fn foto(img: DynamicImage, motores: &Motores, progresso: Progresso) -> Result<Option<PaginaLida>, Erro> {
    let i = sobre_branco(&caber(img, LADO as u32));
    let o = motores.ligar()?.ler(&i, &mut || progresso(0, 1))?;
    Ok(tem_texto(&o).then(|| para_pagina(&o, i.w.max(i.h) as f32 / 842.0)))
}

fn tem_texto(o: &PaginaOcr) -> bool {
    o.linhas.iter().flat_map(|l| &l.letras).filter(|l| l.c.is_alphanumeric()).count() >= 3
}

/// Página endireitada, em pontos ([escala] pixels por ponto), para montar um documento editável.
pub fn para_pagina(o: &PaginaOcr, escala: f32) -> PaginaLida {
    let (w, h) = (o.w as f32, o.h as f32);
    let deitada = ((o.ang / (PI / 2.0)).round() as i32).rem_euclid(2) == 1;
    let (pw, ph) = if deitada { (h, w) } else { (w, h) };
    let (s, c) = (-o.ang).sin_cos();
    let retas: Vec<&LinhaOcr> = o.linhas.iter().filter(|l| angulo(l.ang - o.ang).abs() < 0.2).collect();
    let corpo = tamanhos(&retas);
    let linha = |(l, corpo): (&&LinhaOcr, f32)| {
        let (dx, dy) = (l.cx - w / 2.0, l.cy - h / 2.0);
        let x0 = pw / 2.0 + dx * c - dy * s - l.w / 2.0;
        let y0 = ph / 2.0 + dx * s + dy * c - l.h / 2.0;
        let letra = |t: &crate::ocr::LetraOcr| Letra {
            c: t.c,
            x0: (x0 + t.u0) / escala,
            y0: y0 / escala,
            x1: (x0 + t.u1) / escala,
            y1: (y0 + l.h) / escala,
            tamanho: (corpo / escala * 2.0).round() / 2.0,
            negrito: false,
            italico: false,
            mono: false,
            cor: 0,
            link: None,
        };
        LinhaPag::nova(l.letras.iter().map(letra).collect())
    };
    let mut linhas: Vec<LinhaPag> = retas.iter().zip(corpo).filter_map(linha).collect();
    linhas.sort_by(|a, b| a.y0.total_cmp(&b.y0).then(a.x0.total_cmp(&b.x0)));
    PaginaLida { largura: pw / escala, altura: ph / escala, linhas, ..Default::default() }
}

/// Tamanho da fonte de cada linha, em pixels. A altura medida varia com acentos e letras altas, então o tamanho sai da
/// largura do texto comparada com a da Helvetica. As linhas perto do corpo do texto ganham o tamanho dele.
fn tamanhos(ls: &[&LinhaOcr]) -> Vec<f32> {
    let largura = |l: &LinhaOcr| -> Option<f32> {
        let a = l.letras.iter().position(|x| x.c != '\u{2022}' && x.c != ' ')?;
        let t = &l.letras[a..];
        if t.iter().filter(|x| x.c != ' ').count() < 4 {
            return None;
        }
        Some(((t[t.len() - 1].u1 - t[0].u0) / t.iter().map(|x| avanco(x.c)).sum::<f32>()).clamp(l.h * 0.5, l.h * 1.1))
    };
    let med: Vec<Option<f32>> = ls.iter().map(|l| largura(l)).collect();
    // O corpo é o tamanho com mais letras
    let mut ordem: Vec<(f32, usize, f32)> = ls.iter().zip(&med).filter_map(|(l, m)| Some(((*m)?, l.letras.len(), l.h))).collect();
    ordem.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: usize = ordem.iter().map(|x| x.1).sum();
    let mut soma = 0;
    let corpo = ordem.iter().find(|x| {
        soma += x.1;
        soma * 2 >= total
    });
    let Some(&(corpo, ..)) = corpo else { return ls.iter().map(|l| l.h * 0.8).collect() };
    let mut alturas: Vec<f32> = ordem.iter().filter(|x| (corpo * 0.9..=corpo * 1.1).contains(&x.0)).map(|x| x.2).collect();
    alturas.sort_by(f32::total_cmp);
    let altura = alturas[alturas.len() / 2];
    let mut r: Vec<f32> = ls
        .iter()
        .zip(&med)
        .map(|(l, m)| {
            // Precisa parecer maior na largura e também na altura, para uma fonte larga não virar título
            let m = m.unwrap_or(if l.h > altura * 1.35 { corpo * l.h / altura } else { corpo });
            let baixa = l.h < altura * if l.letras.len() < 10 { 1.2 } else { 1.08 };
            if (corpo * 0.8..=corpo * 1.17).contains(&m) || (m > corpo && baixa) { corpo } else { m }
        })
        .collect();
    // Títulos do mesmo nível também medem um pouco diferente entre si
    let mut o: Vec<usize> = (0..r.len()).collect();
    o.sort_by(|a, b| r[*a].total_cmp(&r[*b]));
    for k in 1..o.len() {
        if r[o[k]] < r[o[k - 1]] * 1.08 {
            r[o[k]] = r[o[k - 1]];
        }
    }
    r
}

/// Largura das letras da Helvetica, em relação ao tamanho da fonte.
fn avanco(c: char) -> f32 {
    match c {
        'i' | 'j' | 'l' | 'í' | '\'' | '|' => 0.22,
        ' ' | 'f' | 't' | 'I' | '.' | ',' | ':' | ';' | '!' | '/' | '[' | ']' => 0.28,
        'r' | '(' | ')' | '-' | '°' => 0.34,
        'c' | 'k' | 's' | 'v' | 'x' | 'y' | 'z' | 'J' | 'ç' => 0.5,
        'm' | 'M' => 0.83,
        'w' | 'C' | 'D' | 'H' | 'N' | 'R' | 'U' => 0.72,
        'A' | 'B' | 'E' | 'K' | 'P' | 'S' | 'V' | 'X' | 'Y' | '&' => 0.67,
        'G' | 'O' | 'Q' | 'Ó' | 'Õ' => 0.78,
        'W' => 0.94,
        _ => 0.56,
    }
}

// ---------- Texto invisível por cima da digitalização ----------

/// Resultado de [`pesquisavel`].
#[derive(Debug, Clone, PartialEq)]
pub struct Feito {
    /// Páginas em que o texto entrou, contadas a partir do zero.
    pub lidas: Vec<usize>,
    /// Quantas páginas estavam sem texto.
    pub sem_texto: usize,
}

/// Põe o texto reconhecido, invisível, sobre cada página digitalizada de [d]. A imagem não muda, e o texto passa a poder
/// ser buscado, marcado e copiado.
pub fn pesquisavel(d: &mut PdfDocument, motores: &Motores, progresso: Progresso) -> Result<Feito, Erro> {
    let mut faltam = Vec::new();
    for i in 0..d.page_count()? {
        if sem_texto(d, i)? {
            faltam.push(i);
        }
    }
    let mut feito = Feito { lidas: Vec::new(), sem_texto: faltam.len() };
    if faltam.is_empty() {
        return Ok(feito);
    }
    // Lê tudo antes de escrever, para cancelar no meio não deixar o documento pela metade
    let mut ocr = motores.ligar()?;
    let mut prontas = Vec::new();
    for (k, &i) in faltam.iter().enumerate() {
        let (img, escala) = retrato(d, i)?;
        let o = ocr.ler(&img, &mut || progresso(k, faltam.len()))?;
        if !o.linhas.is_empty() {
            prontas.push((i, o, escala));
        }
    }
    if prontas.is_empty() {
        return Ok(feito);
    }
    let fonte = Font::new("Helvetica")?;
    let ref_fonte = d.add_font(&fonte)?;
    for (i, o, k) in &prontas {
        camada(d, *i, o, *k, &fonte, &ref_fonte)?;
        feito.lidas.push(*i as usize);
    }
    Ok(feito)
}

fn sem_texto(d: &PdfDocument, i: i32) -> Result<bool, Erro> {
    // Página que o programa já leu, mesmo que tenha pouco texto
    let fontes = d.find_page(i)?.get_dict("Resources")?.map(|r| r.get_dict("Font")).transpose()?.flatten();
    if let Some(f) = fontes
        && f.get_dict(FONTE)?.is_some()
    {
        return Ok(false);
    }
    let p = d.load_page(i)?;
    let b = p.bounds()?;
    let t = p.to_text_page(TextPageFlags::PRESERVE_IMAGES)?;
    let (mut n, mut maior) = (0, 0f32);
    for bloco in t.blocks() {
        n += bloco.lines().flat_map(|l| l.chars()).filter(|c| c.char().is_some_and(|c| !c.is_whitespace())).count();
        if bloco.ctm().is_some() {
            maior = maior.max(bloco.bounds().width() * bloco.bounds().height());
        }
    }
    Ok(digitalizada(n, maior / (b.width() * b.height()).max(1.0)))
}

/// Cópia de um dicionário que pode não existir, para mudar sem mexer nas outras páginas que o usam.
fn copia(d: &PdfDocument, o: Option<PdfObject>) -> Result<PdfObject, Erro> {
    let mut n = d.new_dict()?;
    if let Some(o) = o.filter(|o| o.is_dict().unwrap_or(false)) {
        for i in 0..o.dict_len()? as i32 {
            if let (Some(c), Some(v)) = (o.get_dict_key(i)?, o.get_dict_val(i)?) {
                n.dict_put(c, v)?;
            }
        }
    }
    Ok(n)
}

fn camada(d: &mut PdfDocument, i: i32, o: &PaginaOcr, k: f32, fonte: &Font, ref_fonte: &PdfObject) -> Result<(), Erro> {
    let mut pag = d.find_page(i)?;
    let (b, ja_tem) = {
        let p = d.load_page(i)?;
        let t = p.to_text_page(TextPageFlags::empty())?;
        let l: Vec<Rect> = t.blocks().flat_map(|x| x.lines()).map(|l| l.bounds()).collect();
        (p.bounds()?, l)
    };
    let Some(inv) = pag.page_ctm()?.invert() else { return Ok(()) };
    let glifo = |c: char| -> Result<i32, Erro> {
        let g = fonte.encode_character(c as i32)?;
        Ok(if g > 0 { g } else { fonte.encode_character('?' as i32)? })
    };
    let mut s = format!("\nQ\nq BT 3 Tr /{FONTE} 1 Tf\n");
    for l in &o.linhas {
        let (cx, cy) = (l.cx / k + b.x0, l.cy / k + b.y0);
        // Um carimbo digital por cima já tem o próprio texto
        if ja_tem.iter().any(|r| cx >= r.x0 && cx <= r.x1 && cy >= r.y0 && cy <= r.y1) {
            continue;
        }
        let (se, co) = l.ang.sin_cos();
        let tam = l.h * 0.8 / k;
        // Começo da linha de base: um quarto da altura acima do pé da caixa
        let (u, v) = (-l.w / 2.0 / k, l.h * 0.26 / k);
        // Uma palavra por vez, com o espaço depois dela, esticada para ficar em cima da original
        for palavra in l.letras.split_inclusive(|x| x.c == ' ') {
            let gl = palavra.iter().map(|x| glifo(x.c)).collect::<Result<Vec<_>, _>>()?;
            let mut natural = 0.0;
            for g in &gl {
                natural += fonte.advance_glyph(*g)? * tam;
            }
            let (ini, fim) = (palavra[0].u0, palavra[palavra.len() - 1].u1);
            let larg = (fim - ini) / k;
            if natural <= 0.0 || larg <= 0.0 {
                continue;
            }
            let e = larg / natural;
            let x = u + ini / k;
            let mut m = Matrix::new(co * tam * e, se * tam * e, se * tam, -co * tam, cx + x * co - v * se, cy + x * se + v * co);
            m.concat(inv.clone());
            let _ = write!(s, "{:.4} {:.4} {:.4} {:.4} {:.4} {:.4} Tm <", m.a, m.b, m.c, m.d, m.e, m.f);
            for g in gl {
                let _ = write!(s, "{g:04X}");
            }
            s.push_str("> Tj\n");
        }
    }
    s.push_str("ET Q\n");

    // Os recursos podem ser os mesmos de outras páginas: copia para não mudar as outras
    let mut res = copia(d, pag.get_dict_inheritable("Resources")?)?;
    let mut fontes = copia(d, res.get_dict("Font")?)?;
    fontes.dict_put(FONTE, ref_fonte.try_clone()?)?;
    res.dict_put("Font", fontes)?;
    pag.dict_put("Resources", res)?;
    let mut novo = d.new_array()?;
    novo.array_push(d.add_stream(&Buffer::from_copied_bytes(b"q\n")?, None, false)?)?;
    if let Some(a) = pag.get_dict("Contents")? {
        if a.is_array()? {
            for j in 0..a.len()? as i32 {
                if let Some(x) = a.get_array(j)? {
                    novo.array_push(x)?;
                }
            }
        } else if !a.is_null()? {
            novo.array_push(a)?;
        }
    }
    novo.array_push(d.add_stream(&Buffer::from_copied_bytes(s.as_bytes())?, None, false)?)?;
    pag.dict_put("Contents", novo)?;
    Ok(())
}
