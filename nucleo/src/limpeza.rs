// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Tira de um PDF o que não aparece ao ler: quem fez e quando, comentários, anexos, scripts e os dados da câmera nas fotos.

use std::path::{Path, PathBuf};

use mupdf::Buffer;
use mupdf::pdf::{PdfAnnotationType, PdfDocument, PdfObject};

use crate::ferramentas::salvar;
use crate::pdf::abrir_como_pdf;
use crate::{Erro, aviso};

/// O que sai do arquivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limpar {
    /// Título, autor, programa, datas e dados da câmera nas fotos.
    pub dados: bool,
    /// Notas, marcações, desenhos e medidas. O texto escrito na página e os carimbos ficam, porque fazem parte dela.
    pub comentarios: bool,
    /// Arquivos anexados e scripts.
    pub anexos: bool,
}

/// O que foi encontrado e tirado.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Achados {
    pub dados: Vec<&'static str>,
    pub comentarios: usize,
    pub anexos: usize,
    pub scripts: usize,
    /// Imagens com dados da câmera, como o lugar da foto.
    pub fotos: usize,
}

impl Achados {
    pub fn vazio(&self) -> bool {
        *self == Achados::default()
    }

    /// "Saiu: título, autor, 2 comentários e 1 anexo".
    pub fn frase(&self) -> String {
        let n = |n: usize, um: &str, varios: &str| (n > 0).then(|| if n == 1 { format!("1 {um}") } else { format!("{n} {varios}") });
        let mut l: Vec<String> = self.dados.iter().map(|s| s.to_string()).collect();
        l.extend(n(self.fotos, "foto", "fotos").map(|s| format!("dados da câmera de {s}")));
        l.extend(n(self.comentarios, "comentário", "comentários"));
        l.extend(n(self.anexos, "anexo", "anexos"));
        l.extend(n(self.scripts, "script", "scripts"));
        match l.pop() {
            None => "Não havia nada escondido".into(),
            Some(u) if l.is_empty() => format!("Saiu: {u}"),
            Some(u) => format!("Saiu: {} e {u}", l.join(", ")),
        }
    }
}

const INFO: [(&str, &str); 8] = [
    ("Title", "título"),
    ("Author", "autor"),
    ("Subject", "assunto"),
    ("Keywords", "palavras-chave"),
    ("Creator", "programa"),
    ("Producer", "programa"),
    ("CreationDate", "datas"),
    ("ModDate", "datas"),
];

/// Tira a chave e diz se ela existia.
fn tirar(o: &mut PdfObject, k: &str) -> Result<bool, Erro> {
    let havia = o.get_dict(k)?.is_some();
    if havia {
        o.dict_delete(k)?;
    }
    Ok(havia)
}

fn nome_em(o: &PdfObject, k: &str) -> Result<Vec<u8>, Erro> {
    match o.get_dict(k)? {
        Some(n) if n.is_name()? => Ok(n.as_name()?.to_vec()),
        _ => Ok(Vec::new()),
    }
}

/// Uma ação que roda um script ou abre um programa.
fn perigosa(a: &PdfObject) -> Result<bool, Erro> {
    Ok(a.is_dict()? && matches!(nome_em(a, "S")?.as_slice(), b"JavaScript" | b"Launch"))
}

/// Tira de um JPEG os trechos com dados da câmera, da edição e os comentários. A imagem e as cores ficam iguais.
pub fn jpeg_sem_dados(b: &[u8]) -> Option<Vec<u8>> {
    let mut r = b.strip_prefix(&[0xFF, 0xD8]).map(|_| vec![0xFF, 0xD8])?;
    let (mut i, mut tirou) = (2, false);
    loop {
        let m = *b.get(i + 1)?;
        if b[i] != 0xFF {
            return None;
        }
        if m == 0xFF {
            i += 1;
            continue;
        }
        if m == 0xDA {
            // Daqui em diante é a imagem
            r.extend_from_slice(&b[i..]);
            return tirou.then_some(r);
        }
        let n = u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]) as usize;
        let trecho = b.get(i..i + 2 + n)?;
        // APP1 é Exif e XMP, APP13 é do Photoshop e FE é comentário
        if matches!(m, 0xE1 | 0xED | 0xFE) {
            tirou = true;
        } else {
            r.extend_from_slice(trecho);
        }
        i += 2 + n;
    }
}

fn foto(o: &mut PdfObject) -> Result<bool, Erro> {
    if !o.is_stream()? || nome_em(o, "Subtype")? != b"Image" {
        return Ok(false);
    }
    let Some(f) = o.get_dict("Filter")? else { return Ok(false) };
    let f = if f.is_array()? && f.len()? == 1 { f.get_array(0)? } else { Some(f) };
    if !f.is_some_and(|f| f.is_name().is_ok_and(|n| n) && f.as_name().is_ok_and(|n| n == b"DCTDecode")) {
        return Ok(false);
    }
    let Some(limpa) = jpeg_sem_dados(&o.read_raw_stream()?) else { return Ok(false) };
    o.write_raw_stream_buffer(&Buffer::from_copied_bytes(&limpa)?)?;
    Ok(true)
}

