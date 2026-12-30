// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Lê e grava Markdown (o básico do CommonMark, mais tabelas e texto riscado do GitHub).

use fancy_regex::Regex;

use super::html::Buscar;
use super::modelo::{Bloco, Celula, Doc, LARGURA_UTIL, Lista, Paragrafo, Tabela, Trecho, compactar, figura_de};
use super::texto::{Contador, eh_item, quebras};
use super::{Achar, re};

/// Marcas dentro de marcas além disto viram texto comum.
const FUNDO: usize = 24;

fn titulo() -> &'static Regex {
    re!(r"^ {0,3}(#{1,6})\s+(.*?)\s*#*\s*$")
}

fn item() -> &'static Regex {
    re!(r"^(\s*)([-*+]|[0-9]{1,9}[.)])\s+(.*)$")
}

/// Marca que abre um bloco de código: três ou mais crases ou tis.
fn cerca(l: &str) -> Option<String> {
    re!(r"^\s*(```+|~~~+).*$").grupos(l).map(|m| m[1].to_owned())
}

fn codigo(l: &[&str]) -> Bloco {
    let t = Trecho { codigo: true, ..Trecho::novo(l.join("\n")) };
    Bloco::Paragrafo(Paragrafo { codigo: true, ..Paragrafo::novo(vec![t]) })
}

/// Lê o texto. [imagem] busca as figuras pelo endereço escrito nele.
pub fn ler(t: &str, imagem: Buscar) -> Doc {
    let t = quebras(t);
    let mut l: Vec<&str> = t.split('\n').collect();
    // Cabeçalho YAML no começo do arquivo não é conteúdo
    if l[0].trim() == "---"
        && let Some(fim) = l.iter().skip(1).position(|x| matches!(x.trim(), "---" | "...")).map(|x| x + 1)
        && l[1..fim].iter().any(|x| x.contains(':'))
    {
        l.drain(..=fim);
    }
    Doc::com_titulo(blocos(&l, imagem, 0), String::new())
}

