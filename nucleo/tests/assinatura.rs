// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
use image::{Rgba, RgbaImage};
use nucleo::assinatura::{preparar, transparente};

/// Papel amarelado com sombra de um lado e um traço azul no meio.
fn foto() -> RgbaImage {
    RgbaImage::from_fn(800, 400, |x, y| {
        let s = 1.0 - x as f32 / 800.0 * 0.4;
        let c = if (300..500).contains(&x) && (190..200).contains(&y) { [30.0, 50.0, 160.0] } else { [235.0, 228.0, 210.0] };
        Rgba([(c[0] * s) as u8, (c[1] * s) as u8, (c[2] * s) as u8, 255])
    })
}

#[test]
fn tira_o_papel_e_deixa_a_tinta() {
    let r = preparar(&foto(), true).unwrap();
    assert!((200..=212).contains(&r.width()) && (10..=22).contains(&r.height()), "{:?}", r.dimensions());
    let meio = r.get_pixel(r.width() / 2, r.height() / 2);
    assert!(meio[3] > 200 && meio[2] > meio[0] + 40, "a tinta continua azul: {meio:?}");
    assert_eq!(r.get_pixel(0, 0)[3], 0, "o papel sumiu");
    assert!(transparente(&r));
}

#[test]
fn casos_sem_tinta_ou_ja_prontos() {
    assert!(!transparente(&foto()));
    assert_eq!(preparar(&foto(), false).unwrap().dimensions(), (800, 400));
    assert!(preparar(&RgbaImage::from_pixel(300, 200, Rgba([240, 240, 235, 255])), true).is_none());
    assert!(preparar(&RgbaImage::new(50, 50), false).is_none());
    // Imagens minúsculas não derrubam
    for (w, h) in [(1, 1), (1, 9), (3, 2)] {
        preparar(&RgbaImage::from_pixel(w, h, Rgba([0, 0, 0, 255])), true);
    }
}
