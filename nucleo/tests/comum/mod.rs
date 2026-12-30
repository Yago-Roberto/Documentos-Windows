// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Arquivos de exemplo criados na hora, para os testes não dependerem de nada de fora.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use mupdf::pdf::PdfDocument;
use nucleo::pdf::{abrir, caminho, html_para_pdf, texto};

/// Pasta própria de cada teste, com espaço e acento no nome, como as de quem usa.
pub fn pasta(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("Documentos ção {nome} {}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// PDF com [n] páginas: "Página 1 de 3", uma linha sobre concreto e um título por página.
pub fn pdf(p: PathBuf, n: usize, titulo: &str) -> PathBuf {
    let pag = |k| format!("<h1>{titulo} SP-0{k}</h1><p>Página {k} de {n}</p><p>Concreto armado: fck 30 MPa, cobrimento 3 cm.</p>");
    let corpo: Vec<String> = (1..=n).map(|k| format!("<div{}>{}</div>", if k < n { " style=\"page-break-after:always\"" } else { "" }, pag(k))).collect();
    html_para_pdf(&format!("<html><body>{}</body></html>", corpo.concat()), &p, false).unwrap();
    assert_eq!(paginas(&p), n);
    p
}

pub fn paginas(p: &Path) -> usize {
    abrir(p).unwrap().page_count().unwrap() as usize
}

pub fn texto_de(p: &Path) -> String {
    texto(&abrir(p).unwrap()).unwrap()
}

pub fn abrir_pdf(p: &Path) -> PdfDocument {
    PdfDocument::open(caminho(p).unwrap()).unwrap()
}

/// Muda um PDF e o grava em outro arquivo.
pub fn mudar(de: &Path, para: PathBuf, f: impl FnOnce(&mut PdfDocument)) -> PathBuf {
    let mut d = abrir_pdf(de);
    f(&mut d);
    d.save(caminho(&para).unwrap()).unwrap();
    para
}

/// Textos e fluxos do arquivo inteiro, abertos, para procurar o que não deveria mais estar lá.
pub fn tudo(p: &Path) -> String {
    let d = abrir_pdf(p);
    let mut o = mupdf::pdf::PdfWriteOptions::default();
    o.set_decompress(true).set_ascii(true).set_encryption(mupdf::pdf::Encryption::None);
    let mut b = Vec::new();
    d.write_to_with_options(&mut b, o).unwrap();
    String::from_utf8_lossy(&b).into_owned() + &texto_de(p)
}

pub fn png(w: u32, h: u32, cor: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut b = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_fn(w, h, |x, y| image::Rgba(cor(x, y))).write_to(&mut b, image::ImageFormat::Png).unwrap();
    b.into_inner()
}

/// PDF escrito à mão com formulário, sumário e links. O MuPDF monta a tabela de objetos que falta.
pub fn formulario(p: PathBuf) -> PathBuf {
    let marca = |n: &str| format!("<</N<</{n} 20 0 R/Off 21 0 R>>>>");
    let s = format!(
        "%PDF-1.7\n1 0 obj<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[10 0 R 11 0 R 12 0 R 13 0 R 17 0 R]/DR<</Font<</Helv 6 0 R>>>>/DA(/Helv 12 Tf 0 g)>>/Outlines 30 0 R>>endobj\n\
         2 0 obj<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2/MediaBox[0 0 595 842]/Resources<</Font<</F1 6 0 R>>>>>>endobj\n\
         3 0 obj<</Type/Page/Parent 2 0 R/Contents 5 0 R/Annots[10 0 R 11 0 R 12 0 R 14 0 R 15 0 R 16 0 R 18 0 R]>>endobj\n\
         4 0 obj<</Type/Page/Parent 2 0 R/Contents 7 0 R/Annots[17 0 R]>>endobj\n\
         5 0 obj<</Length 48>>stream\nBT /F1 14 Tf 50 780 Td (Primeira folha) Tj ET   \nendstream endobj\n\
         6 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>endobj\n\
         7 0 obj<</Length 48>>stream\nBT /F1 14 Tf 50 780 Td (SEGREDO da outra) Tj ET \nendstream endobj\n\
         10 0 obj<</Type/Annot/Subtype/Widget/FT/Tx/T(nome)/DA(/Helv 12 Tf 0 g)/Rect[50 700 250 720]>>endobj\n\
         11 0 obj<</Type/Annot/Subtype/Widget/FT/Btn/T(aceito)/Rect[50 650 70 670]/AS/Off/V/Off/AP{sim}>>endobj\n\
         12 0 obj<</Type/Annot/Subtype/Widget/FT/Ch/Ff 131072/T(estado)/DA(/Helv 12 Tf 0 g)/Rect[50 600 250 620]/Opt[[(SP)(Sao Paulo)][(RJ)(Rio de Janeiro)]]/V(SP)>>endobj\n\
         13 0 obj<</FT/Btn/Ff 49152/T(tipo)/Kids[14 0 R 15 0 R]/V/Off>>endobj\n\
         14 0 obj<</Type/Annot/Subtype/Widget/Parent 13 0 R/Rect[50 550 70 570]/AS/Off/AP{a}>>endobj\n\
         15 0 obj<</Type/Annot/Subtype/Widget/Parent 13 0 R/Rect[80 550 100 570]/AS/Off/AP{b}>>endobj\n\
         16 0 obj<</Type/Annot/Subtype/Link/Rect[50 500 250 520]/A<</S/URI/URI(https://exemplo.org/a)>>>>endobj\n\
         17 0 obj<</Type/Annot/Subtype/Widget/FT/Tx/T(outro)/V(SEGREDO campo)/DA(/Helv 12 Tf 0 g)/Rect[50 700 250 720]>>endobj\n\
         18 0 obj<</Type/Annot/Subtype/Link/Rect[50 450 250 470]/Dest[4 0 R/Fit]>>endobj\n\
         20 0 obj<</Type/XObject/Subtype/Form/BBox[0 0 20 20]/Length 14>>stream\n0 0 20 20 re f\nendstream endobj\n\
         21 0 obj<</Type/XObject/Subtype/Form/BBox[0 0 20 20]/Length 14>>stream\n0 0 20 20 re S\nendstream endobj\n\
         30 0 obj<</Type/Outlines/First 31 0 R/Last 32 0 R/Count 2>>endobj\n\
         31 0 obj<</Title(Primeira)/Parent 30 0 R/Next 32 0 R/Dest[3 0 R/Fit]>>endobj\n\
         32 0 obj<</Title(SEGREDO dois)/Parent 30 0 R/Prev 31 0 R/Dest[4 0 R/Fit]>>endobj\n\
         trailer<</Root 1 0 R/Size 33>>\n%%EOF\n",
        sim = marca("Sim"),
        a = marca("A"),
        b = marca("B"),
    );
    std::fs::write(&p, s).unwrap();
    p
}