/// Junta as linhas de um parágrafo e o guarda. Uma imagem sozinha nele vira figura.
fn fechar(b: &mut Vec<Bloco>, par: &mut Vec<&str>, imagem: Buscar) {
    if par.is_empty() {
        return;
    }
    let mut s = String::new();
    let n = par.len();
    for (i, x) in par.drain(..).enumerate() {
        let quebra = x.ends_with("  ") || x.ends_with('\\');
        let x = x.trim();
        s.push_str(x.strip_suffix('\\').unwrap_or(x));
        if i + 1 < n {
            s.push(if quebra { '\n' } else { ' ' });
        }
    }
    if let Some(m) = re!(r#"^!\[([^\]]*)\]\((\S+?)(?:\s+"[^"]*")?\)$"#).grupos(&s)
        && let Some(f) = imagem(&m[2]).and_then(|d| figura_de(d, LARGURA_UTIL))
    {
        b.push(Bloco::Figura(f));
        return;
    }
    b.push(Bloco::Paragrafo(Paragrafo::novo(linha(&s))));
}

fn blocos(l: &[&str], imagem: Buscar, fundo: usize) -> Vec<Bloco> {
    let mut b = Vec::new();
    let mut par: Vec<&str> = Vec::new();
    let mut em_numerada = false;
    let mut i = 0;
    while i < l.len() {
        let s = l[i];
        if let Some(marca) = cerca(s) {
            fechar(&mut b, &mut par, imagem);
            let a = i + 1;
            i = a;
            while i < l.len() && !l[i].trim().starts_with(&marca) {
                i += 1;
            }
            b.push(codigo(&l[a..i]));
            i += 1;
            continue;
        }
        if s.trim().is_empty() {
            fechar(&mut b, &mut par, imagem);
            i += 1;
            if i < l.len() && !item().tem(l[i]) && !l[i].starts_with("  ") {
                em_numerada = false;
            }
            continue;
        }
        if let Some(m) = titulo().grupos(s) {
            fechar(&mut b, &mut par, imagem);
            em_numerada = false;
            b.push(Bloco::Paragrafo(Paragrafo { nivel: m[1].len(), ..Paragrafo::novo(linha(&m[2])) }));
            i += 1;
            continue;
        }
        let proxima = l.get(i + 1).copied().unwrap_or("");
        // Título sublinhado com === ou ---
        if par.is_empty() && re!(r"^(=+|-{2,})\s*$").tem(proxima) && !item().tem(s) && !s.contains('|') {
            let nivel = if proxima.starts_with('=') { 1 } else { 2 };
            b.push(Bloco::Paragrafo(Paragrafo { nivel, ..Paragrafo::novo(linha(s.trim())) }));
            i += 2;
            continue;
        }
        if re!(r"^ {0,3}([-*_])(\s*\1){2,}\s*$").tem(s) {
            fechar(&mut b, &mut par, imagem);
            b.push(Bloco::Regua);
            i += 1;
            continue;
        }
        if s.contains('|') && proxima.contains('-') && proxima.contains('|')
            && re!(r"^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$").tem(proxima)
        {
            fechar(&mut b, &mut par, imagem);
            let mut linhas = vec![celulas(s)];
            i += 2;
            while i < l.len() && l[i].contains('|') {
                linhas.push(celulas(l[i]));
                i += 1;
            }
            let n = linhas[0].len();
            linhas.iter_mut().for_each(|x| x.truncate(n));
            b.push(Bloco::Tabela(Tabela::nova(linhas, true)));
            continue;
        }
        if s.trim_start().starts_with('>') && fundo < FUNDO {
            fechar(&mut b, &mut par, imagem);
            let mut q = Vec::new();
            while let Some(x) = l.get(i).and_then(|x| x.trim_start().strip_prefix('>')) {
                q.push(x.strip_prefix(' ').unwrap_or(x));
                i += 1;
            }
            b.extend(blocos(&q, imagem, fundo + 1).into_iter().map(|x| match x {
                Bloco::Paragrafo(p) => Bloco::Paragrafo(Paragrafo { citacao: true, ..p }),
                x => x,
            }));
            continue;
        }
        if let Some(m) = item().grupos(s) {
            fechar(&mut b, &mut par, imagem);
            let num = m[2].starts_with(|c: char| c.is_ascii_digit());
            let recuo = (m[1].replace('\t', "    ").chars().count() / 2).min(5);
            let mut tx = m[3].to_owned();
            i += 1;
            while i < l.len() && !l[i].trim().is_empty() && !item().tem(l[i]) && !titulo().tem(l[i]) && cerca(l[i]).is_none() {
                tx.push(' ');
                tx.push_str(l[i].trim());
                i += 1;
            }
            for (marca, sinal) in [("[ ] ", "☐ "), ("[x] ", "☑ "), ("[X] ", "☑ ")] {
                if let Some(r) = tx.strip_prefix(marca) {
                    tx = format!("{sinal}{}", r.trim_start());
                    break;
                }
            }
            b.push(Bloco::Paragrafo(Paragrafo {
                lista: Some(if num { Lista::Numero } else { Lista::Marcador }),
                recuo,
                inicia_lista: num && recuo == 0 && !em_numerada,
                ..Paragrafo::novo(linha(&tx))
            }));
            if num {
                em_numerada = true;
            } else if recuo == 0 {
                em_numerada = false;
            }
            continue;
        }
        if par.is_empty() && (s.starts_with("    ") || s.starts_with('\t')) {
            let mut cod = Vec::new();
            while i < l.len() && (l[i].starts_with("    ") || l[i].starts_with('\t') || l[i].trim().is_empty()) {
                let x = l[i];
                cod.push(x.strip_prefix('\t').or(x.strip_prefix("    ")).unwrap_or(x));
                i += 1;
            }
            while cod.last().is_some_and(|x| x.trim().is_empty()) {
                cod.pop();
            }
            b.push(codigo(&cod));
            continue;
        }
        em_numerada = false;
        par.push(s);
        i += 1;
    }
    fechar(&mut b, &mut par, imagem);
    b
}

fn celulas(s: &str) -> Vec<Celula> {
    let t = s.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = if t.ends_with("\\|") { t } else { t.strip_suffix('|').unwrap_or(t) };
    let mut r = vec![String::new()];
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        let u = r.len() - 1;
        match c {
            '\\' if it.peek() == Some(&'|') => {
                it.next();
                r[u].push('|');
            }
            '|' => r.push(String::new()),
            _ => r[u].push(c),
        }
    }
    r.iter().map(|c| linha(c.trim())).collect()
}

/// Formatação dentro de uma linha: negrito, itálico, riscado, código e links.
pub fn linha(s: &str) -> Vec<Trecho> {
    let mut r = Vec::new();
    dentro(&s.chars().collect::<Vec<_>>(), &Trecho::default(), 0, &mut r);
    compactar(r)
}

fn achar(s: &[char], o_que: &[char], de: usize) -> Option<usize> {
    s.get(de..)?.windows(o_que.len()).position(|w| w == o_que).map(|i| i + de)
}

