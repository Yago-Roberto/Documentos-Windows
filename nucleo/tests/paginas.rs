// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Letras soltas de um PDF viram um documento editável.

use nucleo::conv::modelo::{Bloco, Doc, Lista};
use nucleo::conv::paginas::{FiguraPag, Letra, LinhaPag, PaginaLida, montar};
use nucleo::conv::texto;

fn linha_de(t: &str, x: f32, y: f32, tamanho: f32, negrito: bool) -> LinhaPag {
    let w = tamanho * 0.5;
    let letra = |(i, c): (usize, char)| Letra {
        c,
        x0: x + i as f32 * w,
        y0: y,
        x1: x + (i + 1) as f32 * w,
        y1: y + tamanho * 1.2,
        tamanho,
        negrito,
        italico: false,
        mono: false,
        cor: 0,
        link: None,
    };
    LinhaPag::nova(t.chars().enumerate().map(letra).collect()).unwrap()
}

fn linha(t: &str, x: f32, y: f32) -> LinhaPag {
    linha_de(t, x, y, 11.0, false)
}

fn pagina(linhas: Vec<LinhaPag>) -> PaginaLida {
    PaginaLida { largura: 595.0, altura: 842.0, linhas, ..Default::default() }
}

fn textos(d: &Doc) -> Vec<String> {
    d.paragrafos().map(|p| p.texto()).collect()
}

#[test]
fn pdf_vira_titulo_paragrafo_lista_e_tabela() {
    let forte = |t: &str, x: f32| linha_de(t, x, 220.0, 11.0, true);
    let d = montar(
        &[pagina(vec![
            linha_de("Boletim de sondagem", 60.0, 60.0, 20.0, true),
            linha("Esta linha ocupa toda a largura do texto da página para continuar em constru-", 60.0, 110.0),
            linha("ção na linha de baixo.", 60.0, 124.0),
            linha("• Primeiro item", 60.0, 160.0),
            linha("• Segundo item", 60.0, 176.0),
            forte("Prof.", 60.0), forte("SPT", 200.0), forte("Solo", 300.0),
            linha("1,00", 60.0, 236.0), linha("4", 200.0, 236.0), linha("Argila", 300.0, 236.0),
            linha("2,00", 60.0, 252.0), linha("9", 200.0, 252.0), linha("Areia", 300.0, 252.0),
        ])],
        "",
    );
    let p: Vec<_> = d.paragrafos().collect();
    assert_eq!((p[0].nivel, d.titulo.as_str()), (1, "Boletim de sondagem"));
    assert!(p[1].texto().ends_with("construção na linha de baixo."), "{}", p[1].texto());
    let itens: Vec<_> = p.iter().filter(|p| p.lista == Some(Lista::Marcador)).map(|p| p.texto()).collect();
    assert_eq!(itens, ["Primeiro item", "Segundo item"]);
    let t: Vec<_> = d.tabelas().collect();
    assert_eq!(t.len(), 1);
    assert!(t[0].cabecalho);
    assert_eq!(t[0].textos()[2], ["2,00", "9", "Areia"]);
}

#[test]
fn cabecalho_repetido_sai() {
    let ps: Vec<_> = (1..=5)
        .map(|n| pagina(vec![linha("Empresa X", 60.0, 30.0), linha(&format!("Conteúdo único {n} da página."), 60.0, 300.0), linha(&format!("Página {n}"), 500.0, 800.0)]))
        .collect();
    let t = texto::gravar(&montar(&ps, ""));
    assert!(!t.contains("Empresa X") && !t.contains("Página 1"), "{t}");
    assert!(t.contains("Conteúdo único 5"), "{t}");
}

#[test]
fn titulo_de_cada_pagina_fica() {
    let com = |titulo: &dyn Fn(usize) -> String| {
        let ps: Vec<_> = (1..=4)
            .map(|n| pagina(vec![linha_de(&titulo(n), 60.0, 30.0, 18.0, true), linha(&format!("Conteúdo único {n} da página."), 60.0, 300.0)]))
            .collect();
        let d = montar(&ps, "");
        d.paragrafos().filter(|p| p.nivel == 1).map(|p| p.texto()).collect::<Vec<_>>()
    };
    assert_eq!(com(&|n| format!("Boletim SP-0{n}")), ["Boletim SP-01", "Boletim SP-02", "Boletim SP-03", "Boletim SP-04"]);
    assert_eq!(com(&|_| "Memorial".into()), ["Memorial"]);
}

#[test]
fn lista_numerada_e_duas_colunas() {
    let d = montar(&[pagina(vec![linha("1. Escavar", 60.0, 100.0), linha("2. Armar", 60.0, 130.0), linha("3. Concretar", 60.0, 160.0)])], "");
    assert_eq!(textos(&d), ["Escavar", "Armar", "Concretar"]);
    assert!(d.paragrafos().all(|p| p.lista == Some(Lista::Numero)) && d.paragrafos().next().unwrap().inicia_lista);

    let mut l = vec![linha("Um título que atravessa as duas colunas da página do começo ao fim", 60.0, 60.0)];
    for i in 0..8 {
        l.push(linha(&format!("esquerda {i} com texto até a beira"), 60.0, 100.0 + 14.0 * i as f32));
        l.push(linha(&format!("direita {i} com texto até a beira."), 320.0, 100.0 + 14.0 * i as f32));
    }
    let t = texto::gravar(&montar(&[pagina(l)], ""));
    assert!(t.find("esquerda 7").unwrap() < t.find("direita 0").unwrap(), "{t}");
}

#[test]
fn paginas_vazias_e_so_de_imagem() {
    assert!(montar(&[], "").blocos.is_empty());
    let mut p = pagina(Vec::new());
    p.figuras.push(FiguraPag { x0: 0.0, y0: 0.0, x1: 595.0, y1: 842.0, bytes: vec![1], ext: "png" });
    let d = montar(&[p, pagina(Vec::new())], "Foto");
    assert!(matches!(d.blocos.as_slice(), [Bloco::Figura(f)] if f.largura == 595.0));
    assert_eq!(d.titulo, "Foto");
}
