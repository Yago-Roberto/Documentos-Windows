// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O que é escrito por cima de todas as páginas: marca-d'água, cabeçalho, rodapé e números.

use std::path::{Path, PathBuf};

use mupdf::pdf::{PdfDocument, PdfObject, PdfPage};
use mupdf::{Buffer, Font, Image, Point};

use crate::ferramentas::salvar;
use crate::pdf::{abrir_como_pdf, desenhar};
use crate::{Erro, Imagem, aviso};

#[derive(Debug, Clone, PartialEq)]
pub enum Conteudo {
    Texto(String),
    /// Os bytes de um PNG.
    Imagem(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Marca {
    pub conteudo: Conteudo,
    /// De um canto ao outro da página.
    pub inclinada: bool,
    /// Que parte da página ela ocupa, de 0 a 1.
    pub tamanho: f32,
    /// De 0, que não aparece, a 1, que cobre a página.
    pub forca: f32,
    /// Do texto.
    pub cor: [f32; 3],
}

/// Os textos à esquerda, no meio e à direita. Os [`CAMPOS`] são trocados em cada página.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cabecalho {
    pub alto: [String; 3],
    pub pe: [String; 3],
    pub letra: f32,
    /// A primeira página fica sem nada, como a capa de um relatório.
    pub pular_capa: bool,
    /// O que entra no lugar de {data}.
    pub data: String,
}

pub const CAMPOS: [(&str, &str); 4] = [("{página}", "Página"), ("{total}", "Total"), ("{data}", "Data"), ("{arquivo}", "Arquivo")];

#[derive(Debug, Clone, PartialEq)]
pub enum Escrita {
    Marca(Marca),
    Cabecalho(Cabecalho),
}

/// Distância do texto até as bordas da página.
pub(crate) const BORDA: f32 = 28.0;

/// O texto nos códigos do Windows, que as fontes padrão do PDF entendem.
fn em_codigos(s: &str) -> Result<Vec<u8>, Erro> {
    const ALTOS: [(char, u8); 27] = [
        ('€', 0x80), ('‚', 0x82), ('ƒ', 0x83), ('„', 0x84), ('…', 0x85), ('†', 0x86), ('‡', 0x87), ('ˆ', 0x88), ('‰', 0x89),
        ('Š', 0x8A), ('‹', 0x8B), ('Œ', 0x8C), ('Ž', 0x8E), ('‘', 0x91), ('’', 0x92), ('“', 0x93), ('”', 0x94), ('•', 0x95),
        ('–', 0x96), ('—', 0x97), ('˜', 0x98), ('™', 0x99), ('š', 0x9A), ('›', 0x9B), ('œ', 0x9C), ('ž', 0x9E), ('Ÿ', 0x9F),
    ];
    s.chars()
        .map(|c| match c {
            ' '..='~' | '\u{A0}'..='\u{FF}' => Ok(c as u32 as u8),
            _ => match ALTOS.iter().find(|x| x.0 == c) {
                Some(x) => Ok(x.1),
                None => aviso(format!("A letra {c} não pode ser usada aqui.")),
            },
        })
        .collect()
}

/// Quanto o texto ocupa numa letra de tamanho 1.
pub(crate) fn largura(fonte: &str, s: &str) -> Result<f32, Erro> {
    let f = Font::new(fonte)?;
    let mut l = 0.0;
    for c in s.chars() {
        l += f.advance_glyph(f.encode_character(c as i32)?)?;
    }
    Ok(l)
}

pub(crate) fn letras(s: &str) -> Result<String, Erro> {
    Ok(em_codigos(s)?.iter().map(|b| format!("{b:02X}")).collect())
}

/// Escreve por cima do conteúdo das páginas.
pub(crate) struct Escritor {
    abre: PdfObject,
}

impl Escritor {
    pub fn novo(d: &mut PdfDocument) -> Result<Self, Erro> {
        Ok(Escritor { abre: d.add_stream(&Buffer::from_copied_bytes(b"q\n")?, None, false)? })
    }

    pub fn fonte(d: &mut PdfDocument, nome: &str) -> Result<PdfObject, Erro> {
        let f = d.new_object_from_str(&format!("<</Type/Font/Subtype/Type1/BaseFont/{nome}/Encoding/WinAnsiEncoding>>"))?;
        Ok(d.add_object(&f)?)
    }

