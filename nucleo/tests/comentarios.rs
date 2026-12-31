// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Comentários de uma revisão.
mod comum;

use comum::*;
use nucleo::comentarios::*;
use nucleo::editor::Editor;
use nucleo::pdf::{desenhar, html_para_pdf, letras};

const VERMELHO: [f32; 3] = [0.8, 0.1, 0.1];

#[test]
fn anota_lista_e_troca_o_texto() {
    let p = pasta("comentarios");
    let f = p.join("a.pdf");
    html_para_pdf("<html><body><p>A locação vale por trinta meses.</p><p>Multa de dez por cento.</p></body></html>", &f, false).unwrap();
    let mut e = Editor::abrir(&f, "").unwrap();
    let faixas = |e: &Editor, s: &str| {
        let t = letras(e, 0).unwrap();
        t.faixas(t.buscar(s)[0].clone())
    };
    let (prazo, multa) = (faixas(&e, "trinta meses"), faixas(&e, "Multa de dez"));
    e.tracar(0, Traco::Riscar, &multa, VERMELHO).unwrap();
    e.tracar(0, Traco::Sublinhar, &prazo, VERMELHO).unwrap();
    e.nota(0, 300.0, 400.0, "Confirmar com o locador ", [1.0, 0.8, 0.3]).unwrap();
    for (k, (forma, _)) in Forma::TODAS.into_iter().enumerate() {
        let y = 450.0 + k as f32 * 60.0;
        e.forma(0, forma, (100.0, y), (200.0, y + 40.0), VERMELHO, 2.0).unwrap();
    }
    e.forma(0, Forma::Linha, (5.0, 5.0), (5.0, 5.0), VERMELHO, 2.0).unwrap();
    // Uma medida não é um comentário
    e.medir(0, nucleo::medidas::Tipo::Distancia, &[(100.0, 700.0), (200.0, 700.0)], 50.0).unwrap();

    let s = p.join("s.pdf");
    e.salvar_como(&s).unwrap();
    let mut e = Editor::abrir(&s, "").unwrap();
    let mut lidos = Trechos::new();
    let l = e.comentarios(&mut lidos).unwrap();
    let resumo: Vec<_> = l.iter().map(|c| (c.especie, c.texto.as_str(), c.trecho.as_str())).collect();
    assert_eq!(
        resumo[..3],
        [(Especie::Sublinhado, "", "trinta meses"), (Especie::Riscado, "", "Multa de dez"), (Especie::Nota, "Confirmar com o locador", "")]
    );
    assert_eq!(l[3..].iter().map(|c| c.especie).collect::<Vec<_>>(), Forma::TODAS.map(|f| Especie::Forma(Some(f.0))));
    assert_eq!((lidos.len(), e.comentarios(&mut lidos).unwrap()), (2, l.clone()));

    // O risco passa no meio da letra e o sublinhado, embaixo; o retângulo só tem a borda
    let i = desenhar(&e, 0, 2.0).unwrap();
    let vermelho = |x: f32, y: f32| {
        let p = i.ponto((x * 2.0) as usize as _, (y * 2.0) as usize as _);
        p[0] > 150 && p[1] < 120
    };
    let coluna = |f: &[f32; 8]| (0..20).map(|k| f[1] + (f[5] - f[1]) * k as f32 / 19.0).filter(|y| vermelho((f[0] + f[2]) / 2.0, *y)).map(|y| (y - f[1]) / (f[5] - f[1])).fold(0.0, f32::max);
    let (risco, linha) = (coluna(&multa[0]), coluna(&prazo[0]));
    assert!(risco > 0.3 && risco < 0.8 && linha > risco + 0.1, "{risco} {linha}");
    assert!(vermelho(150.0, 450.5) && !vermelho(150.0, 470.0));

    let nota = l[2].indice;
    e.comentar(0, nota, "Já confirmado").unwrap();
    assert_eq!(e.comentarios(&mut lidos).unwrap()[2].texto, "Já confirmado");
    // Um comentário numa marcação não muda o desenho dela
    let antes = desenhar(&e, 0, 1.0).unwrap().rgb;
    e.comentar(0, l[0].indice, "São 30 mesmo?").unwrap();
    assert_eq!(desenhar(&e, 0, 1.0).unwrap().rgb, antes);
    assert_eq!(e.comentarios(&mut lidos).unwrap()[0].texto, "São 30 mesmo?");
    e.desfazer().unwrap();
    e.desfazer().unwrap();
    assert_eq!(e.comentarios(&mut lidos).unwrap(), l);
    e.texto(0, 100.0, 750.0, "Aqui", VERMELHO, 12.0).unwrap();
    let t = e.comentarios(&mut lidos).unwrap().pop().unwrap();
    assert!(t.especie == Especie::Texto && t.texto == "Aqui" && e.comentar(0, t.indice, "x").is_err());
    assert!(e.comentar(0, 99, "x").is_err());
}
