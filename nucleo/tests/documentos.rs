// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Markdown, HTML, EPUB e DOCX.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use nucleo::conv::modelo::{Alinhar, Bloco, Doc, Lista};
use nucleo::conv::{docx, epub, html, markdown, texto};

const MD: &str = "# Memorial\n\nTexto com **negrito**, *itálico*, ~~riscado~~, `código` e [link](https://exemplo.com/a_b).\n\n\
    - Um\n- Dois\n  - Dentro\n\n1. Primeiro\n2. Segundo\n\n\
    | Item | Peso (kg) |\n|---|---|\n| Aço | 1.234,56 |\n| Cimento | 50 |\n\n> Citação\n\n```\na < b && c\n```\n";

fn sem_imagem(_: &str) -> Option<Vec<u8>> {
    None
}

fn temp(n: &str) -> PathBuf {
    std::env::temp_dir().join(format!("Conversão {} {n}", std::process::id()))
}

fn conferir(d: &Doc, onde: &str) {
    let p: Vec<_> = d.paragrafos().collect();
    let acha = |t: &str| *p.iter().find(|p| p.texto() == t).unwrap_or_else(|| panic!("{onde}: faltou {t}"));
    assert_eq!(acha("Memorial").nivel, 1, "{onde}");
    let t = &p.iter().find(|p| p.texto().starts_with("Texto com")).unwrap().trechos;
    assert!(t.iter().any(|t| t.negrito && t.texto == "negrito"), "{onde}");
    assert!(t.iter().any(|t| t.italico && t.texto == "itálico"), "{onde}");
    assert!(t.iter().any(|t| t.riscado && t.texto == "riscado"), "{onde}");
    assert!(t.iter().any(|t| t.codigo && t.texto == "código"), "{onde}");
    assert_eq!(t.iter().find(|t| t.texto == "link").unwrap().link.as_deref(), Some("https://exemplo.com/a_b"), "{onde}");
    assert_eq!(acha("Um").lista, Some(Lista::Marcador), "{onde}");
    assert_eq!(acha("Dentro").recuo, 1, "{onde}");
    assert_eq!(acha("Segundo").lista, Some(Lista::Numero), "{onde}");
    assert!(acha("Primeiro").inicia_lista && !acha("Segundo").inicia_lista, "{onde}");
    let tabelas: Vec<_> = d.tabelas().map(|t| t.textos()).collect();
    assert_eq!(tabelas, [[["Item", "Peso (kg)"], ["Aço", "1.234,56"], ["Cimento", "50"]]], "{onde}");
    assert!(acha("Citação").citacao, "{onde}");
    assert!(acha("a < b && c").codigo, "{onde}");
}

#[test]
fn markdown_passa_por_todos_os_formatos_sem_perder() {
    let d = markdown::ler(MD, &mut sem_imagem);
    conferir(&d, "md");
    conferir(&html::ler(&html::gravar(&d), &mut sem_imagem), "html");
    conferir(&markdown::ler(&markdown::gravar(&d), &mut sem_imagem), "md de novo");
    let f = temp("livro.epub");
    epub::gravar(&d, &f).unwrap();
    conferir(&epub::ler(&f).unwrap(), "epub");
    let t = texto::gravar(&d);
    assert!(t.contains("• Um\n• Dois\n  • Dentro\n1. Primeiro\n2. Segundo\n") && t.contains("Aço\t1.234,56\n"), "{t}");
}

/// Partes XML de um pacote, já conferidas como XML válido.
fn partes(f: &Path) -> std::collections::BTreeMap<String, String> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(f).unwrap()).unwrap();
    let nomes: Vec<String> = z.file_names().map(|n| n.unwrap().into_owned()).collect();
    let mut r = std::collections::BTreeMap::new();
    for n in nomes.iter().filter(|n| !n.ends_with(".png") && !n.ends_with(".css") && *n != "mimetype") {
        let mut s = String::new();
        z.by_name(n).unwrap().read_to_string(&mut s).unwrap();
        let o = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
        roxmltree::Document::parse_with_options(&s, o).unwrap_or_else(|e| panic!("{n}: {e}"));
        r.insert(n.clone(), s);
    }
    r
}

fn png() -> Vec<u8> {
    let mut b = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(200, 100, image::Rgb([10, 20, 200])).write_to(&mut b, image::ImageFormat::Png).unwrap();
    b.into_inner()
}

