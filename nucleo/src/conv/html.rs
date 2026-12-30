// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Lê e grava HTML e XHTML sem depender de navegador: guarda a estrutura e a formatação do texto e ignora o resto.

use base64::Engine;
use unicode_normalization::UnicodeNormalization;

use super::modelo::{
    Alinhar, Bloco, Celula, Doc, Figura, LARGURA_UTIL, Lista, Paragrafo, Tabela, Trecho, aparar, compactar, figura_de, xml,
};
use super::{Achar, re};

/// Busca uma imagem pelo endereço escrito no documento.
pub type Buscar<'a> = &'a mut dyn FnMut(&str) -> Option<Vec<u8>>;

// ---------- Gravação ----------

const CSS: &str = "body{font:17px/1.6 system-ui,'Segoe UI',Roboto,sans-serif;max-width:44rem;margin:0 auto;padding:2rem 1.25rem;color:#1a1c20;background:#fff}\
    h1,h2,h3,h4,h5,h6{line-height:1.25;margin:1.8em 0 .5em}h1{font-size:2rem;margin-top:0}img{max-width:100%;height:auto}\
    .t{overflow-x:auto}table{border-collapse:collapse;margin:1em 0}td,th{border:1px solid #c9cdd4;padding:.4em .7em;text-align:left;vertical-align:top}th{background:#eef0f4}\
    pre{background:#f3f4f6;padding:1em;border-radius:8px;overflow:auto}code{font:0.9em ui-monospace,Consolas,monospace}blockquote{border-left:4px solid #c9cdd4;margin:1em 0;padding-left:1em;color:#555b66}";

/// Folha de estilo para o MuPDF, que só entende uma parte do CSS.
const CSS_PDF: &str = "@page{margin:48pt 54pt}body{font-family:sans-serif;font-size:11pt;line-height:1.4;margin:0}\
    h1{font-size:20pt}h2{font-size:16pt}h3{font-size:13pt}h4,h5,h6{font-size:11pt}h1,h2,h3,h4,h5,h6{line-height:1.25;margin:14pt 0 6pt}p{margin:0 0 7pt}\
    table{border-collapse:collapse;margin:6pt 0 12pt}td,th{border:0.5pt solid #8a9099;padding:3pt 6pt;text-align:left;vertical-align:top}th{background-color:#eef0f4;font-weight:bold}\
    pre{background-color:#f3f4f6;padding:6pt;margin:0 0 7pt}pre,code{font-family:monospace;font-size:9.5pt}blockquote{margin:0 0 7pt 0;padding-left:10pt;border-left:2pt solid #c9cdd4;color:#555b66}";

/// Página para o MuPDF diagramar em folhas.
pub(crate) fn para_folhas(d: &Doc) -> String {
    format!("<html><head><title>{}</title><style>{CSS_PDF}</style></head><body>{}</body></html>", xml(&d.titulo), corpo(&d.blocos, &mut embutida))
}

/// Endereço "data:" com a imagem inteira dentro.
fn embutida(f: &Figura) -> String {
    format!("data:{};base64,{}", f.mime(), base64::engine::general_purpose::STANDARD.encode(&f.bytes))
}

/// Página completa, com as imagens dentro dela.
pub fn gravar(d: &Doc) -> String {
    let titulo = if d.titulo.is_empty() { "Documento" } else { &d.titulo };
    format!(
        "<!DOCTYPE html>\n<html lang=\"pt-BR\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<title>{}</title>\n<style>{CSS}</style>\n</head>\n<body>\n{}</body>\n</html>\n",
        xml(titulo),
        corpo(&d.blocos, &mut embutida)
    )
}

