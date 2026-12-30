// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Acesso ao MuPDF: abrir, desenhar e gravar.

use std::path::Path;

use mupdf::pdf::{Encryption, LinkAction, PdfAction, PdfDestination, PdfDocument, PdfLink, PdfPage, PdfWriteOptions};
use mupdf::{Colorspace, Document, Link, Matrix, Outline, Pixmap, TextPageFlags};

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
pub(crate) fn conferir(mut d: Document) -> Result<Document, Erro> {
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
    Ok(Imagem::do_mapa(&m))
}

impl Imagem {
    /// Os pontos de um desenho do MuPDF em RGB.
    pub(crate) fn do_mapa(m: &Pixmap) -> Imagem {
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
        Imagem { w, h, rgb }
    }
}

/// Uma página HTML diagramada em folhas A4.
pub fn abrir_html(html: &str, deitada: bool) -> Result<Document, Erro> {
    let mut d = Document::from_copied_bytes(html.as_bytes(), "text/html")?;
    let (w, h) = if deitada { (A4.1, A4.0) } else { A4 };
    d.layout(w, h, 11.0)?;
    Ok(d)
}

/// Diagrama uma página HTML em folhas A4 e grava um PDF.
pub fn html_para_pdf(html: &str, saida: &Path, deitada: bool) -> Result<(), Erro> {
    Ok(como_pdf(&abrir_html(html, deitada)?)?.save_with_options(caminho(saida)?, opcoes())?)
}

/// As páginas de um documento de outro formato num PDF na memória, com os links e o sumário.
pub fn como_pdf(d: &Document) -> Result<PdfDocument, Erro> {
    let mut r = d.convert_to_pdf(0, -1, 0)?;
    // Links e sumário ajudam, mas um estragado não pode impedir a conversão
    for i in 0..d.page_count()? {
        let links: Vec<PdfLink> = d.load_page(i)?.links().into_iter().flatten().filter_map(link).collect();
        if !links.is_empty() {
            let _ = PdfPage::try_from(r.load_page(i)?)?.add_links(&mut r, &links);
        }
    }
    if let Ok(s) = d.outlines()
        && !s.is_empty()
    {
        let _ = r.set_outlines(&s);
    }
    Ok(r)
}

fn link(l: Link) -> Option<PdfLink> {
    let acao = match l.dest {
        Some(x) => PdfAction::GoTo(PdfDestination::Page { page: x.loc.page_number, kind: x.kind }),
        None if web(&l.uri) => PdfAction::Uri(l.uri),
        None => return None,
    };
    Some(PdfLink { bounds: l.bounds, action: LinkAction::Action(acao) })
}

/// Endereço que se pode abrir fora do documento.
pub(crate) fn web(uri: &str) -> bool {
    ["http://", "https://", "mailto:"].iter().any(|p| uri.starts_with(p))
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

/// Como [`abrir`], para as ferramentas e o conversor: um arquivo protegido vira uma mensagem que diz o que fazer.
pub fn abrir_sem_senha(p: &Path) -> Result<Document, Erro> {
    match abrir(p) {
        Err(Erro::Senha) => aviso("Este arquivo tem senha. Tire a senha em Ferramentas e tente de novo."),
        d => d,
    }
}

/// Abre o arquivo para uma ferramenta, como PDF. O que não é PDF é convertido na memória.
pub fn abrir_como_pdf(p: &Path) -> Result<PdfDocument, Erro> {
    let d = abrir_sem_senha(p)?;
    if d.is_pdf() { Ok(PdfDocument::try_from(d)?) } else { como_pdf(&d) }
}
