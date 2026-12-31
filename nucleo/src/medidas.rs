// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Medidas sobre um desenho em escala. Cada uma é uma anotação de cota comum do PDF, que os outros leitores também mostram.

use mupdf::drawing::DrawingItem;
use mupdf::pdf::{PdfAnnotation, PdfAnnotationType, PdfDocument, PdfObject, PdfPage};
use mupdf::{Buffer, Font, Point};

use crate::editor::Editor;
use crate::{Erro, aviso};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Distancia,
    Perimetro,
    Area,
}

impl Tipo {
    pub fn nome(self) -> &'static str {
        match self {
            Tipo::Distancia => "Distância",
            Tipo::Perimetro => "Perímetro",
            Tipo::Area => "Área",
        }
    }

    /// De quantos pontos a medida precisa.
    pub fn minimo(self) -> usize {
        if self == Tipo::Area { 3 } else { 2 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Medida {
    pub pagina: usize,
    /// O número da anotação na página.
    pub indice: usize,
    pub tipo: Tipo,
    /// Em pontos, como a página é vista.
    pub pontos: Vec<(f32, f32)>,
    /// Quantas vezes o real é maior que o papel.
    pub escala: f32,
}

/// A cor das medidas.
const AZUL: [f32; 3] = [0.059, 0.373, 0.722];
/// Um ponto do papel, em metros.
const METRO: f64 = 0.0254 / 72.0;
/// A escala da medida, para ler de volta.
const CHAVE: &str = "DocEscala";

fn numero(v: f64, casas: usize) -> String {
    format!("{v:.casas$}").replace('.', ",")
}

/// Um comprimento em metros, na unidade em que ele se lê melhor.
pub fn comprimento(m: f64) -> String {
    if m >= 1.0 {
        format!("{} m", numero(m, 2))
    } else if m >= 0.01 {
        format!("{} cm", numero(m * 100.0, 1))
    } else {
        format!("{} mm", numero(m * 1000.0, 1))
    }
}

pub fn superficie(m2: f64) -> String {
    if m2 >= 1.0 { format!("{} m²", numero(m2, 2)) } else { format!("{} cm²", numero(m2 * 1e4, 1)) }
}

/// "1:50", ou "1:47,3" numa escala tirada de uma medida conhecida.
pub fn escala_escrita(e: f32) -> String {
    let s = numero(e as f64, 2);
    format!("1:{}", s.trim_end_matches('0').trim_end_matches(','))
}

impl Medida {
    /// O contorno, em metros. Numa área, ele fecha.
    pub fn comprimento(&self) -> f64 {
        let l = &self.pontos;
        let volta = (self.tipo == Tipo::Area && l.len() > 2).then(|| (l[l.len() - 1], l[0]));
        let trechos = l.windows(2).map(|p| (p[0], p[1])).chain(volta);
        trechos.map(|(a, b)| ((a.0 - b.0) as f64).hypot((a.1 - b.1) as f64)).sum::<f64>() * METRO * self.escala as f64
    }

    /// Em metros quadrados; zero no que não é área.
    pub fn superficie(&self) -> f64 {
        if self.tipo != Tipo::Area {
            return 0.0;
        }
        (self.cruz().0 / 2.0).abs() * (METRO * self.escala as f64).powi(2)
    }

    /// O dobro da área com sinal e o centro, a partir do primeiro ponto.
    fn cruz(&self) -> (f64, f64, f64) {
        let l = &self.pontos;
        let Some(o) = l.first() else { return (0.0, 0.0, 0.0) };
        let p = |i: usize| ((l[i % l.len()].0 - o.0) as f64, (l[i % l.len()].1 - o.1) as f64);
        let (mut a, mut x, mut y) = (0.0, 0.0, 0.0);
        for i in 0..l.len() {
            let (p, q) = (p(i), p(i + 1));
            let c = p.0 * q.1 - q.0 * p.1;
            (a, x, y) = (a + c, x + (p.0 + q.0) * c, y + (p.1 + q.1) * c);
        }
        if a.abs() < 1e-6 { (a, o.0 as f64, o.1 as f64) } else { (a, o.0 as f64 + x / (3.0 * a), o.1 as f64 + y / (3.0 * a)) }
    }

    pub fn valor(&self) -> String {
        if self.tipo == Tipo::Area { superficie(self.superficie()) } else { comprimento(self.comprimento()) }
    }

    /// Onde o valor é escrito: no centro da área ou na metade do caminho.
    pub fn lugar_do_valor(&self) -> (f32, f32) {
        let l = &self.pontos;
        if self.tipo == Tipo::Area {
            let (_, x, y) = self.cruz();
            return (x as f32, y as f32);
        }
        let trecho = |p: &[(f32, f32)]| (p[0].0 - p[1].0).hypot(p[0].1 - p[1].1);
        let mut falta = l.windows(2).map(trecho).sum::<f32>() / 2.0;
        for p in l.windows(2) {
            let d = trecho(p);
            if d >= falta && d > 0.0 {
                let k = falta / d;
                return (p[0].0 + (p[1].0 - p[0].0) * k, p[0].1 + (p[1].1 - p[0].1) * k);
            }
            falta -= d;
        }
        l.last().copied().unwrap_or_default()
    }
}

/// O nome de cada medida na lista: "Área 1", "Área 2", "Distância 1".
pub fn nomes(l: &[Medida]) -> Vec<String> {
    let mut n = [0; 3];
    l.iter()
        .map(|m| {
            n[m.tipo as usize] += 1;
            format!("{} {}", m.tipo.nome(), n[m.tipo as usize])
        })
        .collect()
}

/// As medidas numa tabela que o Excel em português abre direto.
pub fn csv(l: &[Medida]) -> String {
    let mut s = String::from("\u{FEFF}Medida;Página;Escala;Comprimento (m);Área (m²)\r\n");
    for (n, m) in nomes(l).iter().zip(l) {
        let area = if m.tipo == Tipo::Area { numero(m.superficie(), 4) } else { String::new() };
        s += &format!("{n};{};{};{};{area}\r\n", m.pagina + 1, escala_escrita(m.escala), numero(m.comprimento(), 4));
    }
    s
}

/// Troca o desenho da anotação por [desenho], em volta destes pontos. Tudo nas medidas do arquivo, e não nas da página vista.
pub(crate) fn desenhar_anotacao(d: &mut PdfDocument, a: &PdfAnnotation, desenho: &str, recursos: &str, pontos: &[Point]) -> Result<(), Erro> {
    let ponta = |f: fn(f32, f32) -> f32, v: fn(&Point) -> f32| pontos.iter().map(v).reduce(f).unwrap_or(0.0);
    // O retângulo da anotação e o do desenho são o mesmo, para o desenho não esticar
    let r = format!("[{} {} {} {}]", ponta(f32::min, |p| p.x), ponta(f32::min, |p| p.y), ponta(f32::max, |p| p.x), ponta(f32::max, |p| p.y));
    let dic = d.new_object_from_str(&format!("<</Type/XObject/Subtype/Form/BBox{r}/Resources<<{recursos}>>>>"))?;
    let desenho = d.add_stream(&Buffer::from_copied_bytes(desenho.as_bytes())?, Some(&dic), false)?;
    let mut ap = d.new_dict()?;
    ap.dict_put("N", desenho)?;
    let mut o = a.object();
    o.dict_put("AP", ap)?;
    o.dict_put("Rect", d.new_object_from_str(&r)?)?;
    Ok(())
}

/// Escreve na anotação o valor, a escala e o desenho dela.
fn vestir(d: &mut PdfDocument, pg: &PdfPage, a: &mut PdfAnnotation, m: &Medida) -> Result<(), Erro> {
    let valor = m.valor();
    let b = pg.bounds()?;
    // Numa prancha grande, a letra acompanha a folha
    let tam = ((b.width().max(b.height())) / 84.0).clamp(8.0, 30.0);
    a.set_contents(&valor)?;
    a.set_color(mupdf::color::AnnotationColor::Rgb { red: AZUL[0], green: AZUL[1], blue: AZUL[2] })?;
    a.set_border_width(tam / 8.0)?;
    a.update()?;

    let volta = pg.ctm()?.invert().ok_or(Erro::Falhou("página sem tamanho".into()))?;
    let ponto = |x: f32, y: f32| Point::new(x, y).transform(&volta);
    let f = Font::new("Helvetica")?;
    let mut largura = 0.0;
    for c in valor.chars() {
        largura += f.advance_glyph(f.encode_character(c as i32)?)? * tam;
    }
    let (cx, cy) = m.lugar_do_valor();
    let (cw, ch) = (largura / 2.0 + tam * 0.6, tam * 0.8);
    let caixa = [(cx - cw, cy - ch), (cx + cw, cy - ch), (cx + cw, cy + ch), (cx - cw, cy + ch)];
    let caminho = |l: &[(f32, f32)]| -> String {
        l.iter()
            .enumerate()
            .map(|(i, p)| {
                let q = ponto(p.0, p.1);
                format!("{} {} {} ", q.x, q.y, if i == 0 { "m" } else { "l" })
            })
            .collect()
    };
    let azul = format!("{} {} {}", AZUL[0], AZUL[1], AZUL[2]);
    let mut s = format!("q {azul} RG {azul} rg {} w 1 J 1 j ", tam / 8.0);
    if m.tipo == Tipo::Area {
        s += &format!("q /Claro gs {}h f Q {}h S ", caminho(&m.pontos), caminho(&m.pontos));
    } else {
        s += &format!("{}S ", caminho(&m.pontos));
    }
    let k = tam * 0.3;
    for p in &m.pontos {
        s += &format!("1 g {}h B ", caminho(&[(p.0 - k, p.1), (p.0, p.1 - k), (p.0 + k, p.1), (p.0, p.1 + k)]));
    }
    let (o, d1, d2) = (ponto(cx - largura / 2.0, cy + tam * 0.36), ponto(cx - largura / 2.0 + 1.0, cy + tam * 0.36), ponto(cx - largura / 2.0, cy + tam * 0.36 - 1.0));
    let letras: String = valor.chars().map(|c| format!("{:02X}", c as u32 & 0xFF)).collect();
    s += &format!(
        "{azul} rg {}h f 1 g BT /Letra {tam} Tf {} {} {} {} {} {} Tm <{letras}> Tj ET Q",
        caminho(&caixa), d1.x - o.x, d1.y - o.y, d2.x - o.x, d2.y - o.y, o.x, o.y
    );

    let todos: Vec<Point> = m.pontos.iter().flat_map(|p| [(p.0 - tam, p.1 - tam), (p.0 + tam, p.1 + tam)]).chain(caixa).map(|p| ponto(p.0, p.1)).collect();
    let recursos = "/Font<</Letra<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>>>/ExtGState<</Claro<</ca 0.15>>>>";
    desenhar_anotacao(d, a, &s, recursos, &todos)?;
    let mut o = a.object();
    o.dict_put(CHAVE, d.new_real(m.escala)?)?;
    let intencao = match m.tipo {
        Tipo::Distancia => "LineDimension",
        Tipo::Perimetro => "PolyLineDimension",
        Tipo::Area => "PolygonDimension",
    };
    o.dict_put("IT", d.new_name(intencao)?)?;
    // A escala como o PDF a descreve, para outros programas
    let k = METRO * m.escala as f64;
    let e = escala_escrita(m.escala).replace(',', ".");
    let medida = format!("<</Type/Measure/Subtype/RL/R({e})/X[<</U(m)/C {k:.9}/D 100>>]/D[<</U(m)/C 1/D 100>>]/A[<</U(m2)/C 1/D 100>>]>>");
    o.dict_put("Measure", d.new_object_from_str(&medida)?)?;
    Ok(())
}

pub(crate) fn tipo_da(o: &PdfObject) -> Result<Option<Tipo>, Erro> {
    if o.get_dict(CHAVE)?.is_none() {
        return Ok(None);
    }
    let it = o.get_dict("IT")?.map(|n| n.as_name().map(|b| b.to_vec())).transpose()?;
    Ok(match it.as_deref() {
        Some(b"LineDimension") => Some(Tipo::Distancia),
        Some(b"PolyLineDimension") => Some(Tipo::Perimetro),
        Some(b"PolygonDimension") => Some(Tipo::Area),
        _ => None,
    })
}

impl Editor {
    /// Põe uma medida na página, pelos pontos como a pessoa a vê.
    pub fn medir(&mut self, pagina: usize, tipo: Tipo, pontos: &[(f32, f32)], escala: f32) -> Result<(), Erro> {
        if pontos.len() < tipo.minimo() || !(escala.is_finite() && escala > 0.0) {
            return aviso("Faltam pontos para esta medida.");
        }
        let m = Medida { pagina, indice: 0, tipo, pontos: pontos.to_vec(), escala };
        if m.comprimento() <= 0.0 {
            return aviso("Os pontos da medida estão no mesmo lugar.");
        }
        self.operacao("Medir", None, |d| {
            let mut pg = d.load_pdf_page(pagina as i32)?;
            let l: Vec<Point> = pontos.iter().map(|p| Point::new(p.0, p.1)).collect();
            let mut a = match tipo {
                Tipo::Distancia => pg.add_line_annotation(l[0], l[1])?,
                Tipo::Perimetro => pg.add_polyline_annotation(l)?,
                Tipo::Area => pg.add_polygon_annotation(l)?,
            };
            vestir(d, &pg, &mut a, &m)
        })
    }

    /// Todas as medidas do documento, na ordem das páginas.
    pub fn medidas(&self) -> Result<Vec<Medida>, Erro> {
        let mut r = Vec::new();
        for i in 0..self.page_count()? {
            // Abrir a página custa caro num documento grande: antes, vê se há alguma medida nela
            let Some(l) = self.find_page(i)?.get_dict("Annots")? else { continue };
            let mut tem = false;
            for k in 0..l.len()? as i32 {
                tem |= l.get_array(k)?.is_some_and(|o| matches!(tipo_da(&o), Ok(Some(_))));
            }
            if !tem {
                continue;
            }
            for (indice, a) in self.load_pdf_page(i)?.annotations().enumerate() {
                let o = a.object();
                let Some(tipo) = tipo_da(&o)? else { continue };
                let pontos = match a.r#type()? {
                    PdfAnnotationType::Line => {
                        let (p, q) = a.line()?;
                        vec![p, q]
                    }
                    _ => a.vertices()?,
                };
                let escala = o.get_dict(CHAVE)?.map_or(Ok(1.0), |e| e.as_float())?;
                r.push(Medida { pagina: i as usize, indice, tipo, pontos: pontos.iter().map(|p| (p.x, p.y)).collect(), escala });
            }
        }
        Ok(r)
    }

    /// Refaz todas as medidas do documento em outra escala.
    pub fn trocar_escala(&mut self, escala: f32) -> Result<(), Erro> {
        let l = self.medidas()?;
        self.operacao("Escala", None, |d| {
            for mut m in l {
                m.escala = escala;
                let pg = d.load_pdf_page(m.pagina as i32)?;
                let mut a = pg.annotations().nth(m.indice).ok_or(Erro::Falhou("a medida não está mais na página".into()))?;
                vestir(d, &pg, &mut a, &m)?;
            }
            Ok(())
        })
    }

    /// Os traços retos do desenho da página, para a medida se prender neles.
    pub fn linhas(&self, pagina: usize) -> Result<Vec<[f32; 4]>, Erro> {
        let mut r = Vec::new();
        let mut por = |a: Point, b: Point| {
            if a.x.is_finite() && a.y.is_finite() && b.x.is_finite() && b.y.is_finite() {
                r.push([a.x, a.y, b.x, b.y]);
            }
        };
        // Pela página comum, os pontos vêm como ela é vista, já girada
        let p = self.load_pdf_page(pagina as i32)?;
        let p: &mupdf::Page = &p;
        let nossa = |c: Option<[f32; 3]>| c.is_some_and(|c| c.iter().zip(AZUL).all(|(a, b)| (a - b).abs() < 0.004));
        for d in p.drawings()? {
            // As etiquetas e as marcas das medidas já feitas não são do desenho
            if nossa(d.color) || nossa(d.fill) {
                continue;
            }
            for i in d.items {
                match i {
                    DrawingItem::Line(a, b) => por(a, b),
                    // De uma curva, só as pontas servem para prender
                    DrawingItem::Curve(a, _, _, b) => {
                        por(a, a);
                        por(b, b);
                    }
                    DrawingItem::Rect { rect: q, .. } => {
                        let l = [Point::new(q.x0, q.y0), Point::new(q.x1, q.y0), Point::new(q.x1, q.y1), Point::new(q.x0, q.y1)];
                        (0..4).for_each(|k| por(l[k], l[(k + 1) % 4]));
                    }
                    DrawingItem::Quad(q) => {
                        let l = [q.ul, q.ur, q.lr, q.ll];
                        (0..4).for_each(|k| por(l[k].clone(), l[(k + 1) % 4].clone()));
                    }
                }
            }
        }
        Ok(r)
    }
}

/// O ponto do desenho mais perto de ([x], [y]), até [alcance]. As pontas e os cantos ganham do meio de uma linha.
pub fn prender(linhas: &[[f32; 4]], x: f32, y: f32, alcance: f32) -> Option<(f32, f32)> {
    let (mut ponta, mut meio) = ((alcance, None), (alcance, None));
    for l in linhas {
        // A maioria das linhas de uma prancha está longe
        if l[0].min(l[2]) - alcance > x || l[0].max(l[2]) + alcance < x || l[1].min(l[3]) - alcance > y || l[1].max(l[3]) + alcance < y {
            continue;
        }
        for p in [(l[0], l[1]), (l[2], l[3])] {
            let d = (p.0 - x).hypot(p.1 - y);
            if d < ponta.0 {
                ponta = (d, Some(p));
            }
        }
        let (dx, dy) = (l[2] - l[0], l[3] - l[1]);
        let n = dx * dx + dy * dy;
        if n > 0.0 {
            let k = (((x - l[0]) * dx + (y - l[1]) * dy) / n).clamp(0.0, 1.0);
            let p = (l[0] + dx * k, l[1] + dy * k);
            let d = (p.0 - x).hypot(p.1 - y);
            if d < meio.0 {
                meio = (d, Some(p));
            }
        }
    }
    ponta.1.or(meio.1)
}
