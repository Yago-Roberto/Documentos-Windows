// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O que mudou entre duas versões.
mod comum;

use std::path::Path;

use comum::*;
use nucleo::Erro;
use nucleo::comentarios::Forma;
use nucleo::comparar::*;
use nucleo::editor::Editor;
use nucleo::folhas::{Canto, Formato, Numeracao};
use nucleo::pdf::{abrir, html_para_pdf};

fn ver(a: &Path, b: &Path) -> Vec<Diferenca> {
    comparar(&abrir(a).unwrap(), &abrir(b).unwrap(), &mut |_, _| true).unwrap()
}

fn html(p: &Path, corpo: &str) {
    html_para_pdf(&format!("<html><body>{corpo}</body></html>"), p, false).unwrap();
}

fn resumo(l: &[Diferenca]) -> Vec<(Mudou, &str, &str)> {
    l.iter().map(|d| (d.tipo, d.antes.as_str(), d.agora.as_str())).collect()
}

#[test]
fn texto_palavra_por_palavra() {
    let p = pasta("comparar");
    let (a, b) = (p.join("a.pdf"), p.join("b.pdf"));
    html(&a, "<h1>Contrato</h1><p>A locação vale por trinta meses, contados da entrega.</p><p>A multa é de dez por cento do valor.</p><p>O foro é o de Santos.</p>");
    html(
        &b,
        "<h1>Contrato</h1><p>A locação vale por trinta e seis meses, contados da entrega.</p><p>A multa é de cinco por cento do valor.</p>\
         <p>O locador entrega o imóvel pintado.</p><p>O foro é o Santos.</p>",
    );
    let l = ver(&a, &b);
    assert_eq!(
        resumo(&l),
        [
            (Mudou::Acrescentado, "", "e seis"),
            (Mudou::Trocado, "dez", "cinco"),
            (Mudou::Acrescentado, "", "O locador entrega o imóvel pintado."),
            (Mudou::Removido, "de", ""),
        ]
    );
    // Cada uma sabe onde está na versão nova; a removida é um risco sem largura
    assert!(l.iter().all(|d| d.pagina == 0 && d.faixas.len() == 1));
    let f = l[3].faixas[0].1;
    assert!(f[0] == f[2] && f[5] > f[1]);
    assert!(l[1].faixas[0].1[2] - l[1].faixas[0].1[0] > 20.0);
    assert!(ver(&a, &a).is_empty());
    assert_eq!(comparar(&abrir(&a).unwrap(), &abrir(&b).unwrap(), &mut |_, _| false).unwrap_err(), Erro::Cancelado);
}

#[test]
fn paginas_que_correm_nao_viram_mudanca() {
    let p = pasta("comparar-paginas");
    let (a, b) = (p.join("a.pdf"), p.join("b.pdf"));
    // Texto repetitivo, de muitas páginas, com um parágrafo a mais no começo
    let linhas = |n: usize| (0..n).map(|i| format!("<p>Item {i}: tubo de {} mm, com conexões e abraçadeiras, conforme o projeto.</p>", i * 7 % 13 * 10)).collect::<String>();
    html(&a, &linhas(400));
    html(&b, &format!("<p>Esta versão substitui a anterior.</p>{}", linhas(400).replace("Item 300: tubo", "Item 300: cano")));
    assert!(paginas(&a) > 5);
    let l = ver(&a, &b);
    assert_eq!(resumo(&l), [(Mudou::Acrescentado, "", "Esta versão substitui a anterior."), (Mudou::Trocado, "tubo", "cano")]);
    assert!(l[1].pagina > 3);
}

