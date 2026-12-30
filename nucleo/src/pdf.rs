// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Acesso ao MuPDF: abrir, desenhar e gravar.

use std::path::Path;

use mupdf::document_writer::DocumentWriter;
use mupdf::{Colorspace, Document, Matrix};

use crate::{Erro, Imagem};

/// Folha A4 em pontos.
pub const A4: (f32, f32) = (595.0, 842.0);

/// O MuPDF recebe caminhos em UTF-8, inclusive no Windows.
pub fn caminho(p: &Path) -> Result<&str, Erro> {
    p.to_str().ok_or_else(|| Erro::NaoAbre("o nome do arquivo tem letras inválidas".into()))
}

/// Abre um documento de qualquer formato que o MuPDF conhece. Arquivo protegido devolve [`Erro::Senha`].
pub fn abrir(p: &Path) -> Result<Document, Erro> {
    let d = Document::open(caminho(p)?).map_err(|e| Erro::NaoAbre(e.to_string()))?;
    if d.needs_password()? { Err(Erro::Senha) } else { conferir(d) }
}

/// Abre um documento protegido. Senha errada devolve [`Erro::Senha`].
pub fn abrir_com_senha(p: &Path, senha: &str) -> Result<Document, Erro> {
    let mut d = Document::open(caminho(p)?).map_err(|e| Erro::NaoAbre(e.to_string()))?;
    if d.needs_password()? && !d.authenticate(senha)? {
        return Err(Erro::Senha);
    }
    conferir(d)
}

/// O MuPDF tenta consertar um arquivo danificado e às vezes devolve um documento sem nenhuma página.
fn conferir(d: Document) -> Result<Document, Erro> {
    match d.page_count() {
        Ok(n) if n > 0 => Ok(d),
        Ok(_) => Err(Erro::NaoAbre("ele não tem nenhuma página".into())),
        Err(e) => Err(Erro::NaoAbre(e.to_string())),
    }
}

/// Desenha uma página sobre fundo branco, com as anotações. [escala] 1 dá um ponto da tela por ponto da folha.
pub fn desenhar(d: &Document, pagina: i32, escala: f32) -> Result<Imagem, Erro> {
    let p = d.load_page(pagina)?;
    let m = p.to_pixmap(&Matrix::new_scale(escala, escala), &Colorspace::device_rgb(), false, true)?;
    let (w, h, n) = (m.width() as usize, m.height() as usize, m.n() as usize);
    let passo = m.stride() as usize;
    let s = m.samples();
    let mut rgb = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            let i = y * passo + x * n;
            rgb.extend_from_slice(&s[i..i + 3]);
        }
    }
    Ok(Imagem { w, h, rgb })
}

/// Diagrama uma página HTML em folhas A4 e grava um PDF.
pub fn html_para_pdf(html: &str, saida: &Path, deitada: bool) -> Result<(), Erro> {
    let mut d = Document::from_copied_bytes(html.as_bytes(), "text/html")?;
    let (w, h) = if deitada { (A4.1, A4.0) } else { A4 };
    d.layout(w, h, 11.0)?;
    let mut g = DocumentWriter::new(caminho(saida)?, "pdf", "compress")?;
    for i in 0..d.page_count()? {
        let p = d.load_page(i)?;
        let folha = g.begin_page(p.bounds()?)?;
        p.run(&folha, &Matrix::IDENTITY)?;
        folha.end()?;
    }
    g.close()?;
    Ok(())
}
