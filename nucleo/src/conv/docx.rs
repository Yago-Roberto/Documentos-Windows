// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Grava um DOCX com estilos de verdade: títulos, listas e tabelas que a pessoa consegue editar no Word.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use zip::ZipWriter;

use super::dados::{CAB, por};
use super::modelo::{Alinhar, Bloco, Doc, Figura, Lista, Paragrafo, Tabela, Trecho, xml};
use crate::Erro;

const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const TIPO: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
/// 2 cm, em vigésimos de ponto.
const MARGEM: i32 = 1134;

struct Escritor<'a> {
    corpo: String,
    links: Vec<&'a str>,
    figuras: Vec<&'a Figura>,
    listas: usize,
    /// Espaço entre as margens, em vigésimos de ponto.
    util: i32,
    altura: f32,
}

pub fn gravar(d: &Doc, destino: &Path) -> Result<(), Erro> {
    let (pw, ph) = ((d.largura * 20.0) as i32, (d.altura * 20.0) as i32);
    let mut e = Escritor {
        corpo: String::new(),
        links: Vec::new(),
        figuras: Vec::new(),
        listas: 0,
        util: (pw - 2 * MARGEM).max(1000),
        altura: (d.altura - 120.0).max(50.0),
    };
    for b in &d.blocos {
        match b {
            Bloco::Paragrafo(p) => e.paragrafo(p),
            Bloco::Tabela(t) => e.tabela(t),
            Bloco::Figura(f) => e.figura(f),
            Bloco::QuebraPagina => {
                e.corpo.push_str("<w:p><w:pPr><w:spacing w:after=\"0\"/></w:pPr><w:r><w:br w:type=\"page\"/></w:r></w:p>")
            }
            Bloco::Regua => e.corpo.push_str(
                "<w:p><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"B5B9C0\"/></w:pBdr></w:pPr></w:p>",
            ),
        }
    }
    let deitada = if pw > ph { " w:orient=\"landscape\"" } else { "" };
    let secao = format!("<w:sectPr><w:pgSz w:w=\"{pw}\" w:h=\"{ph}\"{deitada}/><w:pgMar w:top=\"{MARGEM}\" w:right=\"{MARGEM}\" w:bottom=\"{MARGEM}\" w:left=\"{MARGEM}\" w:header=\"567\" w:footer=\"567\" w:gutter=\"0\"/></w:sectPr>");

    let mut z = ZipWriter::new(BufWriter::new(File::create(destino)?));
    por(&mut z, "[Content_Types].xml", format!("{CAB}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpg\" ContentType=\"image/jpeg\"/><Default Extension=\"gif\" ContentType=\"image/gif\"/><Override PartName=\"/word/document.xml\" ContentType=\"{TIPO}.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"{TIPO}.styles+xml\"/><Override PartName=\"/word/numbering.xml\" ContentType=\"{TIPO}.numbering+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/></Types>"))?;
    por(&mut z, "_rels/.rels", format!("{CAB}<Relationships xmlns=\"{RELS}\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>"))?;
    por(&mut z, "docProps/core.xml", format!("{CAB}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title></cp:coreProperties>", xml(&d.titulo)))?;
    por(&mut z, "word/document.xml", format!("{CAB}<w:document {W}><w:body>{}{secao}</w:body></w:document>", e.corpo))?;
    por(&mut z, "word/styles.xml", estilos())?;
    por(&mut z, "word/numbering.xml", numeracao(e.listas))?;
    let links: String = e.links.iter().enumerate()
        .map(|(i, l)| format!("<Relationship Id=\"lnk{}\" Type=\"{REL}/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>", i + 1, xml(&l.replace(' ', "%20"))))
        .collect();
    let imagens: String = e.figuras.iter().enumerate()
        .map(|(i, f)| format!("<Relationship Id=\"img{0}\" Type=\"{REL}/image\" Target=\"media/img{0}.{1}\"/>", i + 1, f.ext))
        .collect();
    por(&mut z, "word/_rels/document.xml.rels", format!("{CAB}<Relationships xmlns=\"{RELS}\"><Relationship Id=\"est\" Type=\"{REL}/styles\" Target=\"styles.xml\"/><Relationship Id=\"num\" Type=\"{REL}/numbering\" Target=\"numbering.xml\"/>{links}{imagens}</Relationships>"))?;
    for (i, f) in e.figuras.iter().enumerate() {
        por(&mut z, &format!("word/media/img{}.{}", i + 1, f.ext), &f.bytes)?;
    }
    z.finish()?.flush()?;
    Ok(())
}

