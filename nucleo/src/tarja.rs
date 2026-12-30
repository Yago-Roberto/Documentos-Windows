// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Tarja que apaga de verdade. A do MuPDF tira o texto, os traços e os pontos de imagem sob o retângulo, mas deixa cópias do
//! que estava escrito em outros lugares do PDF: comentários, valores de formulário, texto para leitores de tela, dados de
//! outros programas e propriedades do documento. Aqui essas cópias saem também.

use mupdf::pdf::{PdfAnnotationType, PdfDocument, PdfObject, PdfRedactLineArtMethod, PdfRedactOptions};
use mupdf::{Buffer, Rect};

use crate::Erro;

const ALTERNATIVAS: [&str; 3] = ["ActualText", "Alt", "E"];

/// Tira do conteúdo de uma página o texto alternativo, escrito entre parênteses ou em hexadecimal.
pub fn sem_texto_alternativo(c: &[u8]) -> Vec<u8> {
    let mut r = Vec::with_capacity(c.len());
    let mut i = 0;
    while i < c.len() {
        match fim_do_alternativo(c, i) {
            Some(f) => i = f,
            None => {
                r.push(c[i]);
                i += 1;
            }
        }
    }
    r
}

fn fim_do_alternativo(c: &[u8], i: usize) -> Option<usize> {
    let depois = c[i..].strip_prefix(b"/")?;
    let nome = ALTERNATIVAS.iter().find_map(|n| depois.strip_prefix(n.as_bytes()))?;
    let branco = |b: &u8| b.is_ascii_whitespace() || *b == 0;
    let valor = &nome[nome.iter().take_while(|b| branco(b)).count()..];
    let inicio = c.len() - valor.len();
    match valor.first()? {
        b'(' => {
            let mut nivel = 0;
            let mut k = 0;
            while k < valor.len() {
                match valor[k] {
                    b'\\' => k += 1,
                    b'(' => nivel += 1,
                    b')' => nivel -= 1,
                    _ => {}
                }
                k += 1;
                if nivel == 0 {
                    return Some(inicio + k);
                }
            }
            // Texto sem fim: some tudo, porque pode ser o que a tarja esconde
            Some(c.len())
        }
        b'<' => {
            let n = valor[1..].iter().take_while(|b| b.is_ascii_hexdigit() || branco(b)).count();
            (valor.get(n + 1) == Some(&b'>')).then_some(inicio + n + 2)
        }
        _ => None,
    }
}

fn apagar(o: &mut PdfObject, chaves: &[&str]) -> Result<(), Erro> {
    if o.is_dict()? {
        for k in chaves {
            o.dict_delete(*k)?;
        }
    }
    Ok(())
}

/// Cobre [area] de preto na página e apaga o que havia ali. As tarjas [anteriores] da mesma página são refeitas junto, porque
/// uma nova que encosta numa antiga tiraria o preto dela. Deve rodar dentro de uma operação do diário do MuPDF.
pub(crate) fn aplicar(d: &PdfDocument, pagina: i32, area: Rect, anteriores: &[Rect]) -> Result<(), Erro> {
    let mut p = d.load_pdf_page(pagina)?;
    let toca = |r: Rect| r.x0 < area.x1 && r.x1 > area.x0 && r.y0 < area.y1 && r.y1 > area.y0;
    for a in p.annotations().collect::<Vec<_>>() {
        if toca(a.bounds()?) {
            p.delete_annotation(a)?;
        }
    }
    for w in p.widgets().collect::<Vec<_>>() {
        if !toca(w.annotation().bounds()?) {
            continue;
        }
        // O valor pode estar no campo que reúne vários quadros
        let mut o = Some(w.annotation().object());
        for _ in 0..16 {
            let Some(mut x) = o.take() else { break };
            apagar(&mut x, &["V", "DV", "RV", "AP", "MK", "TU", "Opt"])?;
            o = x.get_dict("Parent")?;
        }
        p.delete_widget(w)?;
    }
    for r in anteriores.iter().chain([&area]) {
        p.add_redact_annotation(*r)?.update()?;
    }
    let o = PdfRedactOptions { black_boxes: true, line_art: PdfRedactLineArtMethod::RemoveIfTouched, ..PdfRedactOptions::mupdf_default() };
    p.apply_redactions_with_options(o)?;
    // Um pedido de tarja que sobrasse continuaria dizendo onde havia algo a esconder
    for a in p.annotations().collect::<Vec<_>>() {
        if a.r#type()? == PdfAnnotationType::Redact {
            p.delete_annotation(a)?;
        }
    }
    p.update()?;

    let mut o = p.object();
    apagar(&mut o, &["PieceInfo", "Thumb", "Metadata"])?;
    if let Some(c) = o.get_dict("Contents")? {
        if c.is_array()? {
            for i in 0..c.len()? as i32 {
                c.get_array(i)?.map_or(Ok(()), limpar)?;
            }
        } else {
            limpar(c)?;
        }
    }
    o.get_dict_inheritable("Resources")?.map_or(Ok(()), |r| recursos(r, 0))
}