    /// Acrescenta o [trecho] à página. Nele, a origem é o canto de baixo à esquerda de como a página é vista, mesmo girada.
    /// Cada recurso tem a categoria, o nome e o objeto.
    pub fn por(&self, d: &mut PdfDocument, pg: &PdfPage, tipo: &str, trecho: &str, recursos: &[(&str, &str, &PdfObject)]) -> Result<(), Erro> {
        let b = pg.bounds()?;
        let volta = pg.ctm()?.invert().ok_or(Erro::Falhou("página sem tamanho".into()))?;
        let ponto = |x: f32, y: f32| Point::new(b.x0 + x, b.y0 + y).transform(&volta);
        let (o, dx, dy) = (ponto(0.0, b.height()), ponto(1.0, b.height()), ponto(0.0, b.height() - 1.0));
        let s = format!(
            "Q\nq /Artifact <</Type/Pagination/Subtype/{tipo}>> BDC {} {} {} {} {} {} cm\n{trecho}\nEMC Q\n",
            dx.x - o.x, dx.y - o.y, dy.x - o.x, dy.y - o.y, o.x, o.y
        );
        let s = d.add_stream(&Buffer::from_copied_bytes(s.as_bytes())?, None, false)?;
        let mut o = pg.object();
        // Os recursos da página podem ser os mesmos de outras: cada uma ganha a sua lista
        let mut res = match o.get_dict_inheritable("Resources")? {
            Some(r) if r.is_dict()? => r.copy_dict()?,
            _ => d.new_dict()?,
        };
        for (categoria, nome, x) in recursos {
            let mut l = match res.get_dict(*categoria)? {
                Some(f) if f.is_dict()? => f.copy_dict()?,
                _ => d.new_dict()?,
            };
            l.dict_put(*nome, x.try_clone()?)?;
            res.dict_put(*categoria, l)?;
        }
        o.dict_put("Resources", res)?;
        let mut l = d.new_array()?;
        l.array_push(self.abre.try_clone()?)?;
        match o.get_dict("Contents")? {
            Some(c) if c.is_array()? => {
                for k in 0..c.len()? as i32 {
                    if let Some(c) = c.get_array(k)? {
                        l.array_push(c)?;
                    }
                }
            }
            Some(c) if !c.is_null()? => l.array_push(c)?,
            _ => {}
        }
        l.array_push(s)?;
        o.dict_put("Contents", l)?;
        Ok(())
    }
}

impl Marca {
    fn por(&self, d: &mut PdfDocument, paginas: &[usize]) -> Result<(), Erro> {
        let e = Escritor::novo(d)?;
        let veu = d.new_object_from_str(&format!("<</Type/ExtGState/ca {}/CA {}>>", self.forca, self.forca))?;
        let veu = d.add_object(&veu)?;
        // Na imagem, a proporção; no texto, a largura numa letra de tamanho 1
        let (categoria, nome, coisa, medida) = match &self.conteudo {
            Conteudo::Texto(s) => ("Font", "DocMarca", Escritor::fonte(d, "Helvetica-Bold")?, largura("Helvetica-Bold", s.trim())?),
            Conteudo::Imagem(b) => {
                let i = Image::from_bytes(b)?;
                let razao = i.height() as f32 / (i.width() as f32).max(1.0);
                ("XObject", "DocMarca", d.add_image(&i)?, razao)
            }
        };
        for p in paginas {
            let pg = d.load_pdf_page(*p as i32)?;
            let b = pg.bounds()?;
            let (w, h) = (b.width(), b.height());
            let (g, vao) = if self.inclinada { (h.atan2(w), w.hypot(h)) } else { (0.0, w) };
            let (sen, cos) = g.sin_cos();
            let mut s = format!("/DocVeu gs {cos} {sen} {} {cos} {} {} cm ", -sen, w / 2.0, h / 2.0);
            match &self.conteudo {
                Conteudo::Texto(t) => {
                    // Uma palavra curta não vira um letreiro mais alto que a página
                    let letra = (self.tamanho * vao / medida.max(0.01)).min(w.min(h) * 0.4 * self.tamanho);
                    let [r, v, a] = self.cor;
                    s += &format!("{r} {v} {a} rg BT /DocMarca {letra} Tf {} {} Td <{}> Tj ET", -medida * letra / 2.0, -letra * 0.35, letras(t.trim())?);
                }
                Conteudo::Imagem(_) => {
                    let lado = (self.tamanho * w).min(self.tamanho * h / medida.max(0.001));
                    s += &format!("{lado} 0 0 {} {} {} cm /DocMarca Do", lado * medida, -lado / 2.0, -lado * medida / 2.0);
                }
            }
            e.por(d, &pg, "Watermark", &s, &[("ExtGState", "DocVeu", &veu), (categoria, nome, &coisa)])?;
        }
        Ok(())
    }
}

impl Cabecalho {
    pub fn vazio(&self) -> bool {
        self.alto.iter().chain(&self.pe).all(|s| s.trim().is_empty())
    }

