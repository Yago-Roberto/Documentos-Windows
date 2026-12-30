// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
use std::path::PathBuf;

use mupdf::pdf::{Encryption, PdfDocument, PdfRedactOptions, PdfWriteOptions};
use mupdf::{Point, Rect};
use nucleo::Erro;
use nucleo::pdf::{abrir, abrir_com_senha, caminho, desenhar, html_para_pdf};

/// Pasta própria de cada teste, com espaço e acento no nome, como as de quem usa.
fn pasta(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("Documentos ção {nome} {}", std::process::id()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

const HTML: &str = "<html><body><h1>Relatório de sondagem</h1><p>Concreto usinado na fundação.</p>\
    <p>Segredo: 4815162342</p></body></html>";

fn texto(p: &std::path::Path) -> String {
    let d = abrir(p).unwrap();
    (0..d.page_count().unwrap()).map(|i| d.load_page(i).unwrap().text(Default::default()).unwrap()).collect()
}

#[test]
fn abre_e_desenha_em_pasta_com_acento() {
    let f = pasta("desenho").join("Memória de cálculo.pdf");
    html_para_pdf(HTML, &f, false).unwrap();
    assert!(texto(&f).contains("Relatório de sondagem"), "{}", texto(&f));
    let d = abrir(&f).unwrap();
    let img = desenhar(&d, 0, 2.0).unwrap();
    assert_eq!((img.w, img.h), (1190, 1684));
    assert_eq!(img.ponto(2, 2), [255, 255, 255]);
    let escuros = img.rgb.chunks(3).filter(|p| p[0] < 100).count();
    assert!(escuros > 500, "a página saiu em branco: {escuros} pontos escuros");
}

#[test]
fn anota_desfaz_salva_e_reabre() {
    let p = pasta("anotar");
    let (f, g) = (p.join("Origem.pdf"), p.join("Anotação.pdf"));
    html_para_pdf(HTML, &f, false).unwrap();
    let mut d = PdfDocument::open(caminho(&f).unwrap()).unwrap();
    d.enable_journal().unwrap();

    d.begin_operation("Marcar").unwrap();
    let mut pg = d.load_pdf_page(0).unwrap();
    let achados: Vec<_> = pg.search("Concreto usinado", 8).unwrap().iter().cloned().collect();
    assert_eq!(achados.len(), 1);
    pg.add_highlight_annotation(achados).unwrap();
    pg.update().unwrap();
    d.end_operation().unwrap();

    d.begin_operation("Caneta").unwrap();
    pg.add_ink_annotation([[Point::new(100.0, 400.0), Point::new(200.0, 450.0)]]).unwrap();
    pg.update().unwrap();
    d.end_operation().unwrap();
    drop(pg);

    assert!(d.can_undo().unwrap());
    d.undo().unwrap();
    assert!(d.can_redo().unwrap());
    d.save(caminho(&g).unwrap()).unwrap();

    let r = PdfDocument::open(caminho(&g).unwrap()).unwrap();
    assert_eq!(r.load_pdf_page(0).unwrap().annotations().count(), 1, "o traço desfeito não pode ir para o arquivo");
}

#[test]
fn tarja_apaga_o_texto_do_arquivo() {
    let p = pasta("tarja");
    let (f, g) = (p.join("Origem.pdf"), p.join("Tarjado.pdf"));
    html_para_pdf(HTML, &f, false).unwrap();
    let d = PdfDocument::open(caminho(&f).unwrap()).unwrap();
    let mut pg = d.load_pdf_page(0).unwrap();
    let q = pg.search("4815162342", 4).unwrap()[0].clone();
    let area = Rect::new(q.ul.x, q.ul.y, q.lr.x, q.lr.y);
    pg.add_redact_annotation(area).unwrap();
    pg.apply_redactions_with_options(PdfRedactOptions { black_boxes: true, ..PdfRedactOptions::pymupdf_default() }).unwrap();
    drop(pg);
    let mut o = PdfWriteOptions::default();
    o.set_garbage_level(3);
    d.save_with_options(caminho(&g).unwrap(), o).unwrap();

    let t = texto(&g);
    assert!(t.contains("Segredo") && !t.contains("4815162342"), "{t}");
    let r = PdfDocument::open(caminho(&g).unwrap()).unwrap();
    for x in 1..r.xref_len().unwrap() as i32 {
        let s = r.xref_stream(x).unwrap_or_default();
        assert!(!String::from_utf8_lossy(&s).contains("4815162342"), "o texto ficou no objeto {x}");
    }
    let img = desenhar(&abrir(&g).unwrap(), 0, 1.0).unwrap();
    assert_eq!(img.ponto(((area.x0 + area.x1) / 2.0) as usize, ((area.y0 + area.y1) / 2.0) as usize), [0, 0, 0]);
}

#[test]
fn senha_protege_e_abre() {
    let p = pasta("senha");
    let (f, g) = (p.join("Origem.pdf"), p.join("Protegido.pdf"));
    html_para_pdf(HTML, &f, false).unwrap();
    let mut o = PdfWriteOptions::default();
    o.set_encryption(Encryption::Aes256).set_user_password("água, 9").set_owner_password("água, 9");
    PdfDocument::open(caminho(&f).unwrap()).unwrap().save_with_options(caminho(&g).unwrap(), o).unwrap();
    assert_eq!(abrir(&g).err(), Some(Erro::Senha));
    assert_eq!(abrir_com_senha(&g, "errada").err(), Some(Erro::Senha));
    assert_eq!(abrir_com_senha(&g, "água, 9").unwrap().page_count().unwrap(), 1);
}

#[test]
fn arquivo_danificado_vira_erro() {
    let p = pasta("danificado");
    for (nome, dados) in [("Vazio.pdf", &b""[..]), ("Lixo.pdf", b"isto nao e um pdf"), ("Cortado.pdf", b"%PDF-1.7\n1 0 obj\n<<")] {
        let f = p.join(nome);
        std::fs::write(&f, dados).unwrap();
        assert!(matches!(abrir(&f), Err(Erro::NaoAbre(_))), "{nome}");
    }
    assert!(matches!(abrir(&p.join("Não existe.pdf")), Err(Erro::NaoAbre(_))));
}

#[test]
fn tabela_em_html_vira_pdf_sem_sobrepor_celulas() {
    let f = pasta("tabela").join("Tabela.pdf");
    let linhas: String = (1..=60).map(|i| format!("<tr><td>P{i}</td><td>Pilar da garagem {i}</td><td>{},50 kN</td></tr>", i * 10)).collect();
    let html = format!("<html><body><table><tr><th>Peça</th><th>Descrição</th><th>Carga</th></tr>{linhas}</table></body></html>");
    html_para_pdf(&html, &f, true).unwrap();
    let d = abrir(&f).unwrap();
    assert!(d.page_count().unwrap() > 1);
    let b = d.load_page(0).unwrap().bounds().unwrap();
    assert!(b.x1 - b.x0 > b.y1 - b.y0, "a folha deveria estar deitada");
    let t = texto(&f);
    for x in ["Peça", "Descrição", "P60", "Pilar da garagem 60", "600,50 kN"] {
        assert!(t.contains(x), "faltou {x}");
    }
    // Na mesma linha da tabela, cada coluna começa depois de a anterior acabar
    let pg = d.load_page(0).unwrap();
    let onde = |s: &str| pg.search(s, 4).unwrap()[0].clone();
    let (a, b, c) = (onde("P7"), onde("Pilar da garagem 7"), onde("70,50 kN"));
    assert!(a.ur.x < b.ul.x && b.ur.x < c.ul.x, "células sobrepostas");
    assert!((a.ul.y - c.ul.y).abs() < 2.0, "a linha se desmontou");
}