fn limpar(mut fluxo: PdfObject) -> Result<(), Erro> {
    if fluxo.is_stream()? {
        let antes = fluxo.read_stream()?;
        let depois = sem_texto_alternativo(&antes);
        if depois.len() != antes.len() {
            fluxo.write_stream_buffer(&Buffer::from_copied_bytes(&depois)?)?;
        }
    }
    Ok(())
}

fn valores(o: Option<PdfObject>) -> Result<Vec<PdfObject>, Erro> {
    let Some(o) = o else { return Ok(Vec::new()) };
    if !o.is_dict()? {
        return Ok(Vec::new());
    }
    (0..o.dict_len()? as i32).filter_map(|i| o.get_dict_val(i).transpose()).map(|x| Ok(x?)).collect()
}

/// Desenhos reaproveitados e propriedades de texto que a página usa.
fn recursos(r: PdfObject, nivel: usize) -> Result<(), Erro> {
    if !r.is_dict()? || nivel > 8 {
        return Ok(());
    }
    for mut v in valores(r.get_dict("Properties")?)? {
        apagar(&mut v, &ALTERNATIVAS)?;
    }
    for mut x in valores(r.get_dict("XObject")?)? {
        let forma = x.is_stream()? && x.get_dict("Subtype")?.is_some_and(|s| s.as_name().is_ok_and(|n| n == b"Form"));
        if forma {
            x.dict_delete("PieceInfo")?;
            x.dict_delete("Metadata")?;
            if let Some(r) = x.get_dict("Resources")? {
                recursos(r, nivel + 1)?;
            }
            limpar(x)?;
        }
    }
    Ok(())
}

/// Tira do documento o que repete o conteúdo das páginas. [apagados] são os textos que estavam sob as tarjas: um item do
/// sumário que traz um deles perde o título.
pub(crate) fn limpar_documento(d: &PdfDocument, apagados: &[String]) -> Result<(), Erro> {
    let mut raiz = d.catalog()?;
    apagar(&mut raiz, &["StructTreeRoot", "MarkInfo", "Metadata", "PieceInfo"])?;
    if let Some(mut f) = raiz.get_dict("AcroForm")? {
        apagar(&mut f, &["XFA"])?;
    }
    apagar(&mut d.trailer()?, &["Info"])?;
    let normal = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let apagados: Vec<String> = apagados.iter().map(|s| normal(s)).filter(|s| s.chars().count() > 2).collect();
    if let Some(s) = raiz.get_dict("Outlines")?.filter(|_| !apagados.is_empty()) {
        let mut pilha: Vec<PdfObject> = s.get_dict("First")?.into_iter().collect();
        // O limite protege de um sumário que aponta para si mesmo
        for _ in 0..100_000 {
            let Some(mut o) = pilha.pop() else { break };
            pilha.extend(o.get_dict("Next")?);
            pilha.extend(o.get_dict("First")?);
            let t = o.get_dict("Title")?.map(|t| t.as_string_lossy()).transpose()?.map(|t| normal(&t)).unwrap_or_default();
            if t.chars().count() > 2 && apagados.iter().any(|a| t.contains(a.as_str()) || a.contains(&t)) {
                o.dict_put("Title", PdfObject::new_string("Removido")?)?;
            }
        }
    }
    Ok(())
}
