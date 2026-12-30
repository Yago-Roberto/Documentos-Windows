// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Precisa dos arquivos que `scripts/motores.sh` baixa.
use std::path::Path;

use nucleo::ocr::Ocr;
use nucleo::pdf::{abrir, desenhar, html_para_pdf};

const FRASES: [&str; 3] = ["Relatório de sondagem", "Fundação rasa em solo argiloso", "Tensão admissível de 250 kPa"];

#[test]
fn le_a_pagina_em_pe_deitada_e_de_ponta_cabeca() {
    let motores = Path::new(env!("CARGO_MANIFEST_DIR")).join("../motores");
    let lib = motores.join(if cfg!(windows) { "onnxruntime.dll" } else { "libonnxruntime.so" });
    let lib = lib.canonicalize().expect("rode scripts/motores.sh antes");
    let mut ocr = Ocr::novo(&lib, &motores.join("deteccao.onnx"), &motores.join("leitura.onnx")).unwrap();

    let f = std::env::temp_dir().join(format!("ocr ção {}.pdf", std::process::id()));
    let corpo: String = FRASES.iter().map(|x| format!("<p>{x}</p>")).collect();
    html_para_pdf(&format!("<html><body>{corpo}</body></html>"), &f, false).unwrap();
    let reta = desenhar(&abrir(&f).unwrap(), 0, 2.5).unwrap();
    for quartos in 0..4 {
        let r = ocr.ler(&reta.girada(quartos), &mut || true).unwrap();
        let t: Vec<String> = r.linhas.iter().map(|l| l.texto()).collect();
        for x in FRASES {
            assert!(t.iter().any(|l| l == x), "girada {quartos} quartos, faltou {x:?} em {t:?}");
        }
    }
    assert!(ocr.ler(&reta, &mut || false).is_err(), "cancelar precisa parar a leitura");
}
