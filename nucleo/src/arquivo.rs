// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Nomes e tamanhos de arquivo.

use std::path::{Path, PathBuf};

/// Nomes que o Windows guarda para aparelhos, com ou sem extensão: "CON", "nul.pdf", "COM1".
pub fn reservado(nome: &str) -> bool {
    let base = nome.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let porta = |p: &str| base.strip_prefix(p).is_some_and(|n| n.chars().count() == 1 && "123456789¹²³".contains(n));
    matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || porta("COM") || porta("LPT")
}

/// Nome que o Windows aceita, feito a partir de qualquer texto.
pub fn nome_limpo(nome: &str) -> String {
    let s: String = nome.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
    let s = s.trim_matches(['.', ' ']);
    match s {
        "" => "documento".into(),
        _ if reservado(s) => format!("_{s}"),
        _ => s.into(),
    }
}

/// Nome sem a extensão.
pub fn sem_extensao(nome: &str) -> &str {
    nome.rsplit_once('.').map(|x| x.0).filter(|x| !x.is_empty()).unwrap_or(nome)
}

/// O nome do arquivo, sem a pasta.
pub fn nome(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// O próprio caminho, se estiver livre, ou "nome (2).pdf", "nome (3).pdf"... Nunca o de um arquivo que já existe.
pub fn livre(p: &Path) -> PathBuf {
    let n = nome(p);
    let base = sem_extensao(&n);
    let ext = &n[base.len()..];
    let mut r = p.to_path_buf();
    let mut k = 2;
    while r.symlink_metadata().is_ok() {
        r.set_file_name(format!("{base} ({k}){ext}"));
        k += 1;
    }
    r
}

pub fn tamanho_legivel(b: u64) -> String {
    let n = b as f64;
    match b {
        0..1024 => format!("{b} B"),
        1024..1_048_576 => format!("{:.0} KB", n / 1024.0),
        1_048_576..1_073_741_824 => format!("{:.1} MB", n / 1_048_576.0).replace('.', ","),
        _ => format!("{:.1} GB", n / 1_073_741_824.0).replace('.', ","),
    }
}
