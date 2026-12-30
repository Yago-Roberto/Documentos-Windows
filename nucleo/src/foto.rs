// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Fotos que o MuPDF não abre.

use heic::{DecoderConfig, PixelLayout};

use crate::{Erro, Imagem};

/// Lê uma foto HEIC ou AVIF, já na posição em que foi tirada.
pub fn ler_heif(dados: &[u8]) -> Result<Imagem, Erro> {
    let r = DecoderConfig::new().decode(dados, PixelLayout::Rgb8).map_err(|e| Erro::NaoAbre(e.to_string()))?;
    Ok(Imagem { w: r.width as usize, h: r.height as usize, rgb: r.data })
}