#[test]
fn docx_tem_estilos_listas_links_e_figuras() {
    let mut d = markdown::ler(&format!("{MD}\n![foto](foto.png)\n\nLinha com \u{1}controle\n\n1. Outra lista\n"), &mut |n| {
        assert_eq!(n, "foto.png");
        Some(png())
    });
    d.titulo = "Memorial & <anexo>".into();
    let f = temp("Memorial.docx");
    docx::gravar(&d, &f).unwrap();
    let p = partes(&f);
    let doc = &p["word/document.xml"];
    for x in [
        "<w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:t xml:space=\"preserve\">Memorial</w:t>",
        "<w:b/></w:rPr><w:t xml:space=\"preserve\">negrito</w:t>",
        "<w:strike/></w:rPr><w:t xml:space=\"preserve\">riscado</w:t>",
        "<w:hyperlink r:id=\"lnk1\">",
        "<w:ilvl w:val=\"1\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr><w:r><w:t xml:space=\"preserve\">Dentro",
        "<w:numId w:val=\"2\"/></w:numPr></w:pPr><w:r><w:t xml:space=\"preserve\">Segundo",
        "<w:numId w:val=\"3\"/></w:numPr></w:pPr><w:r><w:t xml:space=\"preserve\">Outra lista",
        "<w:tblHeader/>",
        "a &lt; b &amp;&amp; c",
        "r:embed=\"img1\"",
        "Linha com controle",
    ] {
        assert!(doc.contains(x), "faltou {x}\n{doc}");
    }
    assert!(p["word/_rels/document.xml.rels"].contains("Target=\"https://exemplo.com/a_b\""));
    assert!(p["word/numbering.xml"].contains("w:numId=\"3\""));
    assert!(p["docProps/core.xml"].contains("Memorial &amp; &lt;anexo&gt;"));
    assert!(zip::ZipArchive::new(std::fs::File::open(&f).unwrap()).unwrap().file_names().any(|n| n.unwrap() == "word/media/img1.png"));
}

#[test]
fn html_com_entidades_e_script() {
    let d = html::ler(
        "<p>Fun&ccedil;&atilde;o &lt;b&gt; &#8364; &amp;amp;</p><script>var a = '<p>não</p>';</script><p style='text-align:center'>Meio</p>",
        &mut sem_imagem,
    );
    let p: Vec<_> = d.paragrafos().collect();
    assert_eq!(p[0].texto(), "Função <b> € &amp;");
    assert_eq!(p[1].alinhar, Alinhar::Centro);
    assert_eq!(d.blocos.len(), 2);
}

#[test]
fn html_guarda_figura_embutida_e_tabela_dentro_de_tabela() {
    let d = markdown::ler("![x](x.png)", &mut |_| Some(png()));
    let volta = html::ler(&html::gravar(&d), &mut sem_imagem);
    assert_eq!(volta.blocos, d.blocos);
    let Bloco::Figura(f) = &d.blocos[0] else { panic!() };
    assert_eq!((f.largura, f.altura, f.ext), (150.0, 75.0, "png"));
    let t = html::ler("<table><tr><td>a<table><tr><td>b</td><td>c</td></tr></table>d</td><td colspan=2>e</td></tr><tr><td>f</td></tr></table>fim", &mut sem_imagem);
    assert_eq!(t.tabelas().next().unwrap().textos(), [["a\nb c \nd", "e", ""], ["f", "", ""]]);
    assert_eq!(t.paragrafos().last().unwrap().texto(), "fim");
}

#[test]
fn entrada_ruim_nao_derruba() {
    let fundo = 20_000;
    let casos = [
        ">".repeat(fundo), "[".repeat(2000), "*a".repeat(2000), "<div>".repeat(fundo), "<table><tr><td>".repeat(2000), "<b".into(), "<".into(),
        "&#xFFFFFFFF; &#0; &;".into(), "é<p title='é>é'>ç</p".into(), "|a|\n|-|\n\n---".into(), "```".into(), "`😀``".into(), "\\".into(), String::new(),
        "[é](ç) ![ã](õ) <br> __é__ ~~~~ ***".into(), "<img src='data:image/png;base64,@@@' alt='é'>".into(),
    ];
    for c in &casos {
        for d in [markdown::ler(c, &mut sem_imagem), html::ler(c, &mut sem_imagem), texto::ler(c)] {
            html::gravar(&d);
            markdown::gravar(&d);
            texto::gravar(&d);
        }
    }
    assert_eq!(texto::gravar(&markdown::ler("5 * 3 * 2 e snake_case_x", &mut sem_imagem)), "5 * 3 * 2 e snake_case_x\n");
}

#[test]
fn epub_estragado_da_mensagem() {
    let f = temp("Ruim.epub");
    std::fs::write(&f, "isto não é um livro").unwrap();
    assert_eq!(epub::ler(&f).unwrap_err().to_string(), "O arquivo está danificado.");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&f).unwrap());
    z.start_file("a.txt", zip::write::SimpleFileOptions::default()).unwrap();
    z.write_all(b"x").unwrap();
    z.finish().unwrap();
    assert_eq!(epub::ler(&f).unwrap_err().to_string(), "Este EPUB está incompleto.");
}

#[test]
fn epub_separa_capitulos_e_leva_figuras() {
    let d = markdown::ler("# Livro\n\n## Um\n\ntexto\n\n![x](x.png)\n\n## Dois & três\n\nmais", &mut |_| Some(png()));
    let f = temp("caps.epub");
    epub::gravar(&d, &f).unwrap();
    let p = partes(&f);
    assert!(p["OEBPS/nav.xhtml"].contains("<li><a href=\"c2.xhtml\">Dois &amp; três</a></li>"), "{}", p["OEBPS/nav.xhtml"]);
    assert!(!p.contains_key("OEBPS/c3.xhtml"));
    let v = epub::ler(&f).unwrap();
    assert_eq!(v.titulo, "Livro");
    assert_eq!(v.blocos.iter().filter(|b| matches!(b, Bloco::Figura(_))).count(), 1);
    // O leitor do MuPDF também precisa abrir
    assert!(nucleo::pdf::abrir(&f).unwrap().page_count().unwrap() >= 2);
}