/// Quantos nomes há numa árvore de nomes.
fn contar(o: &PdfObject, nivel: usize) -> Result<usize, Erro> {
    let mut n = o.get_dict("Names")?.map_or(Ok(0), |l| l.len())? / 2;
    if let Some(l) = o.get_dict("Kids")?.filter(|_| nivel < 16) {
        for k in 0..l.len()? as i32 {
            n += l.get_array(k)?.map_or(Ok(0), |f| contar(&f, nivel + 1))?;
        }
    }
    Ok(n)
}

fn nas_paginas(d: &PdfDocument, o_que: Limpar, r: &mut Achados) -> Result<(), Erro> {
    for i in 0..d.page_count()? {
        if d.find_page(i)?.get_dict("Annots")?.is_none() {
            continue;
        }
        let mut p = d.load_pdf_page(i)?;
        let mut mudou = false;
        for a in p.annotations().collect::<Vec<_>>() {
            use PdfAnnotationType as T;
            let t = a.r#type()?;
            let anexo = matches!(t, T::FileAttachment | T::Sound | T::Movie | T::RichMedia | T::Screen | T::ThreeD);
            let fica = matches!(t, T::Link | T::Widget | T::FreeText | T::Stamp | T::Popup | T::Watermark | T::PrinterMark | T::TrapNet);
            if if anexo { o_que.anexos } else { o_que.comentarios && !fica } {
                *(if anexo { &mut r.anexos } else { &mut r.comentarios }) += 1;
                p.delete_annotation(a)?;
                mudou = true;
                continue;
            }
            // Quem escreveu e quando. Num campo de formulário, T é o nome dele
            if o_que.dados && t != T::Widget {
                let mut o = a.object();
                for k in ["T", "M", "CreationDate", "NM", "Subj"] {
                    tirar(&mut o, k)?;
                }
            }
        }
        if mudou {
            p.update()?;
        }
    }
    Ok(())
}

/// Limpa o documento aberto e conta o que saiu.
pub fn limpar_aberto(d: &PdfDocument, o_que: Limpar) -> Result<Achados, Erro> {
    let mut r = Achados::default();
    let mut raiz = d.catalog()?;
    if o_que.anexos && raiz.get_dict("Collection")?.is_some() {
        return aviso("Este PDF é um pacote com outros arquivos dentro. Sem eles não sobraria nada: abra e salve cada um separado.");
    }
    nas_paginas(d, o_que, &mut r)?;
    if o_que.dados {
        let mut t = d.trailer()?;
        if let Some(info) = t.get_dict("Info")? {
            for (k, nome) in INFO {
                let cheio = info.get_dict(k)?.is_some_and(|v| v.as_string_lossy().is_ok_and(|s| !s.trim().is_empty()));
                if cheio && !r.dados.contains(&nome) {
                    r.dados.push(nome);
                }
            }
            t.dict_delete("Info")?;
        }
    }
    if o_que.anexos {
        if let Some(mut n) = raiz.get_dict("Names")? {
            r.anexos += n.get_dict("EmbeddedFiles")?.map_or(Ok(0), |o| contar(&o, 0))?;
            r.scripts += n.get_dict("JavaScript")?.map_or(Ok(0), |o| contar(&o, 0))?;
            tirar(&mut n, "EmbeddedFiles")?;
            tirar(&mut n, "JavaScript")?;
        }
        if raiz.get_dict("OpenAction")?.map_or(Ok(false), |a| perigosa(&a))? {
            r.scripts += 1;
            raiz.dict_delete("OpenAction")?;
        }
    }
    let mut outros = false;
    for i in 1..d.xref_len()? as i32 {
        let mut o = d.new_indirect(i, 0)?;
        // Um objeto estragado que ninguém usa não impede a limpeza do resto
        if !o.is_dict().unwrap_or(false) {
            continue;
        }
        if o_que.dados {
            for k in ["Metadata", "PieceInfo", "LastModified", "Thumb"] {
                outros |= tirar(&mut o, k)?;
            }
            r.fotos += foto(&mut o)? as usize;
        }
        if o_que.anexos {
            tirar(&mut o, "AF")?;
            r.scripts += tirar(&mut o, "AA")? as usize;
            if o.get_dict("A")?.map_or(Ok(false), |a| perigosa(&a))? {
                o.dict_delete("A")?;
                r.scripts += 1;
            }
        }
    }
    if outros && r.dados.is_empty() {
        r.dados.push("dados do programa que fez o arquivo");
    }
    Ok(r)
}

/// Faz uma cópia limpa em [destino]. Se não havia nada escondido, nenhum arquivo é criado.
pub fn limpar(origem: &Path, o_que: Limpar, destino: &Path) -> Result<(Option<PathBuf>, Achados), Erro> {
    let d = abrir_como_pdf(origem)?;
    let r = limpar_aberto(&d, o_que)?;
    if r.vazio() {
        return Ok((None, r));
    }
    Ok((Some(salvar(&d, destino)?), r))
}