/// Onde fecha o par aberto em [i].
fn par(s: &[char], i: usize, a: char, f: char) -> Option<usize> {
    let mut n = 0;
    let mut k = i;
    while k < s.len() {
        if s[k] == '\\' {
            k += 1;
        } else if s[k] == a {
            n += 1;
        } else if s[k] == f {
            n -= 1;
            if n == 0 {
                return Some(k);
            }
        }
        k += 1;
    }
    None
}

fn dentro(s: &[char], base: &Trecho, fundo: usize, r: &mut Vec<Trecho>) {
    if fundo > FUNDO {
        r.push(base.com(s.iter().collect::<String>()));
        return;
    }
    let mut solto = String::new();
    macro_rules! solta {
        () => {
            if !solto.is_empty() {
                r.push(base.com(std::mem::take(&mut solto)));
            }
        };
    }
    let comeca = |i: usize, t: &str| t.chars().enumerate().all(|(k, c)| s.get(i + k) == Some(&c));
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        match c {
            '\\' if s.get(i + 1).is_some_and(|x| !x.is_alphanumeric() && *x != ' ') => {
                solto.push(s[i + 1]);
                i += 2;
                continue;
            }
            '`' => {
                let n = s[i..].iter().take_while(|x| **x == '`').count();
                if let Some(f) = achar(s, &s[i..i + n], i + n) {
                    solta!();
                    let t: String = s[i + n..f].iter().collect();
                    r.push(Trecho { codigo: true, ..base.com(t.trim()) });
                    i = f + n;
                } else {
                    solto.extend(&s[i..i + n]);
                    i += n;
                }
                continue;
            }
            '!' if comeca(i, "![") => {
                if let Some(f) = achar(s, &[']', '('], i)
                    && let Some(g) = achar(s, &[')'], f)
                {
                    solto.extend(&s[i + 2..f]);
                    i = g + 1;
                    continue;
                }
            }
            '[' => {
                if let Some(f) = par(s, i, '[', ']')
                    && s.get(f + 1) == Some(&'(')
                    && let Some(g) = par(s, f + 1, '(', ')')
                {
                    solta!();
                    let alvo: String = s[f + 2..g].iter().collect();
                    let alvo = alvo.trim().split(" \"").next().unwrap_or("").trim_matches(['<', '>']).to_owned();
                    dentro(&s[i + 1..f], &Trecho { link: Some(alvo), ..base.clone() }, fundo + 1, r);
                    i = g + 1;
                    continue;
                }
            }
            '<' => {
                if let Some(g) = achar(s, &['>'], i) {
                    let d: String = s[i + 1..g].iter().collect();
                    let web = d.starts_with("http://") || d.starts_with("https://");
                    if web || re!(r"^[^\s@<>]+@[^\s@<>]+$").tem(&d) {
                        solta!();
                        let link = Some(if web { d.clone() } else { format!("mailto:{d}") });
                        r.push(Trecho { link, ..base.com(d) });
                        i = g + 1;
                        continue;
                    }
                    if d.to_lowercase().trim_end_matches(['/', ' ']) == "br" {
                        solto.push('\n');
                        i = g + 1;
                        continue;
                    }
                }
            }
            '~' if comeca(i, "~~") => {
                if let Some(f) = achar(s, &['~', '~'], i + 2).filter(|f| *f > i + 2) {
                    solta!();
                    dentro(&s[i + 2..f], &Trecho { riscado: true, ..base.clone() }, fundo + 1, r);
                    i = f + 2;
                    continue;
                }
            }
            '*' | '_' => {
                let n = s[i..].iter().take(3).take_while(|x| **x == c).count();
                let letra = |x: Option<&char>| x.is_some_and(|x| x.is_alphanumeric());
                let antes = i.checked_sub(1).and_then(|k| s.get(k));
                let abre = s.get(i + n).is_some_and(|x| !x.is_whitespace()) && !(c == '_' && letra(antes));
                let marca = &s[i..i + n];
                let mut f = if abre { achar(s, marca, i + n) } else { None };
                // O fecho não pode vir depois de espaço nem, com um só asterisco, ser parte de dois
                while let Some(k) = f {
                    let ruim = s[k - 1].is_whitespace()
                        || (n == 1 && (s.get(k + 1) == Some(&c) || s[k - 1] == c))
                        || (c == '_' && letra(s.get(k + n)));
                    if !ruim {
                        break;
                    }
                    f = achar(s, marca, k + 1);
                }
                if let Some(f) = f.filter(|f| *f > i + n) {
                    solta!();
                    let e = Trecho { negrito: base.negrito || n >= 2, italico: base.italico || n != 2, ..base.clone() };
                    dentro(&s[i + n..f], &e, fundo + 1, r);
                    i = f + n;
                } else {
                    solto.extend(marca);
                    i += n;
                }
                continue;
            }
            'h' if base.link.is_none() && (comeca(i, "http://") || comeca(i, "https://")) && (i == 0 || !s[i - 1].is_alphanumeric()) => {
                let mut f = i + s[i..].iter().take_while(|x| !x.is_whitespace() && **x != '<').count();
                while f > i && ".,;:!?)".contains(s[f - 1]) {
                    f -= 1;
                }
                solta!();
                let u: String = s[i..f].iter().collect();
                r.push(Trecho { link: Some(u.clone()), ..base.com(u) });
                i = f;
                continue;
            }
            _ => {}
        }
        solto.push(c);
        i += 1;
    }
    solta!();
}