#[test]
fn desenhos_e_tamanho() {
    let p = pasta("comparar-desenho");
    let a = pdf(p.join("a.pdf"), 3, "Planta");
    let b = p.join("b.pdf");
    std::fs::copy(&a, &b).unwrap();
    let mut e = Editor::abrir(&b, "").unwrap();
    e.forma(1, Forma::Retangulo, (200.0, 400.0), (300.0, 460.0), [0.0; 3], 2.0).unwrap();
    e.cortar(&[2], [0.0, 0.0, 0.0, 20.0]).unwrap();
    e.salvar().unwrap();
    drop(e);
    let l = ver(&a, &b);
    assert_eq!(l.iter().map(|d| (d.tipo, d.pagina)).collect::<Vec<_>>(), [(Mudou::Desenho, 1), (Mudou::Tamanho, 2)]);
    let f = l[0].faixas[0].1;
    assert!((f[0] - 200.0).abs() < 10.0 && (f[1] - 400.0).abs() < 10.0 && (f[6] - 300.0).abs() < 10.0 && (f[7] - 460.0).abs() < 10.0, "{f:?}");
}

#[test]
fn desenho_na_pagina_em_que_o_texto_correu() {
    let p = pasta("comparar-correu");
    let tabela = "<table border=\"1\"><tr><td>Tubo</td><td>32 mm</td></tr><tr><td>Curva</td><td>40 mm</td></tr></table>";
    let (a, b) = (p.join("a.pdf"), p.join("b.pdf"));
    html(&a, &format!("<p>Resumo da obra.</p><p>Lista de materiais:</p>{tabela}<p>Fim da lista.</p>"));
    html(&b, &format!("<p>Resumo da obra.</p><p>Revisado em maio.</p><p>Lista de materiais:</p>{tabela}<p>Fim da lista.</p>"));
    // A tabela desceu com o texto, e as linhas dela não são novidade
    assert_eq!(resumo(&ver(&a, &b)), [(Mudou::Acrescentado, "", "Revisado em maio.")]);
    let desenhar = |f: &Path| {
        let mut e = Editor::abrir(f, "").unwrap();
        e.forma(0, Forma::Elipse, (300.0, 500.0), (420.0, 580.0), [0.1, 0.3, 0.8], 2.0).unwrap();
        e.salvar().unwrap();
    };
    desenhar(&b);
    let l = ver(&a, &b);
    assert_eq!(l.iter().map(|d| d.tipo).collect::<Vec<_>>(), [Mudou::Acrescentado, Mudou::Desenho]);
    let f = l[1].faixas[0].1;
    assert!((f[0] - 300.0).abs() < 12.0 && (f[1] - 500.0).abs() < 12.0 && (f[7] - 580.0).abs() < 12.0, "{f:?}");
    // Um desenho igual nas duas não aparece, e um que saiu aparece
    desenhar(&a);
    assert_eq!(ver(&a, &b).len(), 1);
    assert_eq!(ver(&b, &p.join("a.pdf")).len(), 1);
    html(&p.join("c.pdf"), "<p>Resumo da obra.</p><p>Outra linha aqui.</p><p>Lista de materiais:</p><p>Fim da lista.</p>");
    assert!(ver(&a, &p.join("c.pdf")).iter().any(|d| d.tipo == Mudou::Desenho));
}

#[test]
fn numero_de_pagina_que_se_repete_conta_uma_vez() {
    let p = pasta("comparar-cabecalho");
    let a = pdf(p.join("a.pdf"), 5, "Laudo");
    let numerado = |nome: &str, formato: Formato| {
        let f = p.join(nome);
        std::fs::copy(&a, &f).unwrap();
        let mut e = Editor::abrir(&f, "").unwrap();
        e.numerar(&[0, 1, 2, 3, 4], &Numeracao { canto: Canto { em_cima: false, lado: 1 }, formato, comeco: 1 }).unwrap();
        e.salvar().unwrap();
        f
    };
    let (b, c) = (numerado("b.pdf", Formato::So), numerado("c.pdf", Formato::Pagina));
    let l = ver(&a, &b);
    assert_eq!(resumo(&l), [(Mudou::Acrescentado, "", "1")]);
    let l = ver(&b, &c);
    assert_eq!(resumo(&l), [(Mudou::Trocado, "1", "Página 1 de 5")]);
    let l = ver(&c, &a);
    assert_eq!(resumo(&l), [(Mudou::Removido, "Página 1 de 5", "")]);
}
