// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Lê e grava EPUB.

use std::fs::File;
use std::hash::{BuildHasher, RandomState};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::dados::por;
use super::html;
use super::modelo::{Bloco, Doc, Figura, Paragrafo, xml};
use super::texto::decodificar;
use super::{Achar, re};
use crate::{Erro, aviso};

/// Nenhuma parte de um livro de verdade chega a isto; um arquivo feito para encher a memória, sim.
const MAIOR_PARTE: u64 = 256 << 20;

fn parte(z: &mut ZipArchive<BufReader<File>>, nome: &str) -> Option<Vec<u8>> {
    let mut b = Vec::new();
    z.by_name(nome).ok()?.take(MAIOR_PARTE).read_to_end(&mut b).ok()?;
    Some(b)
}

/// Lê um EPUB pela ordem de leitura do próprio livro, com as imagens.
pub fn ler(p: &Path) -> Result<Doc, Erro> {
    const INCOMPLETO: &str = "Este EPUB está incompleto.";
    let mut z = ZipArchive::new(BufReader::new(File::open(p)?))?;
    let indice = parte(&mut z, "META-INF/container.xml").map(|b| decodificar(&b)).unwrap_or_default();
    let opf = re!(r#"full-path\s*=\s*["']([^"']+)"#)
        .grupos(&indice)
        .map(|m| m[1].to_owned())
        .or_else(|| z.file_names().filter_map(Result::ok).find(|n| n.ends_with(".opf")).map(|n| n.into_owned()));
    let Some(opf) = opf else { return aviso(INCOMPLETO) };
    let Some(x) = parte(&mut z, &opf).map(|b| decodificar(&b)) else { return aviso(INCOMPLETO) };
    let atributo = |s: &str, r: &fancy_regex::Regex| r.grupos(s).map(|m| html::decodificar(&m[1]));
    let id = re!(r#"\bid\s*=\s*["']([^"']*)"#);
    let href = re!(r#"\bhref\s*=\s*["']([^"']*)"#);
    let idref = re!(r#"\bidref\s*=\s*["']([^"']*)"#);
    let itens: std::collections::HashMap<String, String> = re!(r"<(?:\w+:)?item\b[^>]*>")
        .find_iter(&x)
        .filter_map(Result::ok)
        .filter_map(|m| Some((atributo(m.as_str(), id)?, atributo(m.as_str(), href)?)))
        .collect();
    let titulo = re!(r"<(?:\w+:)?title[^>]*>([^<]*)<").grupos(&x).map(|m| html::decodificar(&m[1]).trim().to_owned());
    let mut blocos = Vec::new();
    for m in re!(r"<(?:\w+:)?itemref\b[^>]*>").find_iter(&x).filter_map(Result::ok) {
        let Some(h) = atributo(m.as_str(), idref).and_then(|i| itens.get(&i)) else { continue };
        let onde = resolver(&opf, h);
        let Some(t) = parte(&mut z, &onde) else { continue };
        let d = html::ler(&decodificar(&t), &mut |src| parte(&mut z, &resolver(&onde, src)));
        if !d.blocos.is_empty() {
            if !blocos.is_empty() {
                blocos.push(Bloco::QuebraPagina);
            }
            blocos.extend(d.blocos);
        }
    }
    if blocos.is_empty() {
        return aviso("Este livro não tem texto que dê para ler. Ele pode estar protegido.");
    }
    Ok(Doc::novo(blocos, titulo.unwrap_or_default()))
}

/// Troca `%C3%A7` pelas letras. O que não for UTF-8 válido fica como estava.
pub(crate) fn sem_porcento(s: &str) -> String {
    let b = s.as_bytes();
    let mut r = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let par = b.get(i + 1..i + 3).filter(|h| h.iter().all(u8::is_ascii_hexdigit)).and_then(|h| std::str::from_utf8(h).ok());
        match par.and_then(|h| u8::from_str_radix(h, 16).ok()).filter(|_| b[i] == b'%') {
            Some(n) => {
                r.push(n);
                i += 3;
            }
            None => {
                r.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8(r).unwrap_or_else(|_| s.to_owned())
}

/// Caminho de [alvo] a partir da pasta do arquivo [de], como num link.
fn resolver(de: &str, alvo: &str) -> String {
    let limpo = sem_porcento(alvo.split(['#', '?']).next().unwrap_or(""));
    let mut partes: Vec<&str> = de.split('/').collect();
    partes.pop();
    for p in limpo.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                partes.pop();
            }
            _ => partes.push(p),
        }
    }
    partes.join("/")
}

/// Identificador único do livro, no formato UUID versão 4.
fn uuid() -> String {
    let n = |i: u8| RandomState::new().hash_one(i);
    let (a, b) = (n(0), n(1));
    format!("{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}", a >> 32, (a >> 16) & 0xFFFF, a & 0xFFF, (b >> 48) & 0x3FFF | 0x8000, b & 0xFFFF_FFFF_FFFF)
}

fn pagina(titulo: &str, corpo: &str, extra: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\"{extra} xml:lang=\"pt-BR\"><head><title>{}</title><link rel=\"stylesheet\" href=\"estilo.css\"/></head><body>\n{corpo}</body></html>", xml(titulo))
}

fn titulo_de(b: &Bloco) -> Option<&Paragrafo> {
    if let Bloco::Paragrafo(p) = b { Some(p).filter(|p| p.nivel > 0) } else { None }
}

/// Grava um EPUB 3 com um capítulo por título principal e sumário.
pub fn gravar(d: &Doc, destino: &Path) -> Result<(), Erro> {
    // Corta nos títulos do nível mais alto que aparece mais de uma vez
    let quantos = |n: usize| d.paragrafos().filter(|p| p.nivel == n).count();
    let corte = (1..7).find(|n| quantos(*n) > 1).or((1..7).find(|n| quantos(*n) > 0)).unwrap_or(1);
    let mut caps: Vec<Vec<Bloco>> = vec![Vec::new()];
    for b in &d.blocos {
        let abre = titulo_de(b).is_some_and(|p| p.nivel <= corte);
        if abre && caps.last().is_some_and(|c| c.iter().any(|x| titulo_de(x).is_none())) {
            caps.push(Vec::new());
        }
        if let Some(c) = caps.last_mut() {
            c.push(b.clone());
        }
    }
    let titulo = if d.titulo.is_empty() { "Documento" } else { &d.titulo };
    let nomes: Vec<String> = caps
        .iter()
        .enumerate()
        .map(|(i, c)| match c.iter().find_map(titulo_de) {
            Some(p) => p.texto().trim().replace('\n', " "),
            None if i == 0 => titulo.to_owned(),
            None => format!("Parte {}", i + 1),
        })
        .collect();

    let mut z = ZipWriter::new(BufWriter::new(File::create(destino)?));
    // O tipo do arquivo vem primeiro e sem compressão, como a norma pede
    z.start_file("mimetype", SimpleFileOptions::default().compression_method(CompressionMethod::Stored))?;
    z.write_all(b"application/epub+zip")?;
    por(&mut z, "META-INF/container.xml", "<?xml version=\"1.0\"?><container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\"><rootfiles><rootfile full-path=\"OEBPS/livro.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles></container>")?;
    por(&mut z, "OEBPS/estilo.css", "body{line-height:1.5}img{max-width:100%}table{border-collapse:collapse}td,th{border:1px solid #aaa;padding:.3em .5em}pre{white-space:pre-wrap}blockquote{margin:1em;font-style:italic}")?;
    let mut figs: Vec<Figura> = Vec::new();
    for (i, c) in caps.iter().enumerate() {
        let corpo = html::corpo(c, &mut |f| {
            figs.push(f.clone());
            format!("img{}.{}", figs.len(), f.ext)
        });
        por(&mut z, &format!("OEBPS/c{}.xhtml", i + 1), pagina(&nomes[i], &corpo, ""))?;
    }
    for (i, f) in figs.iter().enumerate() {
        por(&mut z, &format!("OEBPS/img{}.{}", i + 1, f.ext), &f.bytes)?;
    }
    let lista = |f: &dyn Fn(usize, &str) -> String| nomes.iter().enumerate().map(|(i, n)| f(i + 1, &xml(n))).collect::<String>();
    let itens = lista(&|i, n| format!("<li><a href=\"c{i}.xhtml\">{n}</a></li>"));
    por(&mut z, "OEBPS/nav.xhtml", pagina("Sumário", &format!("<nav epub:type=\"toc\"><h1>Sumário</h1><ol>{itens}</ol></nav>"), " xmlns:epub=\"http://www.idpf.org/2007/ops\""))?;
    por(&mut z, "OEBPS/toc.ncx", format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\"><head/><docTitle><text>{}</text></docTitle><navMap>{}</navMap></ncx>", xml(titulo),
        lista(&|i, n| format!("<navPoint id=\"n{i}\" playOrder=\"{i}\"><navLabel><text>{n}</text></navLabel><content src=\"c{i}.xhtml\"/></navPoint>"))))?;
    let imagens: String = figs.iter().enumerate().map(|(i, f)| format!("<item id=\"i{0}\" href=\"img{0}.{1}\" media-type=\"{2}\"/>", i + 1, f.ext, f.mime())).collect();
    por(&mut z, "OEBPS/livro.opf", format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"id\"><metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:identifier id=\"id\">urn:uuid:{}</dc:identifier><dc:title>{}</dc:title><dc:language>pt-BR</dc:language><meta property=\"dcterms:modified\">{}</meta></metadata><manifest><item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/><item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/><item id=\"css\" href=\"estilo.css\" media-type=\"text/css\"/>{}{imagens}</manifest><spine toc=\"ncx\">{}</spine></package>",
        uuid(), xml(titulo), chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ"),
        lista(&|i, _| format!("<item id=\"c{i}\" href=\"c{i}.xhtml\" media-type=\"application/xhtml+xml\"/>")),
        lista(&|i, _| format!("<itemref idref=\"c{i}\"/>"))))?;
    z.finish()?.flush()?;
    Ok(())
}
