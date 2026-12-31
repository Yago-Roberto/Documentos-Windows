// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Marca-d'água, cabeçalho e rodapé.
mod comum;

use comum::*;
use nucleo::Erro;
use nucleo::editor::Editor;
use nucleo::escrita::*;
use nucleo::pdf::{abrir, desenhar, letras, tamanhos};

fn marca(conteudo: Conteudo) -> Escrita {
    Escrita::Marca(Marca { conteudo, inclinada: true, tamanho: 0.7, forca: 0.3, cor: [0.8, 0.0, 0.0] })
}

#[test]
fn marca_de_texto_em_todas_as_paginas() {
    let p = pasta("marca");
    let a = pdf(p.join("a.pdf"), 3, "Planta");
    let mut e = Editor::abrir(&a, "").unwrap();
    e.girar(&[1], 90).unwrap();
    e.salvar().unwrap();
    drop(e);
    let antes = std::fs::read(&a).unwrap();
    let b = escrever(&a, &marca(Conteudo::Texto("CÓPIA “A” – 1".into())), &p.join("b.pdf")).unwrap();
    assert_eq!(std::fs::read(&a).unwrap(), antes);
    let d = abrir(&b).unwrap();
    for (i, (w, h)) in tamanhos(&d).unwrap().into_iter().enumerate() {
        let t = letras(&d, i as i32).unwrap();
        let x = t.buscar("CÓPIA “A” – 1");
        assert_eq!(x.len(), 1, "página {i}");
        // No meio da página, e subindo para a direita como ela é vista
        let l: Vec<_> = t.letras[x[0].clone()].iter().map(|l| l.cantos).collect();
        let (f, u) = (l[0], l[l.len() - 1]);
        let (cx, cy) = ((f[0] + f[4] + u[2] + u[6]) / 4.0, (f[1] + f[5] + u[3] + u[7]) / 4.0);
        assert!((cx - w / 2.0).abs() < w * 0.05 && (cy - h / 2.0).abs() < h * 0.05, "{cx} {cy} em {w} x {h}");
        assert!(u[0] > f[0] && u[1] < f[1]);
        // O texto da página continua lá
        assert_eq!(t.buscar("Concreto armado").len(), 1);
        // Clara, para não esconder o que está embaixo
        let m = desenhar(&d, i as i32, 1.0).unwrap();
        let cores: Vec<_> = (0..m.h).flat_map(|y| (0..m.w).map(move |x| (x, y))).map(|(x, y)| m.ponto(x, y)).filter(|c| c[0] > c[1].saturating_add(40)).collect();
        assert!(cores.len() > 1000 && cores.iter().filter(|c| c[1] < 120).count() < cores.len() / 10);
    }
}

#[test]
fn marca_de_imagem_no_meio() {
    let p = pasta("marca-imagem");
    let a = pdf(p.join("a.pdf"), 1, "Planta");
    let logo = png(200, 100, |_, _| [0, 0, 255, 255]);
    let mut m = marca(Conteudo::Imagem(logo));
    if let Escrita::Marca(m) = &mut m {
        (m.inclinada, m.tamanho, m.forca) = (false, 0.5, 0.5);
    }
    let b = escrever(&a, &m, &p.join("b.pdf")).unwrap();
    let d = abrir(&b).unwrap();
    let (w, h) = tamanhos(&d).unwrap()[0];
    let i = desenhar(&d, 0, 1.0).unwrap();
    let azul = |x: f32, y: f32| { let c = i.ponto(x as usize, y as usize); c[2] > 240 && (110..145).contains(&c[0]) };
    assert!(azul(w / 2.0, h / 2.0) && azul(w * 0.27, h / 2.0) && !azul(w * 0.23, h / 2.0) && !azul(w / 2.0, h / 2.0 + w * 0.14));
    let v = previa(&a, &m, 400.0).unwrap();
    assert_eq!(v.h, 400);
}

#[test]
fn cabecalho_e_rodape() {
    let p = pasta("cabecalho");
    let a = pdf(p.join("Laudo 7.pdf"), 3, "Planta");
    let mut c = Cabecalho { letra: 9.0, data: "05/02/2027".into(), pular_capa: true, ..Default::default() };
    assert!(c.vazio());
    c.alto = ["Construtora Ação".into(), String::new(), "{data}".into()];
    c.pe = [String::new(), "{arquivo}: folha {página}/{total}".into(), String::new()];
    let b = escrever(&a, &Escrita::Cabecalho(c.clone()), &p.join("b.pdf")).unwrap();
    let d = abrir(&b).unwrap();
    assert!(letras(&d, 0).unwrap().buscar("Construtora").is_empty());
    for i in 1..3 {
        let (w, h) = tamanhos(&d).unwrap()[i];
        let t = letras(&d, i as i32).unwrap();
        let onde = |s: &str| t.faixas(t.buscar(s)[0].clone())[0];
        let (e, dir, pe) = (onde("Construtora Ação"), onde("05/02/2027"), onde(&format!("Laudo 7: folha {}/3", i + 1)));
        assert!((e[0] - 28.0).abs() < 1.5 && e[5] < 42.0 && (dir[2] - (w - 28.0)).abs() < 1.5);
        assert!(((pe[0] + pe[2]) / 2.0 - w / 2.0).abs() < 1.5 && pe[1] > h - 45.0 && pe[5] < h);
    }
    // Um texto enorme encolhe, e uma letra que a fonte não tem é avisada
    c.alto[0] = "muito longo ".repeat(40);
    let b = escrever(&a, &Escrita::Cabecalho(c.clone()), &p.join("c.pdf")).unwrap();
    let d = abrir(&b).unwrap();
    let t = letras(&d, 1).unwrap();
    assert!(t.letras.iter().all(|l| l.cantos[2] < tamanhos(&d).unwrap()[1].0));
    c.alto[0] = "日本".into();
    assert!(matches!(escrever(&a, &Escrita::Cabecalho(c), &p.join("d.pdf")), Err(Erro::Aviso(_))));
    assert!(!p.join("d.pdf").exists());
}
