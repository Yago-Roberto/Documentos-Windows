// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Medidas sobre um desenho em escala.
mod comum;

use comum::*;
use nucleo::editor::Editor;
use nucleo::medidas::*;
use nucleo::pdf::desenhar;

/// Uma sala de 200 por 100 pontos, com o canto de baixo em 100, 100, e uma porta em arco. Com [giro], a página é vista girada.
fn planta(p: std::path::PathBuf, giro: i32) -> std::path::PathBuf {
    let c = "2 w 100 100 200 100 re S 400 100 m 400 300 l S 100 400 m 100 455 145 500 200 500 c S";
    let s = format!(
        "%PDF-1.7\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n\
         3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Rotate {giro}/Contents 4 0 R>>endobj\n\
         4 0 obj<</Length {}>>stream\n{c}\nendstream endobj\ntrailer<</Root 1 0 R/Size 5>>\n%%EOF\n",
        c.len()
    );
    std::fs::write(&p, s).unwrap();
    p
}

#[test]
fn valores_e_unidades() {
    let m = |tipo, pontos: &[(f32, f32)], escala| Medida { pagina: 0, indice: 0, tipo, pontos: pontos.to_vec(), escala };
    // 72 pontos são 25,4 mm no papel
    let d = m(Tipo::Distancia, &[(0.0, 0.0), (72.0, 0.0)], 50.0);
    assert!((d.comprimento() - 1.27).abs() < 1e-6);
    assert_eq!((d.valor(), d.lugar_do_valor()), ("1,27 m".into(), (36.0, 0.0)));
    assert_eq!(m(Tipo::Distancia, &[(0.0, 0.0), (72.0, 0.0)], 1.0).valor(), "2,5 cm");
    let sala = [(100.0, 100.0), (172.0, 100.0), (172.0, 244.0), (100.0, 244.0)];
    for l in [sala.to_vec(), sala.iter().rev().copied().collect()] {
        let a = m(Tipo::Area, &l, 100.0);
        assert!((a.superficie() - 2.54 * 5.08).abs() < 1e-4 && (a.comprimento() - 15.24).abs() < 1e-4);
        assert_eq!((a.valor().as_str(), a.lugar_do_valor()), ("12,90 m²", (136.0, 172.0)));
    }
    let p = m(Tipo::Perimetro, &sala, 100.0);
    assert!((p.comprimento() - 10.16).abs() < 1e-4 && p.superficie() == 0.0);
    assert_eq!((escala_escrita(50.0), escala_escrita(47.3), escala_escrita(100.0)), ("1:50".into(), "1:47,3".into(), "1:100".into()));
    let t = csv(&[p.clone(), m(Tipo::Area, &sala, 100.0), p]);
    let l: Vec<_> = t.lines().collect();
    assert_eq!(l[1..], ["Perímetro 1;1;1:100;10,1600;", "Área 1;1;1:100;15,2400;12,9032", "Perímetro 2;1;1:100;10,1600;"]);
}

#[test]
fn mede_salva_le_de_volta_e_desfaz() {
    for giro in [0, 90] {
        let p = pasta(&format!("medidas {giro}"));
        let mut e = Editor::abrir(&planta(p.join("a.pdf"), giro), "").unwrap();
        let sala = [(150.0, 150.0), (350.0, 150.0), (350.0, 250.0), (150.0, 250.0)];
        e.medir(0, Tipo::Area, &sala, 50.0).unwrap();
        e.medir(0, Tipo::Distancia, &sala[..2], 50.0).unwrap();
        e.medir(0, Tipo::Perimetro, &sala[..3], 50.0).unwrap();
        let s = p.join("s.pdf");
        e.salvar_como(&s).unwrap();
        let mut e = Editor::abrir(&s, "").unwrap();
        let l = e.medidas().unwrap();
        assert_eq!(l.iter().map(|m| m.tipo).collect::<Vec<_>>(), [Tipo::Area, Tipo::Distancia, Tipo::Perimetro]);
        assert_eq!(nomes(&l), ["Área 1", "Distância 1", "Perímetro 1"]);
        for (a, b) in l[0].pontos.iter().zip(sala) {
            assert!((a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01, "{a:?} {b:?}");
        }
        // O desenho está no arquivo: fundo claro na área e a etiqueta azul no meio dela
        let i = desenhar(&e, 0, 1.0).unwrap();
        let (fundo, azul) = (i.ponto(170, 170), i.ponto(250 - 21, 200 - 6));
        assert!(fundo[2] > fundo[0] + 15 && fundo[0] > 180 && azul[2] > 150 && azul[0] < 60, "{giro}: {fundo:?} {azul:?}");
        // E em outros leitores: a cota leva o valor escrito e a escala
        let t = tudo(&s);
        assert!(t.contains("/Measure") && t.contains("/PolygonDimension") && t.contains("1:50"));

        e.trocar_escala(100.0).unwrap();
        for (a, b) in e.medidas().unwrap().iter().zip(&l) {
            assert!(a.escala == 100.0 && a.pontos == b.pontos && (a.comprimento() - 2.0 * b.comprimento()).abs() < 1e-4);
        }
        e.desfazer().unwrap();
        assert_eq!(e.medidas().unwrap()[1].escala, 50.0);
        e.apagar_anotacao(0, 0).unwrap();
        assert_eq!(e.medidas().unwrap().len(), 2);
        assert!(e.medir(0, Tipo::Area, &sala[..2], 50.0).is_err() && e.medir(0, Tipo::Distancia, &[sala[0]; 2], 50.0).is_err());
    }
}

#[test]
fn prende_no_desenho() {
    let p = pasta("prender");
    let mut e = Editor::abrir(&planta(p.join("a.pdf"), 0), "").unwrap();
    let l = e.linhas(0).unwrap();
    let perto = |x, y, bx: f32, by: f32| {
        let q = prender(&l, x, y, 8.0).unwrap_or_else(|| panic!("nada perto de {x}, {y} em {l:?}"));
        assert!((q.0 - bx).abs() < 0.01 && (q.1 - by).abs() < 0.01, "{q:?}");
    };
    // A sala vai de 642 a 742 de cima para baixo
    perto(103.0, 739.0, 100.0, 742.0);
    perto(297.0, 645.0, 300.0, 642.0);
    perto(200.0, 645.0, 200.0, 642.0);
    perto(396.0, 640.0, 400.0, 640.0);
    // A ponta do arco da porta
    perto(203.0, 340.0, 200.0, 342.0);
    assert_eq!(prender(&l, 200.0, 690.0, 8.0), None);
    // As medidas feitas não entram no desenho
    e.medir(0, Tipo::Distancia, &[(120.0, 690.0), (280.0, 690.0)], 50.0).unwrap();
    assert_eq!(e.linhas(0).unwrap(), l);
    // Numa página girada, os pontos são os que a pessoa vê: o canto de baixo à esquerda vai para o alto
    let l = Editor::abrir(&planta(p.join("g.pdf"), 90), "").unwrap().linhas(0).unwrap();
    let q = prender(&l, 103.0, 103.0, 8.0).unwrap();
    assert!((q.0 - 100.0).abs() < 0.01 && (q.1 - 100.0).abs() < 0.01, "{q:?}");
}
