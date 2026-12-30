// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Legendas SRT e WebVTT.

use super::texto::quebras;
use super::{Achar, re};
use crate::{Erro, aviso};

struct Fala {
    de: String,
    ate: String,
    texto: Vec<String>,
}

fn tempo() -> &'static fancy_regex::Regex {
    re!(r"(?:(\d+):)?(\d{1,2}):(\d{2})[.,](\d{1,3})")
}

fn normal(s: &str, sep: char) -> String {
    let Some(m) = tempo().grupos(s) else { return s.to_owned() };
    let g = |i: usize| m.get(i).map_or("0", |x| x.as_str());
    format!("{:0>2}:{:0>2}:{}{sep}{:0<3}", g(1), g(2), g(3), g(4))
}

fn ler(t: &str) -> Result<Vec<Fala>, Erro> {
    let t = quebras(t);
    let falas: Vec<Fala> = re!("\n(?:[ \t]*\n)+")
        .split(&t)
        .filter_map(|b| {
            let l: Vec<&str> = b.ok()?.lines().collect();
            let i = l.iter().position(|x| x.contains("-->"))?;
            let mut tempos = tempo().find_iter(l[i]).filter_map(|m| Some(m.ok()?.as_str().to_owned()));
            let (de, ate) = (tempos.next()?, tempos.next()?);
            Some(Fala { de, ate, texto: l[i + 1..].iter().filter(|x| !x.trim().is_empty()).map(|x| x.to_string()).collect() })
        })
        .collect();
    if falas.is_empty() { aviso("Não há legendas neste arquivo.") } else { Ok(falas) }
}

fn sem(r: &fancy_regex::Regex, l: &[String], junta: &str) -> String {
    l.iter().map(|x| r.troca(x, |_| String::new())).collect::<Vec<_>>().join(junta)
}

pub fn para_srt(t: &str) -> Result<String, Erro> {
    let marcas = re!(r"</?(c|v|lang|ruby|rt)[^>]*>|<\d[^>]*>");
    let l: Vec<String> = ler(t)?
        .iter()
        .enumerate()
        .map(|(i, f)| format!("{}\n{} --> {}\n{}\n", i + 1, normal(&f.de, ','), normal(&f.ate, ','), sem(marcas, &f.texto, "\n")))
        .collect();
    Ok(l.join("\n"))
}

pub fn para_vtt(t: &str) -> Result<String, Erro> {
    let marcas = re!(r"</?font[^>]*>|\{\\[^}]*\}");
    let l: Vec<String> =
        ler(t)?.iter().map(|f| format!("{} --> {}\n{}\n", normal(&f.de, '.'), normal(&f.ate, '.'), sem(marcas, &f.texto, "\n"))).collect();
    Ok(format!("WEBVTT\n\n{}", l.join("\n")))
}

pub fn para_texto(t: &str) -> Result<String, Erro> {
    let marcas = re!(r"<[^>]+>|\{\\[^}]*\}");
    Ok(ler(t)?.iter().map(|f| sem(marcas, &f.texto, " ") + "\n").collect())
}