    fn por(&self, d: &mut PdfDocument, paginas: &[usize], total: usize, arquivo: &str) -> Result<(), Erro> {
        let e = Escritor::novo(d)?;
        let fonte = Escritor::fonte(d, "Helvetica")?;
        for p in paginas.iter().filter(|p| !self.pular_capa || **p > 0) {
            let pg = d.load_pdf_page(*p as i32)?;
            let b = pg.bounds()?;
            let (w, h) = (b.width(), b.height());
            for (textos, em_cima) in [(&self.alto, true), (&self.pe, false)] {
                let mut s = String::from("0 g");
                for (lado, t) in textos.iter().enumerate().filter(|x| !x.1.trim().is_empty()) {
                    let t = t.trim().replace("{página}", &(p + 1).to_string()).replace("{total}", &total.to_string());
                    let t = t.replace("{data}", &self.data).replace("{arquivo}", arquivo);
                    let l = largura("Helvetica", &t)?;
                    // Um texto mais largo que a página encolhe até caber
                    let letra = self.letra.min((w - 2.0 * BORDA).max(10.0) / l.max(0.01));
                    let x = match lado {
                        0 => BORDA,
                        1 => (w - l * letra) / 2.0,
                        _ => w - BORDA - l * letra,
                    };
                    let y = if em_cima { h - BORDA - letra * 0.7 } else { BORDA };
                    s += &format!(" BT /DocCabecalho {letra} Tf {x} {y} Td <{}> Tj ET", letras(&t)?);
                }
                if s.len() > 3 {
                    e.por(d, &pg, if em_cima { "Header" } else { "Footer" }, &s, &[("Font", "DocCabecalho", &fonte)])?;
                }
            }
        }
        Ok(())
    }
}

impl Escrita {
    fn por(&self, d: &mut PdfDocument, paginas: &[usize], total: usize, origem: &Path) -> Result<(), Erro> {
        match self {
            Escrita::Marca(m) => m.por(d, paginas),
            Escrita::Cabecalho(c) => {
                c.por(d, paginas, total, &origem.file_stem().unwrap_or_default().to_string_lossy())
            }
        }
    }
}

/// Faz em [destino] uma cópia com a escrita em todas as páginas.
pub fn escrever(origem: &Path, o_que: &Escrita, destino: &Path) -> Result<PathBuf, Erro> {
    let mut d = abrir_como_pdf(origem)?;
    let n = d.page_count()? as usize;
    o_que.por(&mut d, &(0..n).collect::<Vec<_>>(), n, origem)?;
    salvar(&d, destino)
}

/// Como uma página vai ficar, com o lado maior de [lado] pontos. Com a capa sem nada, mostra a segunda.
pub fn previa(origem: &Path, o_que: &Escrita, lado: f32) -> Result<Imagem, Erro> {
    let mut d = abrir_como_pdf(origem)?;
    let n = d.page_count()? as usize;
    let p = usize::from(n > 1 && matches!(o_que, Escrita::Cabecalho(c) if c.pular_capa));
    o_que.por(&mut d, &[p], n, origem)?;
    let b = d.load_page(p as i32)?.bounds()?;
    desenhar(&d, p as i32, lado / b.width().max(b.height()))
}