/// Só o miolo, em XHTML válido, para servir também ao EPUB e ao PDF.
pub fn corpo(blocos: &[Bloco], src: &mut dyn FnMut(&Figura) -> String) -> String {
    let mut s = String::new();
    let mut abertas: Vec<&str> = Vec::new();
    fn fechar(s: &mut String, abertas: &mut Vec<&str>, ate: usize) {
        while abertas.len() > ate {
            s.push_str(&format!("</li></{}>\n", abertas.pop().unwrap_or("ul")));
        }
    }
    for b in blocos {
        if !matches!(b, Bloco::Paragrafo(p) if p.lista.is_some()) {
            fechar(&mut s, &mut abertas, 0);
        }
        match b {
            Bloco::Paragrafo(p) => {
                let est = match p.alinhar {
                    Alinhar::Centro => " style=\"text-align:center\"",
                    Alinhar::Direita => " style=\"text-align:right\"",
                    Alinhar::Esquerda => "",
                };
                let t: String = p.trechos.iter().map(|x| trecho(x, p.codigo)).collect();
                if let Some(l) = p.lista {
                    let tag = if l == Lista::Numero { "ol" } else { "ul" };
                    let n = p.recuo + 1;
                    fechar(&mut s, &mut abertas, n);
                    if abertas.len() == n && (abertas[n - 1] != tag || (p.inicia_lista && p.recuo == 0)) {
                        fechar(&mut s, &mut abertas, n - 1);
                    }
                    if abertas.len() == n {
                        s.push_str("</li>\n<li>");
                    }
                    while abertas.len() < n {
                        s.push_str(&format!("<{tag}>\n<li>"));
                        abertas.push(tag);
                    }
                    s.push_str(&t);
                } else if p.nivel > 0 {
                    let n = p.nivel.min(6);
                    s.push_str(&format!("<h{n}{est}>{t}</h{n}>\n"));
                } else if p.codigo {
                    s.push_str(&format!("<pre><code>{t}</code></pre>\n"));
                } else if p.citacao {
                    s.push_str(&format!("<blockquote><p>{t}</p></blockquote>\n"));
                } else {
                    s.push_str(&format!("<p{est}>{t}</p>\n"));
                }
            }
            Bloco::Tabela(t) => {
                s.push_str("<div class=\"t\"><table>\n");
                for (i, l) in t.linhas.iter().enumerate() {
                    let c = if t.cabecalho && i == 0 { "th" } else { "td" };
                    s.push_str("<tr>");
                    for x in l {
                        s.push_str(&format!("<{c}>{}</{c}>", x.iter().map(|y| trecho(y, false)).collect::<String>()));
                    }
                    s.push_str("</tr>\n");
                }
                s.push_str("</table></div>\n");
            }
            Bloco::Figura(f) => {
                s.push_str(&format!("<p><img src=\"{}\" alt=\"\" width=\"{}\"/></p>\n", src(f), (f.largura / 0.75) as i32));
            }
            Bloco::QuebraPagina => {}
            Bloco::Regua => s.push_str("<hr/>\n"),
        }
    }
    fechar(&mut s, &mut abertas, 0);
    s
}

fn trecho(t: &Trecho, em_codigo: bool) -> String {
    let mut s = xml(&t.texto);
    if !em_codigo {
        s = s.replace('\n', "<br/>");
        if t.codigo {
            s = format!("<code>{s}</code>");
        }
    }
    if let (Some(c), None) = (t.cor, &t.link) {
        s = format!("<span style=\"color:#{:06x}\">{s}</span>", c & 0xFFFFFF);
    }
    for (vale, tag) in [(t.negrito, "strong"), (t.italico, "em"), (t.sublinhado, "u"), (t.riscado, "del")] {
        if vale {
            s = format!("<{tag}>{s}</{tag}>");
        }
    }
    match &t.link {
        Some(l) => format!("<a href=\"{}\">{s}</a>", xml(l)),
        None => s,
    }
}

// ---------- Leitura ----------

fn entidade(e: &str) -> Option<&'static str> {
    Some(match e {
        "amp" => "&", "lt" => "<", "gt" => ">", "quot" => "\"", "apos" => "'", "nbsp" => "\u{A0}", "copy" => "©", "reg" => "®",
        "trade" => "™", "hellip" => "…", "mdash" => "—", "ndash" => "–", "lsquo" => "‘", "rsquo" => "’", "ldquo" => "“",
        "rdquo" => "”", "laquo" => "«", "raquo" => "»", "bull" => "•", "middot" => "·", "deg" => "°", "plusmn" => "±",
        "times" => "×", "divide" => "÷", "frac12" => "½", "frac14" => "¼", "frac34" => "¾", "sup1" => "¹", "sup2" => "²",
        "sup3" => "³", "ordm" => "º", "ordf" => "ª", "sect" => "§", "para" => "¶", "euro" => "€", "pound" => "£", "yen" => "¥",
        "cent" => "¢", "micro" => "µ", "iquest" => "¿", "iexcl" => "¡", "szlig" => "ß", "aelig" => "æ", "AElig" => "Æ",
        "oslash" => "ø", "Oslash" => "Ø", "aring" => "å", "Aring" => "Å", "larr" => "←", "rarr" => "→", "uarr" => "↑",
        "darr" => "↓", "le" => "≤", "ge" => "≥", "ne" => "≠", "infin" => "∞", "asymp" => "≈", "sum" => "∑", "radic" => "√",
        "alpha" => "α", "beta" => "β", "gamma" => "γ", "delta" => "δ", "Delta" => "Δ", "pi" => "π", "sigma" => "σ",
        "phi" => "φ", "theta" => "θ", "lambda" => "λ", "mu" => "μ", "omega" => "ω", "Omega" => "Ω", "shy" | "zwnj" => "",
        "ensp" | "emsp" | "thinsp" => " ",
        _ => return None,
    })
}

