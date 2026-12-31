// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Comentários de uma revisão: sublinhar, riscar, notas, formas e a lista de tudo que foi anotado.

use std::collections::HashMap;

use mupdf::pdf::{LineEndingStyle, PdfAnnotation, PdfAnnotationType};
use mupdf::{Point, Quad, Rect};

use crate::editor::{Cor, Editor, rgb};
use crate::medidas::{desenhar_anotacao, tipo_da};
use crate::pdf::letras;
use crate::selecao::TextoDaPagina;
use crate::{Erro, aviso};

/// O que se faz com um trecho de texto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Traco {
    Marcar,
    Sublinhar,
    Riscar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forma {
    Retangulo,
    Elipse,
    Linha,
    Seta,
}

impl Forma {
    pub const TODAS: [(Forma, &str); 4] = [(Forma::Retangulo, "Retângulo"), (Forma::Elipse, "Elipse"), (Forma::Linha, "Linha"), (Forma::Seta, "Seta")];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Especie {
    Marcado,
    Sublinhado,
    Riscado,
    Nota,
    Texto,
    Desenho,
    /// Sem [Forma] quando é um desenho que este programa não faz.
    Forma(Option<Forma>),
    Outro,
}

impl Especie {
    pub fn nome(self) -> &'static str {
        match self {
            Especie::Marcado => "Marcado",
            Especie::Sublinhado => "Sublinhado",
            Especie::Riscado => "Riscado",
            Especie::Nota => "Nota",
            Especie::Texto => "Texto",
            Especie::Desenho => "Desenho",
            Especie::Forma(f) => Forma::TODAS.iter().find(|x| Some(x.0) == f).map_or("Forma", |x| x.1),
            Especie::Outro => "Anotação",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Comentario {
    pub pagina: usize,
    /// O número da anotação na página.
    pub indice: usize,
    pub especie: Especie,
    /// O que a pessoa escreveu.
    pub texto: String,
    /// O texto do documento que está marcado.
    pub trecho: String,
    /// Esquerda, alto, direita e baixo.
    pub area: [f32; 4],
}

/// Os trechos já lidos, por página e lugar. Eles só mudam quando as páginas mudam.
pub type Trechos = HashMap<(usize, Vec<u32>), String>;

/// As letras que têm o centro dentro de um dos quadros, com um espaço entre as linhas.
fn trecho(t: &TextoDaPagina, quadros: &[Quad]) -> String {
    let mut s = String::new();
    for q in quadros {
        let r = Rect::from(q.clone());
        for l in &t.linhas {
            let antes = s.len();
            s.extend(t.letras[l.inicio..l.fim].iter().filter(|l| r.contains((l.cantos[0] + l.cantos[6]) / 2.0, (l.cantos[1] + l.cantos[7]) / 2.0)).map(|l| l.c));
            if s.len() > antes {
                s.push(' ');
            }
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Editor {
    /// Marca, sublinha ou risca os trechos de linha dados pelos cantos, na ordem de [`crate::selecao::Letra::cantos`].
    pub fn tracar(&mut self, pagina: usize, traco: Traco, faixas: &[[f32; 8]], cor: Cor) -> Result<(), Erro> {
        if faixas.is_empty() {
            return Ok(());
        }
        let ponto = |f: &[f32; 8], i: usize| Point::new(f[i], f[i + 1]);
        let quads: Vec<Quad> = faixas.iter().map(|f| Quad::new(ponto(f, 0), ponto(f, 2), ponto(f, 4), ponto(f, 6))).collect();
        self.operacao("Marcar", None, |d| {
            let mut p = d.load_pdf_page(pagina as i32)?;
            let mut a = match traco {
                Traco::Marcar => p.add_highlight_annotation(quads)?,
                Traco::Sublinhar => p.add_underline_annotation(quads.clone())?,
                Traco::Riscar => p.add_strikeout_annotation(quads.clone())?,
            };
            a.set_color(rgb(cor))?;
            a.update()?;
            p.update()?;
            if traco == Traco::Marcar {
                return Ok(());
            }
            // A linha do MuPDF é fina demais para uma revisão e não segue a cor
            let volta = p.ctm()?.invert().ok_or(Erro::Falhou("página sem tamanho".into()))?;
            let ponto = |f: &[f32; 8], lado: usize, k: f32| {
                // [k] desce do alto da linha até o pé dela
                let (c, b) = (lado * 2, lado * 2 + 4);
                Point::new(f[c] + (f[b] - f[c]) * k, f[c + 1] + (f[b + 1] - f[c + 1]) * k).transform(&volta)
            };
            let mut s = format!("{} {} {} RG ", cor[0], cor[1], cor[2]);
            let mut pontos = Vec::new();
            for f in faixas {
                let alto = (f[4] - f[0]).hypot(f[5] - f[1]);
                let k = if traco == Traco::Sublinhar { 0.93 } else { 0.56 };
                let (x, y) = (ponto(f, 0, k), ponto(f, 1, k));
                s += &format!("{} w {} {} m {} {} l S ", (alto * 0.075).max(0.7), x.x, x.y, y.x, y.y);
                pontos.extend([ponto(f, 0, 0.0), ponto(f, 1, 0.0), ponto(f, 0, 1.0), ponto(f, 1, 1.0)]);
            }
            desenhar_anotacao(d, &a, &s, "", &pontos)
        })
    }

    /// Prende uma nota no ponto ([x], [y]). Na página fica só o ícone; o texto aparece ao tocar nele.
    pub fn nota(&mut self, pagina: usize, x: f32, y: f32, texto: &str, cor: Cor) -> Result<(), Erro> {
        if texto.trim().is_empty() {
            return Ok(());
        }
        self.operacao("Nota", None, |d| {
            let mut p = d.load_pdf_page(pagina as i32)?;
            let b = p.bounds()?;
            let (x, y) = ((x - 10.0).clamp(b.x0, (b.x1 - 20.0).max(b.x0)), (y - 10.0).clamp(b.y0, (b.y1 - 20.0).max(b.y0)));
            let mut a = p.add_text_annotation(Rect::new(x, y, x + 20.0, y + 20.0), texto.trim())?;
            a.set_icon_name("Note")?;
            a.set_color(rgb(cor))?;
            a.update()?;
            p.update()?;
            Ok(())
        })
    }

    /// Desenha uma forma entre dois pontos.
    pub fn forma(&mut self, pagina: usize, forma: Forma, de: (f32, f32), ate: (f32, f32), cor: Cor, espessura: f32) -> Result<(), Erro> {
        if (de.0 - ate.0).hypot(de.1 - ate.1) < 1.0 {
            return Ok(());
        }
        let r = Rect::new(de.0.min(ate.0), de.1.min(ate.1), de.0.max(ate.0), de.1.max(ate.1));
        self.operacao("Forma", None, |d| {
            let mut p = d.load_pdf_page(pagina as i32)?;
            let mut a = match forma {
                Forma::Retangulo => p.add_rect_annotation(r)?,
                Forma::Elipse => p.add_circle_annotation(r)?,
                Forma::Linha | Forma::Seta => p.add_line_annotation(Point::new(de.0, de.1), Point::new(ate.0, ate.1))?,
            };
            if forma == Forma::Seta {
                a.set_line_ending_styles(LineEndingStyle::None, LineEndingStyle::OpenArrow)?;
            }
            a.set_color(rgb(cor))?;
            a.set_border_width(espessura)?;
            a.update()?;
            p.update()?;
            Ok(())
        })
    }

    /// Troca o que está escrito numa anotação, sem mexer no desenho dela.
    pub fn comentar(&mut self, pagina: usize, indice: usize, texto: &str) -> Result<(), Erro> {
        let tipo = self.load_pdf_page(pagina as i32)?.annotations().nth(indice).map(|a| a.r#type()).transpose()?;
        match tipo {
            None => return aviso("Esta anotação não está mais na página."),
            Some(PdfAnnotationType::FreeText) => return aviso("O texto escrito na página não pode ser trocado. Exclua e escreva de novo."),
            _ => {}
        }
        self.operacao("Comentar", None, |d| {
            let p = d.load_pdf_page(pagina as i32)?;
            if let Some(a) = p.annotations().nth(indice) {
                let mut o = a.object();
                o.dict_put("Contents", d.new_string(texto.trim())?)?;
                // A versão com formatação diria outra coisa
                o.dict_delete("RC")?;
            }
            Ok(())
        })
    }

    /// Tudo que foi anotado, na ordem das páginas e de cima para baixo. As medidas têm a lista delas.
    pub fn comentarios(&self, lidos: &mut Trechos) -> Result<Vec<Comentario>, Erro> {
        let mut r: Vec<Comentario> = Vec::new();
        for i in 0..self.page_count()? {
            let Some(l) = self.find_page(i)?.get_dict("Annots")? else { continue };
            // Abrir a página custa caro, e muitas só têm links
            let mut tem = false;
            for k in 0..l.len()? as i32 {
                if let Some(s) = l.get_array(k)?.map(|o| o.get_dict("Subtype")).transpose()?.flatten() {
                    tem |= !matches!(s.as_name()?.as_slice(), b"Link" | b"Widget" | b"Popup" | b"Stamp");
                }
            }
            if !tem {
                continue;
            }
            let p = self.load_pdf_page(i)?;
            let mut texto = None;
            for (indice, a) in p.annotations().enumerate() {
                if tipo_da(&a.object())?.is_some() {
                    continue;
                }
                let especie = match a.r#type()? {
                    PdfAnnotationType::Highlight => Especie::Marcado,
                    PdfAnnotationType::Underline | PdfAnnotationType::Squiggly => Especie::Sublinhado,
                    PdfAnnotationType::StrikeOut => Especie::Riscado,
                    PdfAnnotationType::Text => Especie::Nota,
                    PdfAnnotationType::FreeText => Especie::Texto,
                    PdfAnnotationType::Ink => Especie::Desenho,
                    PdfAnnotationType::Square => Especie::Forma(Some(Forma::Retangulo)),
                    PdfAnnotationType::Circle => Especie::Forma(Some(Forma::Elipse)),
                    PdfAnnotationType::Line => {
                        let mut seta = false;
                        if let Some(l) = a.object().get_dict("LE")? {
                            for k in 0..l.len()? as i32 {
                                seta |= l.get_array(k)?.map(|n| n.as_name()).transpose()?.is_some_and(|n| n.ends_with(b"Arrow"));
                            }
                        }
                        Especie::Forma(Some(if seta { Forma::Seta } else { Forma::Linha }))
                    }
                    PdfAnnotationType::Polygon | PdfAnnotationType::PolyLine => Especie::Forma(None),
                    PdfAnnotationType::Caret | PdfAnnotationType::FileAttachment => Especie::Outro,
                    _ => continue,
                };
                let trecho = if matches!(especie, Especie::Marcado | Especie::Sublinhado | Especie::Riscado) {
                    self.trecho_da(i as usize, &a, &mut texto, lidos)?
                } else {
                    String::new()
                };
                let b = a.bounds()?;
                let escrito = a.contents()?.unwrap_or_default().trim().to_string();
                r.push(Comentario { pagina: i as usize, indice, especie, texto: escrito, trecho, area: [b.x0, b.y0, b.x1, b.y1] });
            }
        }
        r.sort_by(|a, b| (a.pagina, a.area[1]).partial_cmp(&(b.pagina, b.area[1])).unwrap_or(std::cmp::Ordering::Equal));
        Ok(r)
    }

    fn trecho_da(&self, pagina: usize, a: &PdfAnnotation, texto: &mut Option<TextoDaPagina>, lidos: &mut Trechos) -> Result<String, Erro> {
        let quads = a.quad_points().unwrap_or_default();
        let chave = (pagina, quads.iter().flat_map(|q| [q.ul.x, q.ul.y, q.lr.x, q.lr.y]).map(f32::to_bits).collect());
        if let Some(s) = lidos.get(&chave) {
            return Ok(s.clone());
        }
        let t = match texto {
            Some(t) => t,
            None => texto.insert(letras(self, pagina as i32)?),
        };
        let s = trecho(t, &quads);
        lidos.insert(chave, s.clone());
        Ok(s)
    }
}
