// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Prova dos motores: uma janela que mostra a primeira página de um documento. O leitor de verdade entra na etapa 3.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::{Path, PathBuf};

use fltk::{app, dialog, draw, enums::Color, enums::ColorDepth, frame::Frame, image::RgbImage, prelude::*, window::Window};
use nucleo::{Erro, Imagem, ocr::Ocr, pdf};

const EXEMPLO: &str = "<html><body><h1>Documentos</h1><p>Prova dos motores no Windows</p></body></html>";

fn main() {
    let r = if std::env::var_os("DOCUMENTOS_AUTOTESTE").is_some() {
        autoteste().map(|()| println!("AUTOTESTE: tudo certo"))
    } else {
        mostrar()
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn mostrar() -> Result<(), Erro> {
    let a = app::App::default();
    let arquivo = match std::env::args_os().nth(1) {
        Some(p) => PathBuf::from(p),
        None => match dialog::file_chooser("Abrir documento", "*", ".", false) {
            Some(p) => PathBuf::from(p),
            None => return Ok(()),
        },
    };
    match pagina(&arquivo) {
        Ok(img) => {
            let _j = janela(&img, &arquivo)?;
            a.run().map_err(|e| Erro::Falhou(e.to_string()))
        }
        Err(e) => {
            dialog::alert_default(&e.to_string());
            Err(e)
        }
    }
}

fn pagina(arquivo: &Path) -> Result<Imagem, Erro> {
    let d = pdf::abrir(arquivo)?;
    let b = d.load_page(0)?.bounds()?;
    pdf::desenhar(&d, 0, (760.0 / (b.y1 - b.y0)).min(1200.0 / (b.x1 - b.x0)))
}

fn janela(img: &Imagem, arquivo: &Path) -> Result<Window, Erro> {
    let (w, h) = (img.w as i32, img.h as i32);
    let nome = arquivo.file_name().unwrap_or_default().to_string_lossy();
    let mut j = Window::default().with_size(w + 40, h + 40).with_label(&format!("{nome} - Documentos"));
    j.set_color(Color::from_rgb(232, 232, 232));
    let mut f = Frame::new(20, 20, w, h, None);
    f.set_image(Some(RgbImage::new(&img.rgb, w, h, ColorDepth::Rgb8).map_err(|e| Erro::Falhou(e.to_string()))?));
    j.end();
    j.show();
    Ok(j)
}

/// Confere, no executável pronto, a janela, o PDF e o reconhecimento de texto juntos.
fn autoteste() -> Result<(), Erro> {
    let _a = app::App::default();
    let arquivo = std::env::temp_dir().join(format!("Prova ção {}.pdf", std::process::id()));
    pdf::html_para_pdf(EXEMPLO, &arquivo, false)?;
    let img = pagina(&arquivo)?;
    let mut j = janela(&img, &arquivo)?;
    j.wait_for_expose();
    for _ in 0..20 {
        app::wait_for(0.05).map_err(|e| Erro::Falhou(e.to_string()))?;
    }
    let tela = draw::capture_window(&mut j).map_err(|e| Erro::Falhou(e.to_string()))?.to_rgb_data();
    let passo = tela.len() / (j.w() * j.h()) as usize;
    let escuros = tela.chunks(passo).filter(|p| p[0] < 100).count();
    println!("janela de {} x {}, {escuros} pontos escuros", j.w(), j.h());
    if escuros < 100 {
        return Err(Erro::Falhou("a página não apareceu na janela".into()));
    }

    let motores = std::env::current_exe()?.with_file_name("motores");
    let lib = motores.join(if cfg!(windows) { "onnxruntime.dll" } else { "libonnxruntime.so" });
    let mut ocr = Ocr::novo(&lib, &motores.join("deteccao.onnx"), &motores.join("leitura.onnx"))?;
    let lido = ocr.ler(&pdf::desenhar(&pdf::abrir(&arquivo)?, 0, 2.5)?, &mut || true)?;
    let textos: Vec<String> = lido.linhas.iter().map(|l| l.texto()).collect();
    println!("texto reconhecido: {textos:?}");
    let _ = std::fs::remove_file(&arquivo);
    if textos.iter().any(|t| t == "Prova dos motores no Windows") {
        Ok(())
    } else {
        Err(Erro::Falhou("o texto da página não foi reconhecido".into()))
    }
}
