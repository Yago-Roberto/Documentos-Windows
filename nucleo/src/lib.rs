// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Núcleo do Documentos para Windows, sem telas.

pub mod arquivo;
pub mod assinatura;
pub mod comentarios;
pub mod comparar;
pub mod conv;
pub mod conversor;
pub mod editor;
pub mod escrita;
pub mod extrair;
pub mod ferramentas;
pub mod folhas;
pub mod foto;
pub mod gravar;
pub mod imagem;
pub mod leitor;
pub mod limpeza;
pub mod medidas;
pub mod metadados;
pub mod ocr;
pub mod pdf;
pub mod quando;
pub mod reconhecer;
pub mod renomear;
pub mod selecao;
pub mod tarja;

pub use mupdf;

use std::fmt;

/// O que deu errado, já com uma mensagem para a pessoa.
#[derive(Debug, Clone, PartialEq)]
pub enum Erro {
    /// O arquivo pede senha.
    Senha,
    /// O arquivo não existe, está danificado ou não é de um formato conhecido.
    NaoAbre(String),
    /// A operação falhou; o texto vem do motor.
    Falhou(String),
    /// Mensagem pronta para mostrar como está.
    Aviso(String),
    /// A pessoa cancelou.
    Cancelado,
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Erro::Senha => write!(f, "Este arquivo tem senha."),
            Erro::NaoAbre(m) => write!(f, "Não foi possível abrir este arquivo: {m}"),
            Erro::Falhou(m) => write!(f, "Não foi possível concluir: {m}"),
            Erro::Aviso(m) => write!(f, "{m}"),
            Erro::Cancelado => write!(f, "Cancelado."),
        }
    }
}

impl std::error::Error for Erro {}

/// Erro com uma mensagem pronta para a pessoa.
pub(crate) fn aviso<T>(m: impl Into<String>) -> Result<T, Erro> {
    Err(Erro::Aviso(m.into()))
}

impl From<mupdf::Error> for Erro {
    fn from(e: mupdf::Error) -> Self {
        Erro::Falhou(e.to_string())
    }
}

impl From<zip::result::ZipError> for Erro {
    fn from(e: zip::result::ZipError) -> Self {
        match e {
            zip::result::ZipError::Io(e) => e.into(),
            _ => Erro::Aviso("O arquivo está danificado.".into()),
        }
    }
}

impl From<std::io::Error> for Erro {
    fn from(e: std::io::Error) -> Self {
        Erro::Falhou(e.to_string())
    }
}

/// Imagem opaca, três bytes por ponto (vermelho, verde e azul), sem folga entre as linhas.
#[derive(Clone)]
pub struct Imagem {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
}

impl Imagem {
    pub fn ponto(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.w + x) * 3;
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]]
    }

    /// Cópia girada em quartos de volta no sentido horário.
    pub fn girada(&self, quartos: usize) -> Imagem {
        let q = quartos % 4;
        let (w, h) = if q.is_multiple_of(2) { (self.w, self.h) } else { (self.h, self.w) };
        let mut rgb = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                let (ox, oy) = match q {
                    0 => (x, y),
                    1 => (y, self.h - 1 - x),
                    2 => (self.w - 1 - x, self.h - 1 - y),
                    _ => (self.w - 1 - y, x),
                };
                rgb.extend(self.ponto(ox, oy));
            }
        }
        Imagem { w, h, rgb }
    }
}
