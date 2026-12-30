// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Conversor: documento em memória e a leitura e gravação de cada formato.

pub mod dados;
pub mod docx;
pub mod epub;
pub mod formatos;
pub mod html;
pub mod legendas;
pub mod markdown;
pub mod modelo;
pub mod paginas;
pub mod texto;

/// Expressão regular fixa, compilada uma vez só.
macro_rules! re {
    ($e:expr) => {{
        static R: std::sync::LazyLock<fancy_regex::Regex> = std::sync::LazyLock::new(|| fancy_regex::Regex::new($e).unwrap());
        &*R
    }};
}
pub(crate) use re;

/// O que uma expressão encontrou, com os grupos.
pub(crate) type Partes<'t> = fancy_regex::Captures<'t, str>;

/// Atalhos sem erro: as expressões fixas não estouram o limite de tentativas em textos normais, e, se estourarem,
/// o trecho é tratado como não encontrado.
pub(crate) trait Achar {
    fn tem(&self, s: &str) -> bool;
    fn grupos<'t>(&self, s: &'t str) -> Option<Partes<'t>>;
    fn troca(&self, s: &str, por: impl FnMut(&Partes) -> String) -> String;
}

impl Achar for fancy_regex::Regex {
    fn tem(&self, s: &str) -> bool {
        self.is_match(s).unwrap_or(false)
    }
    fn grupos<'t>(&self, s: &'t str) -> Option<Partes<'t>> {
        self.captures(s).ok().flatten()
    }
    fn troca(&self, s: &str, por: impl FnMut(&Partes) -> String) -> String {
        self.try_replacen(s, 0, por).map(|x| x.into_owned()).unwrap_or_else(|_| s.to_owned())
    }
}
