// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Acesso ao MuPDF: abrir, desenhar e gravar.

use std::path::Path;

use mupdf::document_writer::DocumentWriter;
use mupdf::pdf::{Encryption, PdfDocument, PdfWriteOptions};
use mupdf::{Colorspace, Document, Matrix, Outline, TextPageFlags};

use crate::selecao::{Letra, LinhaTexto, TextoDaPagina};
use crate::{Erro, Imagem, aviso};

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
fn conferir(mut d: Document) -> Result<Document, Erro> {
    // Livro não tem folha: esta cabe na janela e tem letra de tamanho confortável
    if d.is_reflowable()? {
        d.layout(420.0, 680.0, 11.0)?;
    }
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

/// Largura e altura de cada página, em pontos.
pub fn tamanhos(d: &Document) -> Result<Vec<(f32, f32)>, Erro> {
    (0..d.page_count()?)
        .map(|i| {
            let b = d.load_page(i)?.bounds()?;
            Ok((b.width().max(1.0), b.height().max(1.0)))
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct ItemSumario {
    pub titulo: String,
    pub pagina: Option<usize>,
    pub nivel: usize,
}

/// O sumário em ordem de leitura. Documento sem sumário, ou com um estragado, devolve a lista vazia.
pub fn sumario(d: &Document) -> Vec<ItemSumario> {
    fn andar(l: Vec<Outline>, nivel: usize, r: &mut Vec<ItemSumario>) {
        for o in l {
            r.push(ItemSumario { titulo: o.title, pagina: o.dest.map(|x| x.loc.page_number as usize), nivel });
            andar(o.down, nivel + 1, r);
        }
    }
    let mut r = Vec::new();
    andar(d.outlines().unwrap_or_default(), 0, &mut r);
    r
}

/// O texto da página letra por letra, para selecionar e buscar.
pub fn letras(d: &Document, pagina: i32) -> Result<TextoDaPagina, Erro> {
    let t = d.load_page(pagina)?.to_text_page(TextPageFlags::empty())?;
    let (mut letras, mut linhas) = (Vec::new(), Vec::new());
    for (bloco, b) in t.blocks().enumerate() {
        for l in b.lines() {
            let inicio = letras.len();
            letras.extend(l.chars().map(|c| {
                let q = c.quad();
                let cantos = [q.ul.x, q.ul.y, q.ur.x, q.ur.y, q.ll.x, q.ll.y, q.lr.x, q.lr.y];
                Letra { c: c.char().unwrap_or('\u{FFFD}'), cantos }
            }));
            if letras.len() > inicio {
                let dir = l.dir();
                linhas.push(LinhaTexto { inicio, fim: letras.len(), dx: dir.x, dy: dir.y, bloco });
            }
        }
    }
    Ok(TextoDaPagina::novo(letras, linhas))
}

/// O texto de todas as páginas, com uma linha em branco entre elas.
pub fn texto(d: &Document) -> Result<String, Erro> {
    let mut s = String::new();
    for i in 0..d.page_count()? {
        s += &d.load_page(i)?.to_text_page(TextPageFlags::empty())?.to_text()?;
        s.push('\n');
    }
    Ok(s)
}

/// Um trecho achado: a página e os cantos de cada pedaço de linha, na ordem de [`Letra::cantos`].
#[derive(Debug, Clone, PartialEq)]
pub struct Acerto {
    pub pagina: usize,
    pub faixas: Vec<[f32; 8]>,
}

/// Procura em todas as páginas, sem diferenciar maiúsculas nem acentos.
pub fn buscar(d: &Document, procurado: &str, progresso: &mut dyn FnMut(usize, usize) -> bool) -> Result<Vec<Acerto>, Erro> {
    let n = d.page_count()?;
    let mut r = Vec::new();
    for i in 0..n {
        if !progresso(i as usize, n as usize) {
            return Err(Erro::Cancelado);
        }
        let t = letras(d, i)?;
        r.extend(t.buscar(procurado).into_iter().map(|x| Acerto { pagina: i as usize, faixas: t.faixas(x) }));
    }
    Ok(r)
}

/// Opções para gravar um arquivo novo: sem objetos soltos e compactado. A senha, se houver, fica.
pub(crate) fn opcoes() -> PdfWriteOptions {
    let mut o = PdfWriteOptions::default();
    o.set_garbage_level(2).set_compress(true).set_encryption(Encryption::Keep);
    o
}

/// Abre o arquivo para uma ferramenta, como PDF. O que não é PDF é convertido na memória.
pub fn abrir_como_pdf(p: &Path) -> Result<PdfDocument, Erro> {
    let d = match abrir(p) {
        Err(Erro::Senha) => return aviso("Este arquivo tem senha. Tire a senha em Ferramentas e tente de novo."),
        d => d?,
    };
    if d.is_pdf() { Ok(PdfDocument::try_from(d)?) } else { Ok(d.convert_to_pdf(0, -1, 0)?) }
}