/// Letra acentuada: "ccedil" é o c com cedilha.
fn acentuada(e: &str) -> Option<String> {
    let letra = e.chars().next()?;
    let sinal = match &e[letra.len_utf8()..] {
        "acute" => '\u{301}',
        "grave" => '\u{300}',
        "circ" => '\u{302}',
        "tilde" => '\u{303}',
        "uml" => '\u{308}',
        "cedil" => '\u{327}',
        _ => return None,
    };
    Some([letra, sinal].into_iter().nfc().collect())
}

/// Troca as entidades (`&amp;`, `&#233;`) pelas letras.
pub fn decodificar(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    re!("&(#[xX]?[0-9a-fA-F]+|[A-Za-z][A-Za-z0-9]*);").troca(s, |m| {
        let e = &m[1];
        let letra = if let Some(n) = e.strip_prefix("#x").or(e.strip_prefix("#X")) {
            u32::from_str_radix(n, 16).ok().filter(|n| *n > 0).and_then(char::from_u32).map(String::from)
        } else if let Some(n) = e.strip_prefix('#') {
            n.parse().ok().filter(|n| *n > 0).and_then(char::from_u32).map(String::from)
        } else {
            entidade(e).map(str::to_owned).or_else(|| acentuada(e))
        };
        letra.unwrap_or_else(|| m[0].to_owned())
    })
}

/// Atributos de uma marca, na ordem em que aparecem.
struct Atributos(Vec<(String, String)>);

impl Atributos {
    fn de(s: &str) -> Self {
        let r = re!(r#"([^\s="'<>/]+)\s*(?:=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?"#);
        Atributos(
            r.captures_iter(s)
                .filter_map(Result::ok)
                .map(|m| {
                    let v = (2..5).find_map(|i| m.get(i)).map_or("", |v| v.as_str());
                    (m[1].to_lowercase(), decodificar(v))
                })
                .collect(),
        )
    }

    fn pega(&self, n: &str) -> Option<&str> {
        self.0.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str())
    }

    /// O atributo style em minúsculas e sem espaços.
    fn css(&self) -> String {
        self.pega("style").unwrap_or("").to_lowercase().replace(' ', "")
    }

    fn alinhamento(&self, atual: Alinhar) -> Alinhar {
        let css = self.css();
        let v = self.pega("align").unwrap_or("").to_lowercase()
            + re!(r"text-align:(\w+)").grupos(&css).and_then(|m| m.get(1)).map_or("", |m| m.as_str());
        match v.as_str() {
            "" => atual,
            v if v.contains("center") => Alinhar::Centro,
            v if v.contains("right") => Alinhar::Direita,
            _ => Alinhar::Esquerda,
        }
    }
}

/// Só a tabela de fora vira tabela; as de dentro entram como texto da célula.
#[derive(Default)]
struct Aberta {
    linhas: Vec<Vec<Celula>>,
    cab: bool,
    vao: usize,
    guardada: Vec<Trecho>,
}

#[derive(Default)]
struct Leitor {
    b: Vec<Bloco>,
    pilha: Vec<(String, Trecho)>,
    linha: Vec<Trecho>,
    titulo: String,
    nivel: usize,
    alinhar: Alinhar,
    citacao: usize,
    pre: usize,
    listas: Vec<Lista>,
    novo_item: bool,
    inicia_lista: bool,
    tabelas: Vec<Aberta>,
}

