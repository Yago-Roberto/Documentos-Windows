// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Mudanças nas páginas de um documento aberto.
mod comum;

use comum::*;
use nucleo::Erro;
use nucleo::editor::Editor;
use nucleo::ferramentas::por_senha;
use nucleo::folhas::{Canto, Formato, Numeracao};
use nucleo::pdf::{abrir_com_senha, desenhar, letras, sumario, tamanhos, texto};

/// O número de cada página, lido do "Página 3 de 4" que ela traz. Zero é uma página sem texto.
fn ordem(e: &Editor) -> Vec<usize> {
    (0..e.page_count().unwrap())
        .map(|i| {
            let t = letras(e, i).unwrap().texto(0..usize::MAX);
            t.split_once("Página ").map_or(0, |x| x.1[..1].parse().unwrap())
        })
        .collect()
}

fn aberto(nome: &str, n: usize) -> (std::path::PathBuf, Editor) {
    let p = pasta(nome);
    let e = Editor::abrir(&pdf(p.join("a.pdf"), n, "Boletim"), "").unwrap();
    (p, e)
}

#[test]
fn muda_as_paginas_e_desfaz_tudo() {
    let (p, mut e) = aberto("folhas", 4);
    assert!(!e.folhas_mudaram());
    e.excluir(&[1]).unwrap();
    assert!(e.folhas_mudaram() && !e.folhas_mudaram());
    assert_eq!(ordem(&e), [1, 3, 4]);
    e.ordenar(&[2, 1, 0]).unwrap();
    assert_eq!(ordem(&e), [4, 3, 1]);
    e.inserir_em_branco(1).unwrap();
    assert_eq!(ordem(&e), [4, 0, 3, 1]);
    let c = e.copiar_folhas(&[3, 0]).unwrap();
    assert_eq!(e.colar_folhas(&c, 4).unwrap(), 2);
    assert_eq!(ordem(&e), [4, 0, 3, 1, 4, 1]);
    e.girar(&[0, 1], 90).unwrap();
    let giros = |e: &Editor| (0..3).map(|i| e.load_pdf_page(i).unwrap().rotation().unwrap()).collect::<Vec<_>>();
    assert_eq!(giros(&e), [90, 90, 0]);
    let s = p.join("salvo.pdf");
    e.salvar_como(&s).unwrap();
    assert_eq!(ordem(&Editor::abrir(&s, "").unwrap()), [4, 0, 3, 1, 4, 1]);
    // Cada passo volta e vai de novo, sem perder nenhuma página
    let passos = [vec![4, 0, 3, 1, 4, 1], vec![4, 0, 3, 1], vec![4, 3, 1], vec![1, 3, 4], vec![1, 2, 3, 4]];
    for x in &passos {
        e.desfazer().unwrap();
        assert!(e.folhas_mudaram());
        assert_eq!(ordem(&e), *x);
    }
    assert!(!e.pode_desfazer());
    for x in passos.iter().rev().skip(1) {
        e.refazer().unwrap();
        assert_eq!(ordem(&e), *x);
    }
    e.salvar().unwrap();
    assert_eq!(ordem(&Editor::abrir(&s, "").unwrap()), [4, 0, 3, 1, 4, 1]);
    assert_eq!(e.excluir(&[0, 1, 2, 3, 4, 5]), Err(Erro::Aviso("Um documento precisa ter pelo menos uma página.".into())));
    assert!(e.girar(&[9], 90).is_err() && e.excluir(&[]).is_err());
    assert_eq!(ordem(&e).len(), 6);
}

#[test]
fn insere_substitui_e_extrai() {
    let (p, mut e) = aberto("inserir", 4);
    let outro = pdf(p.join("b.pdf"), 2, "Memorial");
    assert_eq!(e.inserir_arquivo(&outro, 1).unwrap(), 2);
    assert_eq!(ordem(&e), [1, 1, 2, 2, 3, 4]);
    e.desfazer().unwrap();
    // As trocadas não precisam ser vizinhas
    assert_eq!(e.substituir_folhas(&[1, 3], &outro).unwrap(), (1, 2));
    assert_eq!(ordem(&e), [1, 1, 2, 3]);
    assert!(texto(&e).unwrap().contains("Memorial SP-02"));
    let x = e.extrair_folhas(&[3, 0], &p.join("ext.pdf")).unwrap();
    assert_eq!((paginas(&x), ordem(&Editor::abrir(&x, "").unwrap())), (2, vec![1, 3]));
    e.desfazer().unwrap();
    assert_eq!(ordem(&e), [1, 2, 3, 4]);
    // Uma foto entra como página
    let foto = p.join("foto.png");
    std::fs::write(&foto, png(120, 80, |_, _| [59, 91, 169, 255])).unwrap();
    assert_eq!(e.inserir_arquivo(&foto, 99).unwrap(), 1);
    assert_eq!(ordem(&e), [1, 2, 3, 4, 0]);
    assert!(e.inserir_arquivo(&p.join("nada.pdf"), 0).is_err());
    assert_eq!(ordem(&e).len(), 5);
}

