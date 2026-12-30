// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Texto puro: leitura em qualquer codificação e gravação de um documento.

use super::modelo::{Bloco, Doc, Lista, Paragrafo, Trecho};
use super::re;

/// Texto em UTF-8 ou UTF-16 (com marca); se não for válido, em Windows-1252, comum em arquivos antigos.
pub fn decodificar(b: &[u8]) -> String {
    match b {
        [0xFF, 0xFE, r @ ..] => encoding_rs::UTF_16LE.decode_without_bom_handling(r).0.into_owned(),
        [0xFE, 0xFF, r @ ..] => encoding_rs::UTF_16BE.decode_without_bom_handling(r).0.into_owned(),
        _ => match std::str::from_utf8(b) {
            Ok(t) => t.strip_prefix('\u{FEFF}').unwrap_or(t).to_owned(),
            Err(_) => encoding_rs::WINDOWS_1252.decode_without_bom_handling(b).0.into_owned(),
        },
    }
}

/// Todas as quebras de linha viram "\n".
pub(crate) fn quebras(t: &str) -> String {
    t.replace("\r\n", "\n").replace('\r', "\n")
}

/// Linhas em branco separam parágrafos e as outras quebras ficam como estão.
pub fn ler(t: &str) -> Doc {
    let s = quebras(t).replace('\u{C}', "\n\n");
    let blocos = re!("\n(?:[ \t]*\n)+")
        .split(&s)
        .filter_map(Result::ok)
        .map(|p| p.trim_matches('\n').trim_end())
        .filter(|p| !p.trim().is_empty())
        .map(|p| Bloco::Paragrafo(Paragrafo::novo(vec![Trecho::novo(p)])))
        .collect();
    Doc::novo(blocos, "")
}

/// Contador dos itens numerados, um por nível de recuo.
#[derive(Default)]
pub(crate) struct Contador([usize; 8]);

impl Contador {
    /// Número do item [p]. [nova] diz que ele começa uma lista.
    pub(crate) fn proximo(&mut self, p: &Paragrafo, nova: bool) -> usize {
        let r = p.recuo.min(7);
        if nova {
            self.0 = [0; 8];
        }
        self.0[r + 1..].fill(0);
        if p.lista == Some(Lista::Numero) {
            self.0[r] += 1;
        }
        self.0[r]
    }
}

/// Verdadeiro se o bloco é um item de lista.
pub(crate) fn eh_item(b: Option<&Bloco>) -> bool {
    matches!(b, Some(Bloco::Paragrafo(p)) if p.lista.is_some())
}

/// O documento como texto puro.
pub fn gravar(d: &Doc) -> String {
    let mut s = String::new();
    let mut nums = Contador::default();
    let mut antes = None;
    for b in &d.blocos {
        let seguida = eh_item(Some(b)) && eh_item(antes);
        if !s.is_empty() && !seguida && *b != Bloco::QuebraPagina {
            s.push('\n');
        }
        match b {
            Bloco::Paragrafo(p) => {
                if p.lista.is_some() {
                    let n = nums.proximo(p, p.inicia_lista || !seguida);
                    s.push_str(&"  ".repeat(p.recuo));
                    s.push_str(&if p.lista == Some(Lista::Numero) { format!("{n}. ") } else { "• ".into() });
                }
                s.push_str(&p.texto());
                s.push('\n');
            }
            Bloco::Tabela(t) => {
                for l in t.textos() {
                    s.push_str(&l.join("\t").replace('\n', " "));
                    s.push('\n');
                }
            }
            _ => {}
        }
        antes = Some(b);
    }
    s
}