// ---------- Gravação ----------

/// O documento como Markdown. Figuras não cabem num arquivo de texto e viram um aviso no lugar.
pub fn gravar(d: &Doc) -> String {
    let mut s = String::new();
    let mut nums = Contador::default();
    let mut antes = None;
    for b in &d.blocos {
        if *b == Bloco::QuebraPagina {
            continue;
        }
        let nova = matches!(b, Bloco::Paragrafo(p) if p.inicia_lista);
        let seguida = eh_item(Some(b)) && eh_item(antes) && !nova;
        if !s.is_empty() && !seguida {
            s.push('\n');
        }
        match b {
            Bloco::Paragrafo(p) => {
                let t = escrever(&p.trechos);
                if p.codigo {
                    s.push_str(&format!("```\n{}\n```\n", p.texto()));
                } else if let Some(l) = p.lista {
                    let n = nums.proximo(p, !seguida);
                    let marca = if l == Lista::Numero { format!("{n}. ") } else { "- ".into() };
                    s.push_str(&format!("{}{marca}{}\n", "   ".repeat(p.recuo), t.replace('\n', " ")));
                } else if p.nivel > 0 {
                    s.push_str(&format!("{} {}\n", "#".repeat(p.nivel), t.replace('\n', " ")));
                } else if p.citacao {
                    s.push_str(&format!("> {}\n", t.replace('\n', "  \n> ")));
                } else {
                    // Texto que começa como título ou item não pode virar um sem querer
                    let t = re!("^(#{1,6} |[-+] |> )").troca(&t, |m| format!("\\{}", &m[1]));
                    let t = re!(r"^([0-9]+)\. ").troca(&t, |m| format!("{}\\. ", &m[1]));
                    s.push_str(&t.replace('\n', "  \n"));
                    s.push('\n');
                }
            }
            Bloco::Tabela(t) => {
                let n = t.colunas();
                for (i, l) in t.linhas.iter().enumerate() {
                    let c: Vec<String> = (0..n)
                        .map(|k| l.get(k).map_or(String::new(), |c| escrever(c).replace('|', "\\|").replace('\n', "<br>")))
                        .collect();
                    s.push_str(&format!("| {} |\n", c.join(" | ")));
                    if i == 0 {
                        s.push_str(&format!("|{}\n", " --- |".repeat(n)));
                    }
                }
            }
            Bloco::Figura(_) => s.push_str("*[imagem]*\n"),
            Bloco::Regua => s.push_str("---\n"),
            Bloco::QuebraPagina => {}
        }
        antes = Some(b);
    }
    s
}

fn escrever(l: &[Trecho]) -> String {
    let mut r = String::new();
    for t in l {
        let miolo = t.texto.trim();
        if miolo.is_empty() {
            r.push_str(&t.texto);
            continue;
        }
        let mut s = if t.codigo {
            format!("`{miolo}`")
        } else {
            let e = miolo.replace('\\', "\\\\").replace('*', "\\*").replace('`', "\\`");
            let mut e = re!(r"(?<![\p{L}\p{N}])_|_(?![\p{L}\p{N}])").troca(&e, |_| "\\_".into());
            if t.riscado {
                e = format!("~~{e}~~");
            }
            let marca = "*".repeat(2 * usize::from(t.negrito) + usize::from(t.italico));
            format!("{marca}{e}{marca}")
        };
        if let Some(l) = &t.link {
            s = if l == miolo { format!("<{l}>") } else { format!("[{s}]({l})") };
        }
        let ini = t.texto.len() - t.texto.trim_start().len();
        r.push_str(&t.texto[..ini]);
        r.push_str(&s);
        r.push_str(&t.texto[t.texto.trim_end().len()..]);
    }
    r
}
