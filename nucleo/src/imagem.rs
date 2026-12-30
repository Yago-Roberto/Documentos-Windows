// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Abre qualquer imagem na posição certa e grava em JPEG, PNG e WebP.

use std::collections::HashSet;
use std::io::Cursor;
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, GenericImageView, ImageDecoder, ImageFormat, ImageReader, Limits, RgbImage, imageops::FilterType};

use crate::foto::ler_heif;
use crate::{Erro, Imagem, aviso};

/// Memória que uma imagem pode ocupar aberta. Um arquivo pequeno pode declarar um tamanho absurdo.
const MEMORIA: u64 = 2 << 30;

/// Maior lado que o formato WebP aceita.
const LADO_WEBP: u32 = 16383;

fn heif(b: &[u8]) -> bool {
    b.get(4..8) == Some(b"ftyp".as_slice())
}

/// Abre a imagem já virada como foi tirada.
pub fn abrir(p: &Path) -> Result<DynamicImage, Erro> {
    ler(&std::fs::read(p)?)
}

pub fn ler(b: &[u8]) -> Result<DynamicImage, Erro> {
    if heif(b) {
        return ler_heif(b).and_then(de_rgb);
    }
    decodificar(b).map(|(i, _)| i)
}

fn decodificar(b: &[u8]) -> Result<(DynamicImage, Orientation), Erro> {
    let falha = |e: image::ImageError| Erro::NaoAbre(e.to_string());
    let mut r = ImageReader::new(Cursor::new(b)).with_guessed_format()?;
    let mut l = Limits::default();
    l.max_alloc = Some(MEMORIA);
    r.limits(l);
    let mut d = r.into_decoder().map_err(falha)?;
    let o = d.orientation().unwrap_or(Orientation::NoTransforms);
    let mut i = DynamicImage::from_decoder(d).map_err(falha)?;
    i.apply_orientation(o);
    Ok((i, o))
}

/// A imagem reduzida para caber num quadrado de lado [lado]. As menores ficam como estão.
pub fn caber(i: DynamicImage, lado: u32) -> DynamicImage {
    if i.width().max(i.height()) > lado { i.resize(lado, lado, FilterType::Triangle) } else { i }
}

pub fn de_rgb(i: Imagem) -> Result<DynamicImage, Erro> {
    match RgbImage::from_raw(i.w as u32, i.h as u32, i.rgb) {
        Some(r) => Ok(r.into()),
        None => aviso("A imagem está danificada."),
    }
}

/// Cópia opaca. O que era transparente fica branco, porque sem isso viraria preto.
pub fn sobre_branco(i: &DynamicImage) -> Imagem {
    let (w, h) = (i.width() as usize, i.height() as usize);
    let rgb = if i.color().has_alpha() {
        let sobre = |c: u8, a: u8| ((c as u32 * a as u32 + 255 * (255 - a as u32) + 127) / 255) as u8;
        i.to_rgba8().pixels().flat_map(|p| [sobre(p[0], p[3]), sobre(p[1], p[3]), sobre(p[2], p[3])]).collect()
    } else {
        i.to_rgb8().into_raw()
    };
    Imagem { w, h, rgb }
}

/// Os bytes de um arquivo "jpg", "png" ou "webp". [qualidade] vai de 1 a 100 e não conta para o PNG.
pub fn codificar(i: &DynamicImage, formato: &str, qualidade: u8) -> Result<Vec<u8>, Erro> {
    let falha = |e: image::ImageError| Erro::Falhou(e.to_string());
    let q = qualidade.clamp(1, 100);
    let mut b = Vec::new();
    match formato {
        "jpg" => {
            let o = sobre_branco(i);
            JpegEncoder::new_with_quality(&mut b, q).encode(&o.rgb, o.w as u32, o.h as u32, image::ExtendedColorType::Rgb8).map_err(falha)?;
        }
        "png" => i.write_to(&mut Cursor::new(&mut b), ImageFormat::Png).map_err(falha)?,
        "webp" => {
            let (w, h) = i.dimensions();
            if w.max(h) > LADO_WEBP {
                return aviso("A imagem é grande demais para o formato WebP. Escolha JPEG ou PNG.");
            }
            let r = if i.color().has_alpha() {
                webp::Encoder::from_rgba(&i.to_rgba8(), w, h).encode_simple(false, q as f32)
            } else {
                webp::Encoder::from_rgb(&i.to_rgb8(), w, h).encode_simple(false, q as f32)
            };
            match r {
                Ok(m) => b.extend_from_slice(&m),
                Err(e) => return Err(Erro::Falhou(format!("WebP: {e:?}"))),
            }
        }
        _ => return aviso("Esta conversão não existe."),
    }
    Ok(b)
}

/// JPEG para fotos e PNG para desenhos de poucas cores, com a extensão.
pub fn compacta(i: &DynamicImage, qualidade: u8) -> Result<(Vec<u8>, &'static str), Erro> {
    let (w, h) = i.dimensions();
    let (px, py) = ((w / 60).max(1) as usize, (h / 60).max(1) as usize);
    let mut cores = HashSet::new();
    let foto = (0..h).step_by(py).any(|y| {
        cores.extend((0..w).step_by(px).map(|x| i.get_pixel(x, y).0));
        cores.len() > 200
    });
    let ext = if foto { "jpg" } else { "png" };
    Ok((codificar(i, ext, qualidade)?, ext))
}

/// Os bytes de uma imagem prontos para entrar num PDF. Um JPEG que já está em pé entra sem perder qualidade.
pub fn para_pdf(b: Vec<u8>) -> Result<Vec<u8>, Erro> {
    if heif(&b) {
        return Ok(compacta(&ler(&b)?, 92)?.0);
    }
    let (i, o) = decodificar(&b)?;
    let jpeg = b.starts_with(&[0xFF, 0xD8]);
    if jpeg && o == Orientation::NoTransforms { Ok(b) } else { Ok(compacta(&DynamicImage::ImageRgb8(rgb(&i)?), 92)?.0) }
}

fn rgb(i: &DynamicImage) -> Result<RgbImage, Erro> {
    Ok(de_rgb(sobre_branco(i))?.into_rgb8())
}
