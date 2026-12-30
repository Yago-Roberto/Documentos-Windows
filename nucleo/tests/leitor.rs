// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
mod comum;

use mupdf::Rect;
use nucleo::Erro;
use nucleo::assinatura::{de_tracos, preparar};
use nucleo::editor::Editor;
use nucleo::ferramentas::por_senha;
use nucleo::leitor::{Aberto, Destino, Tipo, abrir, links, lista, recorte, tipo};
use nucleo::pdf::{desenhar, texto};

use comum::*;

#[test]
fn cada_arquivo_vai_para_o_leitor_certo() {
    for (n, t) in [
        ("a.pdf", Tipo::Paginas),
        ("a.EPUB", Tipo::Paginas),
        ("a.heic", Tipo::Paginas),
        ("a.md", Tipo::Paginas),
        ("a.csv", Tipo::Paginas),
        ("a.txt", Tipo::Texto),
        ("a.json", Tipo::Texto),
        ("a.py", Tipo::Texto),
        ("a.docx", Tipo::Externo),
        ("a.DWG", Tipo::Externo),
    ] {
        assert_eq!(tipo(n, b"x"), t, "{n}");
    }
    assert_eq!(tipo("sem extensao", b"\n%PDF-1.7"), Tipo::Paginas);
    assert_eq!(tipo("LEIAME", b"oi"), Tipo::Texto);
    assert_eq!(tipo("a.exe", b"MZ\0\0"), Tipo::Desconhecido);
    assert_eq!(tipo("a.exe", b""), Tipo::Desconhecido);
}

#[test]
fn abre_cada_formato_sem_prender_o_arquivo() {
    let p = pasta("leitor");
    std::fs::write(p.join("n.md"), "# Obra\n\nAção já.\n").unwrap();
    std::fs::write(p.join("t.csv"), "a;b\n1;2\n").unwrap();
    std::fs::write(p.join("i.png"), png(60, 40, |_, _| [200, 0, 0, 255])).unwrap();
    std::fs::write(p.join("s.svg"), "<svg xmlns='http://www.w3.org/2000/svg' width='90' height='60'><rect width='9' height='9'/></svg>").unwrap();
    pdf(p.join("d.pdf"), 2, "Um");
    for (n, pdf, t) in [("n.md", false, "Ação já."), ("t.csv", false, "1"), ("i.png", false, ""), ("s.svg", false, ""), ("d.pdf", true, "SP-02")] {
        let f = p.join(n);
        let d = abrir(&f, "").unwrap_or_else(|e| panic!("{n}: {e}"));
        assert_eq!(matches!(d, Aberto::Pdf(_)), pdf, "{n}");
        assert!(texto(&d).unwrap().contains(t), "{n}");
        std::fs::rename(&f, p.join("outro")).unwrap_or_else(|e| panic!("{n} ficou preso: {e}"));
        std::fs::remove_file(p.join("outro")).unwrap();
        assert!(desenhar(&d, 0, 1.0).unwrap().w > 10);
    }
}

#[test]
fn senha_errada_e_certa() {
    let p = pasta("leitor senha");
    let f = por_senha(&pdf(p.join("a.pdf"), 1, "X"), "certa", &p.join("b.pdf")).unwrap();
    assert_eq!(abrir(&f, "").err(), Some(Erro::Senha));
    assert_eq!(abrir(&f, "errada").err(), Some(Erro::Senha));
    assert!(abrir(&f, "certa").is_ok());
}

#[test]
fn recorte_e_igual_ao_pedaco_da_pagina() {
    let p = pasta("recorte");
    let d = abrir(&pdf(p.join("a.pdf"), 1, "Recorte"), "").unwrap();
    let toda = desenhar(&d, 0, 2.0).unwrap();
    let r = recorte(&lista(&d, 0).unwrap(), 2.0, [60, 40, 300, 200]).unwrap();
    assert_eq!((r.w, r.h), (300, 200));
    let diferentes = (0..200).flat_map(|y| (0..300).map(move |x| (x, y))).filter(|(x, y)| r.ponto(*x, *y)[0].abs_diff(toda.ponto(x + 60, y + 40)[0]) > 40).count();
    assert!(diferentes < 60, "{diferentes} pontos diferentes");
    assert!(r.rgb.iter().any(|c| *c < 60), "o pedaço precisa ter texto");
}

#[test]
fn links_dizem_para_onde_vao() {
    let p = pasta("links");
    let d = abrir(&formulario(p.join("a.pdf")), "").unwrap();
    let l: Vec<Destino> = links(&d, 0).unwrap().into_iter().map(|x| x.1).collect();
    assert!(l.contains(&Destino::Pagina(1)) && l.contains(&Destino::Fora("https://exemplo.org/a".into())), "{l:?}");
}

#[test]
fn tarjado_gera_outro_arquivo_e_o_aberto_nao_muda() {
    let p = pasta("tarjado");
    let f = pdf(p.join("a.pdf"), 1, "SEGREDO");
    let antes = std::fs::read(&f).unwrap();
    let mut e = Editor::abrir(&f, "").unwrap();
    e.tinta(0, &[vec![(100.0, 400.0), (200.0, 420.0)]], [0.0; 3], 2.0, 1.0).unwrap();
    let s = e.tarjado(&[(0, Rect::new(0.0, 0.0, 595.0, 120.0))], &p.join("a - tarjado.pdf")).unwrap();
    assert!(!texto_de(&s).contains("SEGREDO") && !tudo(&s).contains("SEGREDO"));
    assert_eq!(abrir_pdf(&s).load_pdf_page(0).unwrap().annotations().count(), 1, "o que foi desenhado vai junto");
    assert!(texto(&e).unwrap().contains("SEGREDO") && !e.tem_tarja());
    assert_eq!(std::fs::read(&f).unwrap(), antes);
    e.salvar().unwrap();
}

#[test]
fn campos_e_anotacoes_tem_lugar() {
    let p = pasta("lugares");
    let mut e = Editor::abrir(&formulario(p.join("a.pdf")), "").unwrap();
    assert!(e.campos(0).unwrap().iter().any(|r| (r.x0 - 50.0).abs() < 1.0 && (r.width() - 200.0).abs() < 1.0));
    e.tinta(1, &[vec![(100.0, 100.0), (200.0, 150.0)]], [0.0; 3], 2.0, 1.0).unwrap();
    let i = e.anotacao_em(1, 150.0, 125.0).unwrap().unwrap();
    let r = e.caixa_da_anotacao(1, i).unwrap().unwrap();
    assert!(r.x0 < 101.0 && r.x1 > 199.0);
}

#[test]
fn assinatura_desenhada_vira_imagem_recortada() {
    let i = de_tracos(&[vec![(100.0, 50.0), (200.0, 80.0)], vec![(150.0, 40.0)]], 400, 200, 4.0, [10, 20, 60]);
    assert!(i.get_pixel(150, 65)[3] > 200 && i.get_pixel(150, 40)[3] > 200 && i.get_pixel(10, 10)[3] == 0);
    let r = preparar(&i, false).unwrap();
    assert!(r.width() < 130 && r.height() < 70, "{} x {}", r.width(), r.height());
    assert!(preparar(&de_tracos(&[], 40, 20, 4.0, [0; 3]), false).is_none());
}
