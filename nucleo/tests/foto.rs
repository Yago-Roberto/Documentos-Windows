// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
use nucleo::Erro;
use nucleo::foto::ler_heif;

/// As amostras têm um quarto de cada cor: vermelho, verde, azul e quase branco.
fn confere(dados: &[u8]) {
    let i = ler_heif(dados).unwrap();
    assert_eq!((i.w, i.h), (256, 192));
    for (x, y, cor) in [(40, 40, [200, 30, 30]), (210, 40, [30, 160, 40]), (40, 150, [30, 60, 200]), (210, 150, [240, 240, 240])] {
        let p = i.ponto(x, y);
        assert!((0..3).all(|k| (p[k] as i32 - cor[k] as i32).abs() <= 12), "em {x},{y} saiu {p:?}, esperado {cor:?}");
    }
}

#[test]
fn le_heic() {
    confere(include_bytes!("amostras/cores.heic"));
}

#[test]
fn le_avif() {
    confere(include_bytes!("amostras/cores.avif"));
}

#[test]
fn foto_danificada_vira_erro() {
    let d = include_bytes!("amostras/cores.heic");
    assert!(matches!(ler_heif(&d[..d.len() / 2]), Err(Erro::NaoAbre(_))));
    assert!(matches!(ler_heif(b"nada"), Err(Erro::NaoAbre(_))));
}