fn aparencia(t: &Trecho, em_titulo: bool, negrito: bool) -> String {
    let mut s = String::new();
    if t.codigo {
        s.push_str("<w:rFonts w:ascii=\"Courier New\" w:hAnsi=\"Courier New\" w:cs=\"Courier New\"/>");
    }
    if t.negrito || negrito {
        s.push_str("<w:b/>");
    }
    if t.italico {
        s.push_str("<w:i/>");
    }
    if t.riscado {
        s.push_str("<w:strike/>");
    }
    match t.cor {
        _ if t.link.is_some() => s.push_str("<w:color w:val=\"0563C1\"/>"),
        Some(c) => s.push_str(&format!("<w:color w:val=\"{:06X}\"/>", c & 0xFFFFFF)),
        None => {}
    }
    if let Some(n) = t.tamanho.filter(|_| !em_titulo) {
        let n = ((n * 2.0) as i32).clamp(8, 400);
        s.push_str(&format!("<w:sz w:val=\"{n}\"/><w:szCs w:val=\"{n}\"/>"));
    }
    if t.sublinhado || t.link.is_some() {
        s.push_str("<w:u w:val=\"single\"/>");
    }
    if s.is_empty() { s } else { format!("<w:rPr>{s}</w:rPr>") }
}

impl<'a> Escritor<'a> {
    fn texto(&mut self, t: &'a Trecho, em_titulo: bool, negrito: bool) {
        if let Some(l) = &t.link {
            let id = self.links.iter().position(|x| x == l).unwrap_or_else(|| {
                self.links.push(l);
                self.links.len() - 1
            });
            self.corpo.push_str(&format!("<w:hyperlink r:id=\"lnk{}\">", id + 1));
        }
        self.corpo.push_str("<w:r>");
        self.corpo.push_str(&aparencia(t, em_titulo, negrito));
        for (i, l) in t.texto.split('\n').enumerate() {
            if i > 0 {
                self.corpo.push_str("<w:br/>");
            }
            for (j, p) in l.split('\t').enumerate() {
                if j > 0 {
                    self.corpo.push_str("<w:tab/>");
                }
                if !p.is_empty() {
                    self.corpo.push_str(&format!("<w:t xml:space=\"preserve\">{}</w:t>", xml(p)));
                }
            }
        }
        self.corpo.push_str("</w:r>");
        if t.link.is_some() {
            self.corpo.push_str("</w:hyperlink>");
        }
    }

    fn paragrafo(&mut self, p: &'a Paragrafo) {
        if p.lista == Some(Lista::Numero) && (p.inicia_lista || self.listas == 0) {
            self.listas += 1;
        }
        let mut pr = String::new();
        if p.nivel > 0 {
            pr.push_str(&format!("<w:pStyle w:val=\"Heading{}\"/>", p.nivel.min(6)));
        } else if p.codigo {
            pr.push_str("<w:pStyle w:val=\"Codigo\"/>");
        } else if p.citacao {
            pr.push_str("<w:pStyle w:val=\"Citacao\"/>");
        } else if p.lista.is_some() {
            pr.push_str("<w:pStyle w:val=\"ItemLista\"/>");
        }
        if let Some(l) = p.lista.filter(|_| p.nivel == 0) {
            let id = if l == Lista::Marcador { 1 } else { self.listas + 1 };
            pr.push_str(&format!("<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{id}\"/></w:numPr>", p.recuo.min(5)));
        }
        match p.alinhar {
            Alinhar::Centro => pr.push_str("<w:jc w:val=\"center\"/>"),
            Alinhar::Direita => pr.push_str("<w:jc w:val=\"right\"/>"),
            Alinhar::Esquerda => {}
        }
        self.corpo.push_str("<w:p>");
        if !pr.is_empty() {
            self.corpo.push_str(&format!("<w:pPr>{pr}</w:pPr>"));
        }
        for t in &p.trechos {
            self.texto(t, p.nivel > 0, false);
        }
        self.corpo.push_str("</w:p>");
    }

    fn tabela(&mut self, t: &'a Tabela) {
        let n = t.colunas();
        if n == 0 {
            return;
        }
        // Colunas com mais texto ficam mais largas, dentro de um limite
        let peso = |c: usize| {
            let letras = |l: &Vec<Vec<Trecho>>| l.get(c).map_or(0, |x| x.iter().map(|t| t.texto.chars().count()).sum());
            t.linhas.iter().map(letras).max().unwrap_or(0usize).clamp(4, 40) as f32
        };
        let pesos: Vec<f32> = (0..n).map(peso).collect();
        let soma: f32 = pesos.iter().sum();
        let larg: Vec<i32> = pesos.iter().map(|p| (self.util as f32 * p / soma) as i32).collect();
        self.corpo.push_str(&format!("<w:tbl><w:tblPr><w:tblStyle w:val=\"Grade\"/><w:tblW w:w=\"{}\" w:type=\"dxa\"/><w:tblLayout w:type=\"fixed\"/></w:tblPr><w:tblGrid>", larg.iter().sum::<i32>()));
        for l in &larg {
            self.corpo.push_str(&format!("<w:gridCol w:w=\"{l}\"/>"));
        }
        self.corpo.push_str("</w:tblGrid>");
        for (i, l) in t.linhas.iter().enumerate() {
            let cab = t.cabecalho && i == 0;
            self.corpo.push_str("<w:tr>");
            if cab {
                self.corpo.push_str("<w:trPr><w:tblHeader/></w:trPr>");
            }
            for (c, w) in larg.iter().enumerate() {
                self.corpo.push_str(&format!("<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/>"));
                if cab {
                    self.corpo.push_str("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"EDEFF3\"/>");
                }
                self.corpo.push_str("</w:tcPr><w:p><w:pPr><w:spacing w:before=\"40\" w:after=\"40\"/></w:pPr>");
                for x in l.get(c).into_iter().flatten() {
                    self.texto(x, false, cab);
                }
                self.corpo.push_str("</w:p></w:tc>");
            }
            self.corpo.push_str("</w:tr>");
        }
        self.corpo.push_str("</w:tbl><w:p><w:pPr><w:spacing w:after=\"0\"/></w:pPr></w:p>");
    }