#[test]
fn o_que_saiu_nao_fica_no_arquivo_e_volta_ao_desfazer() {
    let p = pasta("segredo");
    let f = formulario(p.join("f.pdf"));
    let mut e = Editor::abrir(&f, "").unwrap();
    e.excluir(&[1]).unwrap();
    let s = p.join("s.pdf");
    e.salvar_copia(&s, false).unwrap();
    assert!(!tudo(&s).contains("SEGREDO"), "{}", tudo(&s));
    assert_eq!(sumario(&e).len(), 1);
    e.desfazer().unwrap();
    assert_eq!(sumario(&e).iter().map(|i| i.pagina).collect::<Vec<_>>(), [Some(0), Some(1)]);
    assert!(texto(&e).unwrap().contains("SEGREDO da outra"));
    assert_eq!((e.campos(0).unwrap().len(), e.campos(1).unwrap().len()), (5, 1));
    // Uma cópia leva o campo como desenho, e o original continua preenchível
    let c = e.copiar_folhas(&[1]).unwrap();
    e.colar_folhas(&c, 2).unwrap();
    assert_eq!((e.campos(1).unwrap().len(), e.campos(2).unwrap().len()), (1, 0));
}

#[test]
fn numera_mesmo_pagina_girada() {
    let (p, mut e) = aberto("numerar", 3);
    e.girar(&[1], 90).unwrap();
    let como = Numeracao { canto: Canto { em_cima: false, lado: 2 }, formato: Formato::Pagina, comeco: 7 };
    e.numerar(&[0, 1, 2], &como).unwrap();
    let s = p.join("s.pdf");
    e.salvar_como(&s).unwrap();
    let e2 = Editor::abrir(&s, "").unwrap();
    for (i, (w, h)) in tamanhos(&e2).unwrap().into_iter().enumerate() {
        let t = letras(&e2, i as i32).unwrap();
        let x = t.buscar(&format!("Página {} de 9", i + 7));
        assert_eq!(x.len(), 1, "página {i}");
        let f = t.faixas(x[0].clone())[0];
        // Em pé, no canto de baixo à direita de como a página é vista
        assert!((w - 28.0 - f[2]).abs() < 1.5 && f[0] < f[2] && f[1] < f[5] && (h - 28.0 - f[5]).abs() < 5.0, "{f:?} em {w} x {h}");
    }
    e.desfazer().unwrap();
    assert!(!texto(&e).unwrap().contains("de 9"));
    let meio = Numeracao { canto: Canto { em_cima: true, lado: 1 }, formato: Formato::De, comeco: 1 };
    e.numerar(&[2], &meio).unwrap();
    let t = letras(&e, 2).unwrap();
    let f = t.faixas(t.buscar("1 de 1")[0].clone())[0];
    assert!(((f[0] + f[2]) / 2.0 - 297.5).abs() < 1.0 && f[5] < 45.0, "{f:?}");
}

#[test]
fn corta_o_que_a_pessoa_ve() {
    let (_, mut e) = aberto("cortar", 2);
    e.girar(&[1], 90).unwrap();
    let antes = desenhar(&e, 1, 1.0).unwrap();
    e.cortar(&[0, 1], [50.0, 40.0, 30.0, 20.0]).unwrap();
    let t = tamanhos(&e).unwrap();
    assert!((t[0].0 - 515.0).abs() < 0.1 && (t[0].1 - 782.0).abs() < 0.1 && (t[1].0 - 762.0).abs() < 0.1, "{t:?}");
    // O que sobrou é a mesma parte da página, no mesmo tamanho
    let depois = desenhar(&e, 1, 1.0).unwrap();
    let escuro = |c: [u8; 3]| c[0] < 128;
    let (mut iguais, mut tinta) = (0, 0);
    for y in 5..depois.h - 5 {
        for x in 5..depois.w - 5 {
            if escuro(depois.ponto(x, y)) {
                tinta += 1;
                iguais += usize::from((0..3).any(|a| (0..3).any(|b| escuro(antes.ponto(x + 49 + a, y + 39 + b)))));
            }
        }
    }
    assert!(tinta > 200 && iguais == tinta, "{iguais} de {tinta}");
    // Cortar de novo parte do que já foi cortado
    e.cortar(&[0], [10.0, 0.0, 0.0, 0.0]).unwrap();
    assert!((tamanhos(&e).unwrap()[0].0 - 505.0).abs() < 0.1);
    assert!(e.cortar(&[0], [300.0, 0.0, 300.0, 0.0]).is_err());
    e.desfazer().unwrap();
    e.desfazer().unwrap();
    assert!((tamanhos(&e).unwrap()[0].0 - 595.0).abs() < 0.1);
}

#[test]
fn com_senha_o_extraido_continua_protegido() {
    let p = pasta("senha");
    let f = por_senha(&pdf(p.join("a.pdf"), 3, "Boletim"), "obra", &p.join("s.pdf")).unwrap();
    let mut e = Editor::abrir(&f, "obra").unwrap();
    let x = e.extrair_folhas(&[1], &p.join("x.pdf")).unwrap();
    assert_eq!(abrir_com_senha(&x, "").err(), Some(Erro::Senha));
    assert_eq!(abrir_com_senha(&x, "obra").unwrap().page_count().unwrap(), 1);
    let c = e.copiar_folhas(&[0]).unwrap();
    e.colar_folhas(&c, 3).unwrap();
    assert_eq!(ordem(&e), [1, 2, 3, 1]);
}

#[test]
fn com_tarja_as_paginas_nao_mudam() {
    let (_, mut e) = aberto("tarja", 2);
    e.tarjar(0, mupdf::Rect::new(50.0, 50.0, 100.0, 100.0)).unwrap();
    assert!(matches!(e.excluir(&[1]), Err(Erro::Aviso(_))));
}