impl Leitor {
    fn estilo(&self) -> Trecho {
        self.pilha.last().map(|x| x.1.clone()).unwrap_or_default()
    }

    /// Termina o parágrafo que estava aberto.
    fn fechar(&mut self) {
        if !self.tabelas.is_empty() {
            if self.linha.last().is_some_and(|t| !t.texto.ends_with('\n')) {
                self.linha.push(Trecho::novo("\n"));
            }
            return;
        }
        let l = std::mem::take(&mut self.linha);
        let mut trechos = if self.pre > 0 { compactar(l) } else { aparar(l) };
        if trechos.iter().all(|t| t.texto.trim().is_empty()) {
            return;
        }
        if self.nivel > 0 {
            trechos.iter_mut().for_each(|t| t.negrito = false);
        }
        self.b.push(Bloco::Paragrafo(Paragrafo {
            trechos: compactar(trechos),
            nivel: self.nivel,
            lista: self.listas.last().copied().filter(|_| self.nivel == 0 && self.novo_item),
            recuo: self.listas.len().saturating_sub(1).min(5),
            alinhar: self.alinhar,
            citacao: self.citacao > 0,
            codigo: self.pre > 0,
            inicia_lista: self.novo_item && self.inicia_lista,
        }));
        if self.novo_item {
            self.inicia_lista = false;
        }
        self.novo_item = false;
    }

    fn texto(&mut self, s: &str) {
        let d = decodificar(s);
        let e = self.estilo();
        if self.pre > 0 {
            self.linha.push(Trecho { codigo: true, ..e.com(d) });
            return;
        }
        let t = re!("[ \\t\\n\\r\\x0C]+").troca(&d, |_| " ".into());
        let solto = self.linha.last().is_none_or(|u| u.texto.ends_with([' ', '\n']));
        let t = if solto { t.trim_start_matches(' ') } else { &t };
        if !t.is_empty() {
            self.linha.push(e.com(t));
        }
    }

    fn abre_estilo(&mut self, tag: &str, a: &Atributos) {
        let mut n = self.estilo();
        match tag {
            "b" | "strong" => n.negrito = true,
            "i" | "em" | "cite" | "var" | "dfn" => n.italico = true,
            "u" | "ins" => n.sublinhado = true,
            "s" | "strike" | "del" => n.riscado = true,
            "code" | "kbd" | "samp" | "tt" => n.codigo = true,
            "a" => {
                let util = |h: &&str| !h.trim().is_empty() && !h.starts_with('#') && !h.to_lowercase().starts_with("javascript");
                if let Some(h) = a.pega("href").filter(util) {
                    n.link = Some(h.to_owned());
                }
            }
            _ => {}
        }
        let css = a.css();
        n.negrito |= re!("font-weight:(bold|[6-9]00)").tem(&css);
        n.italico |= css.contains("font-style:italic");
        if css.contains("line-through") {
            n.riscado = true;
        } else if css.contains("text-decoration:underline") {
            n.sublinhado = true;
        }
        let do_css = re!("(?:^|;)color:#([0-9a-f]{6})").grupos(&css).and_then(|m| m.get(1)).map(|m| m.as_str());
        let cor = do_css.or(a.pega("color").map(|c| c.trim_start_matches('#')).filter(|c| c.len() == 6));
        if let Some(c) = cor.and_then(|c| u32::from_str_radix(c, 16).ok()).filter(|c| *c != 0) {
            n.cor = Some(c);
        }
        self.pilha.push((tag.to_owned(), n));
    }

    fn fecha_tabela(&mut self) {
        let Some(t) = self.tabelas.pop() else { return };
        let ls: Vec<Vec<Celula>> = t.linhas.into_iter().filter(|l| l.iter().any(|c| !c.is_empty())).collect();
        if !self.tabelas.is_empty() {
            self.linha = t.guardada;
            for l in ls {
                for c in l {
                    self.linha.extend(c);
                    self.linha.push(Trecho::novo(" "));
                }
                self.linha.push(Trecho::novo("\n"));
            }
            return;
        }
        self.linha.clear();
        // Tabela de uma coluna só costuma ser moldura de página: vira parágrafos
        if ls.iter().all(|l| l.len() <= 1) {
            self.b.extend(ls.into_iter().flatten().map(|c| Bloco::Paragrafo(Paragrafo::novo(c))));
        } else {
            self.b.push(Bloco::Tabela(Tabela::nova(ls, t.cab)));
        }
    }