    fn figura(&mut self, f: &'a Figura) {
        self.figuras.push(f);
        let n = self.figuras.len();
        let k = (self.util as f32 / 20.0 / f.largura).min(self.altura / f.altura).min(1.0);
        let (cx, cy) = ((f.largura * k * 12700.0) as i64, (f.altura * k * 12700.0) as i64);
        self.corpo.push_str(&format!("<w:p><w:r><w:drawing><wp:inline xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{n}\" name=\"Imagem {n}\"/><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"Imagem {n}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"img{n}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"));
    }
}

fn estilos() -> String {
    let mut s = format!("{CAB}<w:styles {W}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:cs=\"Calibri\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/><w:lang w:val=\"pt-BR\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"120\" w:line=\"264\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style>");
    for (i, t) in [36, 28, 25, 23, 22, 22].iter().enumerate() {
        s.push_str(&format!("<w:style w:type=\"paragraph\" w:styleId=\"Heading{0}\"><w:name w:val=\"heading {0}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"{1}\" w:after=\"80\"/><w:outlineLvl w:val=\"{i}\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"{t}\"/><w:szCs w:val=\"{t}\"/></w:rPr></w:style>", i + 1, if i == 0 { 320 } else { 240 }));
    }
    s.push_str("<w:style w:type=\"paragraph\" w:styleId=\"ItemLista\"><w:name w:val=\"List Paragraph\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"60\"/></w:pPr></w:style>");
    s.push_str("<w:style w:type=\"paragraph\" w:styleId=\"Citacao\"><w:name w:val=\"Quote\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:pBdr><w:left w:val=\"single\" w:sz=\"18\" w:space=\"10\" w:color=\"C3C8D0\"/></w:pBdr><w:ind w:left=\"360\"/></w:pPr><w:rPr><w:color w:val=\"555B66\"/></w:rPr></w:style>");
    s.push_str("<w:style w:type=\"paragraph\" w:styleId=\"Codigo\"><w:name w:val=\"HTML Preformatted\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F3F4F6\"/><w:spacing w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:rPr><w:sz w:val=\"18\"/></w:rPr></w:style>");
    s.push_str("<w:style w:type=\"table\" w:styleId=\"Grade\"><w:name w:val=\"Table Grid\"/><w:tblPr><w:tblBorders>");
    for l in ["top", "left", "bottom", "right", "insideH", "insideV"] {
        s.push_str(&format!("<w:{l} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"B5B9C0\"/>"));
    }
    s.push_str("</w:tblBorders><w:tblCellMar><w:left w:w=\"90\" w:type=\"dxa\"/><w:right w:w=\"90\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr></w:style></w:styles>");
    s
}

/// A lista 1 é a de marcadores; cada lista numerada ganha a sua, para a contagem recomeçar.
fn numeracao(n: usize) -> String {
    let mut s = format!("{CAB}<w:numbering {W}>");
    for a in 0..2 {
        s.push_str(&format!("<w:abstractNum w:abstractNumId=\"{a}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>"));
        for l in 0..6 {
            let (tipo, marca) = if a == 0 {
                ("bullet", ["•", "◦", "▪"][l % 3].to_owned())
            } else {
                (["decimal", "lowerLetter", "lowerRoman"][l % 3], format!("%{}.", l + 1))
            };
            s.push_str(&format!("<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{tipo}\"/><w:lvlText w:val=\"{marca}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"320\"/></w:pPr></w:lvl>", (l + 1) * 420));
        }
        s.push_str("</w:abstractNum>");
    }
    s.push_str("<w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>");
    for k in 2..n + 2 {
        s.push_str(&format!("<w:num w:numId=\"{k}\"><w:abstractNumId w:val=\"1\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"1\"/></w:lvlOverride></w:num>"));
    }
    s.push_str("</w:numbering>");
    s
}