    fn figura(&mut self, a: &Atributos, imagem: Buscar) {
        let src = a.pega("src").or(a.pega("href")).unwrap_or("");
        let dados = if src.starts_with("data:") {
            let limpo: String = src.split_once("base64,").map_or("", |x| x.1).split_ascii_whitespace().collect();
            base64::engine::general_purpose::STANDARD_NO_PAD.decode(limpo.trim_end_matches('=')).ok()
        } else if src.starts_with("http:") || src.starts_with("https:") || src.is_empty() {
            None
        } else {
            imagem(src)
        };
        match dados.and_then(|d| figura_de(d, LARGURA_UTIL)).filter(|_| self.tabelas.is_empty()) {
            Some(f) => {
                self.fechar();
                self.b.push(Bloco::Figura(f));
            }
            None => {
                if let Some(t) = a.pega("alt").filter(|t| !t.trim().is_empty()) {
                    self.linha.push(self.estilo().com(t));
                }
            }
        }
    }

    fn marca(&mut self, tag: &str, fecha: bool, vazia: bool, a: &Atributos, imagem: Buscar) {
        match tag {
            "b" | "strong" | "i" | "em" | "cite" | "var" | "dfn" | "u" | "ins" | "s" | "strike" | "del" | "code" | "kbd" | "samp"
            | "tt" | "span" | "font" | "a" | "mark" | "small" | "sub" | "sup" => {
                if !fecha {
                    if !vazia {
                        self.abre_estilo(tag, a);
                    }
                } else if let Some(k) = self.pilha.iter().rposition(|x| x.0 == tag) {
                    self.pilha.remove(k);
                }
            }
            "br" => self.linha.push(self.estilo().com("\n")),
            "hr" => {
                self.fechar();
                if self.tabelas.is_empty() {
                    self.b.push(Bloco::Regua);
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.fechar();
                self.nivel = if fecha { 0 } else { (tag.as_bytes()[1] - b'0') as usize };
                self.alinhar = if fecha { Alinhar::Esquerda } else { a.alinhamento(Alinhar::Esquerda) };
            }
            "p" | "div" | "section" | "article" | "header" | "footer" | "main" | "nav" | "aside" | "address" | "figure"
            | "figcaption" | "body" | "html" | "center" | "fieldset" | "form" | "dl" | "dt" | "dd" => {
                self.fechar();
                self.alinhar = match tag {
                    _ if fecha => Alinhar::Esquerda,
                    "center" => Alinhar::Centro,
                    "p" => a.alinhamento(self.alinhar),
                    _ => a.alinhamento(Alinhar::Esquerda),
                };
            }
            "blockquote" => {
                self.fechar();
                self.citacao = if fecha { self.citacao.saturating_sub(1) } else { self.citacao + 1 };
            }
            "pre" => {
                if fecha {
                    if let Some(u) = self.linha.last_mut() {
                        u.texto.truncate(u.texto.trim_end_matches('\n').len());
                    }
                    self.fechar();
                    self.pre = self.pre.saturating_sub(1);
                } else {
                    self.fechar();
                    self.pre += 1;
                }
            }
            "ul" | "ol" => {
                self.fechar();
                self.novo_item = false;
                if fecha {
                    self.listas.pop();
                } else {
                    self.listas.push(if tag == "ol" { Lista::Numero } else { Lista::Marcador });
                    self.inicia_lista |= tag == "ol" && self.listas.len() == 1;
                }
            }
            "li" => {
                self.fechar();
                self.novo_item = !fecha;
            }
            "table" if !fecha => {
                self.fechar();
                let guardada = std::mem::take(&mut self.linha);
                self.tabelas.push(Aberta { guardada, ..Default::default() });
            }
            "table" => self.fecha_tabela(),
            "tr" if !fecha => {
                if let Some(t) = self.tabelas.last_mut() {
                    t.linhas.push(Vec::new());
                }
            }
            "td" | "th" => {
                let Some(t) = self.tabelas.last_mut() else { return };
                let l = std::mem::take(&mut self.linha);
                if fecha {
                    if let Some(u) = t.linhas.last_mut() {
                        u.push(aparar(l));
                        u.resize(u.len() + t.vao, Vec::new());
                    }
                } else {
                    t.vao = a.pega("colspan").and_then(|c| c.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, 51) - 1;
                    if t.linhas.is_empty() {
                        t.linhas.push(Vec::new());
                    }
                    t.cab |= tag == "th" && t.linhas.len() == 1;
                }
            }
            "img" | "image" if !fecha => self.figura(a, imagem),
            _ => {}
        }
    }
}

/// Onde [o_que] (em minúsculas, só ASCII) aparece a partir de [de], sem diferenciar maiúsculas.
fn achar_ascii(s: &str, o_que: &str, de: usize) -> Option<usize> {
    s.as_bytes()[de..].windows(o_que.len()).position(|w| w.eq_ignore_ascii_case(o_que.as_bytes())).map(|i| i + de)
}

/// Fim da marca que começa em [m], pulando ">" dentro de aspas.
fn fim_da_marca(h: &str, m: usize) -> Option<usize> {
    let b = h.as_bytes();
    let com_aspas = b[m + 1] != b'!';
    let mut aspas = 0;
    for (i, &c) in b.iter().enumerate().skip(m + 1) {
        match c {
            _ if aspas != 0 => {
                if c == aspas {
                    aspas = 0;
                }
            }
            b'"' | b'\'' if com_aspas => aspas = c,
            b'>' => return Some(i),
            _ => {}
        }
    }
    None
}

/// Lê uma página. [imagem] busca as figuras que não estão dentro dela.
pub fn ler(html: &str, imagem: Buscar) -> Doc {
    let mut l = Leitor::default();
    let mut i = 0;
    while i < html.len() {
        let Some(m) = html[i..].find('<').map(|x| x + i) else {
            l.texto(&html[i..]);
            break;
        };
        if m > i {
            l.texto(&html[i..m]);
        }
        let resto = &html[m..];
        if resto.starts_with("<!--") {
            i = resto.find("-->").map_or(html.len(), |f| m + f + 3);
            continue;
        }
        if let Some(r) = resto.strip_prefix("<![CDATA[") {
            let f = r.find("]]>");
            // O texto daqui não tem entidades: o "&" vale por ele mesmo
            l.texto(&r[..f.unwrap_or(r.len())].replace('&', "&amp;"));
            i = f.map_or(html.len(), |f| m + 9 + f + 3);
            continue;
        }
        if !resto[1..].starts_with(|c: char| c.is_ascii_alphabetic() || "/!?".contains(c)) {
            l.texto("<");
            i = m + 1;
            continue;
        }
        let Some(f) = fim_da_marca(html, m) else { break };
        let dentro = &html[m + 1..f];
        i = f + 1;
        if dentro.starts_with(['!', '?']) {
            continue;
        }
        let (fecha, vazia) = (dentro.starts_with('/'), dentro.ends_with('/'));
        let corpo = dentro.strip_prefix('/').unwrap_or(dentro);
        let n = corpo.find(|c: char| !(c.is_alphanumeric() || c == ':' || c == '-')).unwrap_or(corpo.len());
        let inteira = corpo[..n].to_lowercase();
        let tag = inteira.rsplit(':').next().unwrap_or("");
        if !fecha && matches!(tag, "script" | "style" | "svg" | "noscript" | "template" | "title") {
            if vazia {
                continue;
            }
            let e = achar_ascii(html, &format!("</{inteira}"), i);
            if tag == "title" && l.titulo.is_empty() {
                l.titulo = decodificar(&html[i..e.unwrap_or(html.len())]).split_whitespace().collect::<Vec<_>>().join(" ");
            }
            i = e.and_then(|e| html[e..].find('>').map(|x| e + x + 1)).unwrap_or(html.len());
            continue;
        }
        let a = if fecha { Atributos(Vec::new()) } else { Atributos::de(&corpo[n..]) };
        l.marca(tag, fecha, vazia, &a, &mut *imagem);
        if tag == "pre" && !fecha && html[i..].starts_with('\n') {
            i += 1;
        }
    }
    // Tabela que ficou sem fechar
    while !l.tabelas.is_empty() {
        if let Some(u) = l.tabelas.last_mut().and_then(|t| t.linhas.last_mut()) {
            let resto = aparar(std::mem::take(&mut l.linha));
            if !resto.is_empty() {
                u.push(resto);
            }
        }
        l.fecha_tabela();
    }
    l.fechar();
    Doc::com_titulo(l.b, l.titulo)
}
