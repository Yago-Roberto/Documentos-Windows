// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Lê e grava dados em tabela: CSV, TSV, JSON e XLSX.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::modelo::{Bloco, Doc, Tabela, Trecho, xml};
use super::texto::quebras;
use super::{Achar, re};
use crate::{Erro, aviso};

/// Células em texto, linha por linha.
pub type Linhas = Vec<Vec<String>>;

/// Uma planilha simples: nome e células em texto.
#[derive(Debug, Clone, PartialEq)]
pub struct Folha {
    pub nome: String,
    pub linhas: Linhas,
}

// ---------- CSV ----------

/// Separador escrito na primeira linha ("sep=;"), como o Excel faz.
fn sep_escrito(linha: &str) -> Option<char> {
    let mut c = linha.trim().strip_prefix("sep=")?.chars();
    let s = c.next()?;
    c.next().is_none().then_some(s)
}

/// Separador mais provável: o que aparece o mesmo número de vezes (fora de aspas) nas primeiras linhas.
pub fn separador(t: &str) -> char {
    let amostra: Vec<&str> = t.lines().filter(|l| !l.trim().is_empty()).take(20).collect();
    let Some(primeira) = amostra.first() else { return ',' };
    if let Some(s) = sep_escrito(primeira) {
        return s;
    }
    let conta = |l: &str, c: char| {
        let mut aspas = false;
        l.chars()
            .filter(|x| {
                if *x == '"' {
                    aspas = !aspas;
                }
                *x == c && !aspas
            })
            .count()
    };
    let nota = |c: char| {
        let n: Vec<usize> = amostra.iter().map(|l| conta(l, c)).collect();
        let vezes = |k: usize| n.iter().filter(|x| **x == k).count();
        let mut melhor = None;
        for &k in n.iter().filter(|k| **k > 0) {
            if melhor.is_none_or(|m| vezes(k) > vezes(m)) {
                melhor = Some(k);
            }
        }
        melhor.map_or(0.0, |k| vezes(k) as f64 / n.len() as f64 * 100.0 + k.min(50) as f64 * 0.1)
    };
    let mut r = (';', nota(';'));
    for c in ['\t', ',', '|'] {
        let n = nota(c);
        if n > r.1 {
            r = (c, n);
        }
    }
    r.0
}

pub fn ler_csv(texto: &str, sep: Option<char>) -> Linhas {
    let sep = sep.unwrap_or_else(|| separador(texto));
    let t = quebras(texto);
    let t = match t.split_once('\n') {
        Some((a, resto)) if sep_escrito(a).is_some() => resto,
        _ => &t,
    };
    let mut r = Vec::new();
    let mut linha: Vec<String> = Vec::new();
    let mut s = String::new();
    let mut aspas = false;
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        if aspas {
            if c != '"' {
                s.push(c);
            } else if it.peek() == Some(&'"') {
                s.push('"');
                it.next();
            } else {
                aspas = false;
            }
        } else if c == '"' && s.trim().is_empty() {
            s.clear();
            aspas = true;
        } else if c == sep {
            linha.push(std::mem::take(&mut s));
        } else if c == '\n' {
            linha.push(std::mem::take(&mut s));
            let l = std::mem::take(&mut linha);
            if l.len() > 1 || !l[0].is_empty() {
                r.push(l);
            }
        } else {
            s.push(c);
        }
    }
    if !s.is_empty() || !linha.is_empty() {
        linha.push(s);
        r.push(linha);
    }
    r
}

pub fn gravar_csv(l: &[Vec<String>], sep: char) -> String {
    let celula = |c: &String| {
        if c.contains([sep, '"', '\n', '\r']) { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.clone() }
    };
    l.iter().map(|x| x.iter().map(celula).collect::<Vec<_>>().join(&sep.to_string()) + "\r\n").collect()
}

// ---------- JSON ----------

/// Um valor JSON. O número fica como veio, para não perder casas decimais, e os campos ficam na ordem do arquivo.
enum Json {
    Nada,
    Logico(bool),
    Numero(String),
    Texto(String),
    Lista(Vec<Json>),
    Objeto(Vec<(String, Json)>),
}

struct LeitorJson {
    s: Vec<char>,
    i: usize,
}

impl LeitorJson {
    fn erro<T>(&self) -> Result<T, Erro> {
        aviso(format!("Este JSON tem um erro perto do caractere {}.", self.i + 1))
    }

    fn agora(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn pula(&mut self) {
        while self.agora().is_some_and(char::is_whitespace) {
            self.i += 1;
        }
    }

    fn valor(&mut self, nivel: usize) -> Result<Json, Erro> {
        if nivel > 200 {
            return self.erro();
        }
        self.pula();
        match self.agora() {
            None => self.erro(),
            Some('{') => {
                self.i += 1;
                let mut m: Vec<(String, Json)> = Vec::new();
                self.pula();
                if self.agora() == Some('}') {
                    self.i += 1;
                    return Ok(Json::Objeto(m));
                }
                loop {
                    self.pula();
                    if self.agora() != Some('"') {
                        return self.erro();
                    }
                    let k = self.texto()?;
                    self.pula();
                    if self.agora() != Some(':') {
                        return self.erro();
                    }
                    self.i += 1;
                    let v = self.valor(nivel + 1)?;
                    // Campo repetido: vale o último, no lugar do primeiro
                    match m.iter_mut().find(|(n, _)| *n == k) {
                        Some(x) => x.1 = v,
                        None => m.push((k, v)),
                    }
                    self.pula();
                    match self.agora() {
                        Some(',') => self.i += 1,
                        Some('}') => {
                            self.i += 1;
                            return Ok(Json::Objeto(m));
                        }
                        _ => return self.erro(),
                    }
                }
            }
            Some('[') => {
                self.i += 1;
                let mut l = Vec::new();
                self.pula();
                if self.agora() == Some(']') {
                    self.i += 1;
                    return Ok(Json::Lista(l));
                }
                loop {
                    l.push(self.valor(nivel + 1)?);
                    self.pula();
                    match self.agora() {
                        Some(',') => self.i += 1,
                        Some(']') => {
                            self.i += 1;
                            return Ok(Json::Lista(l));
                        }
                        _ => return self.erro(),
                    }
                }
            }
            Some('"') => Ok(Json::Texto(self.texto()?)),
            Some(_) => {
                let a = self.i;
                while self.agora().is_some_and(|c| !",]}".contains(c) && !c.is_whitespace()) {
                    self.i += 1;
                }
                let t: String = self.s[a..self.i].iter().collect();
                match t.as_str() {
                    "true" => Ok(Json::Logico(true)),
                    "false" => Ok(Json::Logico(false)),
                    "null" => Ok(Json::Nada),
                    _ if re!(r"^-?[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?$").tem(&t) => Ok(Json::Numero(t)),
                    _ => {
                        self.i = a;
                        self.erro()
                    }
                }
            }
        }
    }

    fn unidade(&mut self) -> Result<u32, Erro> {
        let h: String = self.s.iter().skip(self.i).take(4).collect();
        match u32::from_str_radix(&h, 16) {
            Ok(n) if h.len() == 4 && !h.starts_with('+') => {
                self.i += 4;
                Ok(n)
            }
            _ => self.erro(),
        }
    }

    fn texto(&mut self) -> Result<String, Erro> {
        self.i += 1;
        let mut r = String::new();
        loop {
            let Some(c) = self.agora() else { return self.erro() };
            self.i += 1;
            match c {
                '"' => return Ok(r),
                '\\' => {
                    let e = self.agora();
                    self.i += 1;
                    match e {
                        Some('n') => r.push('\n'),
                        Some('t') => r.push('\t'),
                        Some('r') => r.push('\r'),
                        Some('b') => r.push('\u{8}'),
                        Some('f') => r.push('\u{C}'),
                        Some(x @ ('"' | '\\' | '/')) => r.push(x),
                        Some('u') => {
                            let mut n = self.unidade()?;
                            // Letra fora do plano básico vem em duas metades
                            if (0xD800..0xDC00).contains(&n) && self.agora() == Some('\\') && self.s.get(self.i + 1) == Some(&'u') {
                                let volta = self.i;
                                self.i += 2;
                                let b = self.unidade()?;
                                if (0xDC00..0xE000).contains(&b) {
                                    n = 0x10000 + ((n - 0xD800) << 10) + (b - 0xDC00);
                                } else {
                                    self.i = volta;
                                }
                            }
                            r.push(char::from_u32(n).unwrap_or('\u{FFFD}'));
                        }
                        _ => return self.erro(),
                    }
                }
                _ => r.push(c),
            }
        }
    }
}

/// Lê o JSON como tabela, com os nomes dos campos na primeira linha.
pub fn ler_json(t: &str) -> Result<Linhas, Erro> {
    let mut p = LeitorJson { s: t.strip_prefix('\u{FEFF}').unwrap_or(t).chars().collect(), i: 0 };
    let raiz = p.valor(0)?;
    p.pula();
    if p.i < p.s.len() {
        return p.erro();
    }
    // Um objeto com uma lista de objetos dentro ({"dados":[...]}) também é uma tabela
    let de_objetos = |v: &Json| matches!(v, Json::Lista(l) if !l.is_empty() && l.iter().all(|x| matches!(x, Json::Objeto(_))));
    let lista = match raiz {
        Json::Lista(l) => l,
        Json::Objeto(m) if m.iter().filter(|(_, v)| de_objetos(v)).count() == 1 => {
            match m.into_iter().find(|(_, v)| de_objetos(v)) {
                Some((_, Json::Lista(l))) => l,
                _ => Vec::new(),
            }
        }
        x => vec![x],
    };
    if !lista.is_empty() && lista.iter().all(|x| matches!(x, Json::Lista(_))) {
        return Ok(lista.iter().map(|l| if let Json::Lista(l) = l { l.iter().map(simples).collect() } else { Vec::new() }).collect());
    }
    let mut cols: Vec<String> = Vec::new();
    let mut onde = std::collections::HashMap::new();
    let mut linhas: Vec<Vec<(usize, String)>> = Vec::new();
    for x in &lista {
        let mut l = Vec::new();
        achatar("", x, &mut l);
        linhas.push(
            l.into_iter()
                .map(|(k, v)| {
                    let i = *onde.entry(k.clone()).or_insert_with(|| {
                        cols.push(k);
                        cols.len() - 1
                    });
                    (i, v)
                })
                .collect(),
        );
    }
    let mut r = vec![cols.iter().map(|c| if c.is_empty() { "valor".to_owned() } else { c.clone() }).collect::<Vec<_>>()];
    for l in linhas {
        let mut x = vec![String::new(); cols.len()];
        for (i, v) in l {
            x[i] = v;
        }
        r.push(x);
    }
    Ok(r)
}

fn achatar(pre: &str, v: &Json, r: &mut Vec<(String, String)>) {
    match v {
        Json::Objeto(m) if !m.is_empty() => {
            for (k, x) in m {
                achatar(&if pre.is_empty() { k.clone() } else { format!("{pre}.{k}") }, x, r);
            }
        }
        _ => r.push((pre.to_owned(), simples(v))),
    }
}

fn simples(v: &Json) -> String {
    match v {
        Json::Nada => String::new(),
        Json::Texto(t) => t.clone(),
        Json::Lista(l) if !l.iter().any(|x| matches!(x, Json::Objeto(_) | Json::Lista(_))) => {
            l.iter().map(simples).collect::<Vec<_>>().join(", ")
        }
        _ => json(v),
    }
}

fn aspas(s: &str) -> String {
    let mut r = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => r.push_str("\\\""),
            '\\' => r.push_str("\\\\"),
            '\n' => r.push_str("\\n"),
            '\r' => r.push_str("\\r"),
            '\t' => r.push_str("\\t"),
            c if c < ' ' => r.push_str(&format!("\\u{:04x}", c as u32)),
            c => r.push(c),
        }
    }
    r.push('"');
    r
}

fn json(v: &Json) -> String {
    match v {
        Json::Nada => "null".into(),
        Json::Logico(b) => b.to_string(),
        Json::Numero(n) => n.clone(),
        Json::Texto(t) => aspas(t),
        Json::Lista(l) => format!("[{}]", l.iter().map(json).collect::<Vec<_>>().join(",")),
        Json::Objeto(m) => format!("{{{}}}", m.iter().map(|(k, x)| aspas(k) + ":" + &json(x)).collect::<Vec<_>>().join(",")),
    }
}

/// Lista de objetos, com a primeira linha como nomes dos campos.
pub fn gravar_json(l: &[Vec<String>]) -> String {
    let Some(primeira) = l.first() else { return "[]\n".into() };
    let n = l.iter().map(Vec::len).max().unwrap_or(0);
    let mut cab: Vec<String> = Vec::new();
    for i in 0..n {
        let base = primeira.get(i).map(|x| x.trim()).filter(|x| !x.is_empty()).map_or_else(|| format!("coluna{}", i + 1), str::to_owned);
        let mut nome = base.clone();
        let mut k = 2;
        while cab.contains(&nome) {
            nome = format!("{base}_{k}");
            k += 1;
        }
        cab.push(nome);
    }
    let valor = |v: &str| match numero(v) {
        Some(n) => n,
        None if v.is_empty() => "null".into(),
        None if v == "true" || v == "false" => v.into(),
        None => aspas(v),
    };
    let objetos: Vec<String> = l[1..]
        .iter()
        .map(|x| {
            let c: Vec<String> = cab.iter().enumerate().map(|(i, k)| aspas(k) + ": " + &valor(x.get(i).map_or("", |v| v))).collect();
            format!("  {{{}}}", c.join(", "))
        })
        .collect();
    format!("[\n{}\n]\n", objetos.join(",\n"))
}

/// Número escrito em português (1.234,56) ou em inglês (1234.56), no formato 1234.56.
/// Devolve nada para o que deve continuar texto: códigos com zero à esquerda, telefones, datas.
pub fn numero(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() || t.chars().count() > 18 {
        return None;
    }
    if re!(r"^-?(0|[1-9][0-9]*)$").tem(t) {
        return (t.trim_start_matches('-').len() <= 15).then(|| t.to_owned());
    }
    if re!(r"^-?(0|[1-9][0-9]*),[0-9]+$").tem(t) {
        return Some(t.replace(',', "."));
    }
    if re!(r"^-?[1-9][0-9]{0,2}(\.[0-9]{3})+,[0-9]+$").tem(t) {
        return Some(t.replace('.', "").replace(',', "."));
    }
    if re!(r"^-?[1-9][0-9]{0,2}(,[0-9]{3})+\.[0-9]+$").tem(t) {
        return Some(t.replace(',', ""));
    }
    re!(r"^-?(0|[1-9][0-9]*)\.[0-9]+$").tem(t).then(|| t.to_owned())
}

// ---------- XLSX ----------

/// Nome da coluna: 0 é "A" e 26 é "AA".
pub fn coluna(i: usize) -> String {
    let mut n = i + 1;
    let mut r = Vec::new();
    while n > 0 {
        r.push((b'A' + ((n - 1) % 26) as u8) as char);
        n = (n - 1) / 26;
    }
    r.iter().rev().collect()
}

/// Põe um arquivo dentro do pacote.
pub(crate) fn por<W: Write + std::io::Seek>(z: &mut ZipWriter<W>, nome: &str, dados: impl AsRef<[u8]>) -> Result<(), Erro> {
    z.start_file(nome, SimpleFileOptions::default())?;
    z.write_all(dados.as_ref())?;
    Ok(())
}

pub(crate) const CAB: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const TIPO: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";

/// Nomes de planilha que o Excel aceita: sem certos sinais, com no máximo 31 letras e sem repetir.
fn nomes_de_folhas(folhas: &[Folha]) -> Vec<String> {
    let mut nomes: Vec<String> = Vec::new();
    for (i, f) in folhas.iter().enumerate() {
        let limpo = f.nome.replace(['\\', '/', '?', '*', '[', ']', ':'], " ");
        let base: String = limpo.trim().trim_matches('\'').chars().take(28).collect();
        let base = if base.is_empty() { format!("Planilha{}", i + 1) } else { base };
        let mut n = base.clone();
        let mut k = 2;
        while nomes.iter().any(|x| x.to_lowercase() == n.to_lowercase()) {
            let fim = format!(" {k}");
            n = base.chars().take(31 - fim.len()).collect::<String>() + &fim;
            k += 1;
        }
        nomes.push(n);
    }
    nomes
}

pub fn gravar_xlsx(folhas: &[Folha], destino: &Path) -> Result<(), Erro> {
    let ns = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let nomes = nomes_de_folhas(folhas);
    let mut z = ZipWriter::new(BufWriter::new(File::create(destino)?));
    let lista = |f: &dyn Fn(usize) -> String| (1..=folhas.len()).map(f).collect::<String>();
    por(&mut z, "[Content_Types].xml", format!("{CAB}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"{TIPO}.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"{TIPO}.styles+xml\"/>{}</Types>",
        lista(&|i| format!("<Override PartName=\"/xl/worksheets/sheet{i}.xml\" ContentType=\"{TIPO}.worksheet+xml\"/>"))))?;
    por(&mut z, "_rels/.rels", format!("{CAB}<Relationships xmlns=\"{RELS}\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"))?;
    por(&mut z, "xl/workbook.xml", format!("{CAB}<workbook xmlns=\"{ns}\" xmlns:r=\"{REL}\"><sheets>{}</sheets></workbook>",
        lista(&|i| format!("<sheet name=\"{}\" sheetId=\"{i}\" r:id=\"rId{i}\"/>", xml(&nomes[i - 1])))))?;
    por(&mut z, "xl/_rels/workbook.xml.rels", format!("{CAB}<Relationships xmlns=\"{RELS}\">{}<Relationship Id=\"rIdE\" Type=\"{REL}/styles\" Target=\"styles.xml\"/></Relationships>",
        lista(&|i| format!("<Relationship Id=\"rId{i}\" Type=\"{REL}/worksheet\" Target=\"worksheets/sheet{i}.xml\"/>"))))?;
    por(&mut z, "xl/styles.xml", format!("{CAB}<styleSheet xmlns=\"{ns}\"><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/></cellXfs></styleSheet>"))?;
    for (i, f) in folhas.iter().enumerate() {
        por(&mut z, &format!("xl/worksheets/sheet{}.xml", i + 1), folha_xml(f, ns))?;
    }
    z.finish()?.flush()?;
    Ok(())
}

fn folha_xml(f: &Folha, ns: &str) -> String {
    let mut s = format!("{CAB}<worksheet xmlns=\"{ns}\">");
    if f.linhas.len() > 1 {
        s.push_str("<sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews>");
    }
    let n = f.linhas.iter().map(Vec::len).max().unwrap_or(0).min(16_384);
    if n > 0 {
        s.push_str("<cols>");
        for c in 0..n {
            let maior = f.linhas.iter().take(500).filter_map(|l| l.get(c)).map(|v| v.chars().count()).max().unwrap_or(0);
            s.push_str(&format!("<col min=\"{0}\" max=\"{0}\" width=\"{1}\" customWidth=\"1\"/>", c + 1, (maior + 2).clamp(9, 60)));
        }
        s.push_str("</cols>");
    }
    s.push_str("<sheetData>");
    for (r, l) in f.linhas.iter().take(1_048_576).enumerate() {
        s.push_str(&format!("<row r=\"{}\">", r + 1));
        for (c, v) in l.iter().take(n).enumerate().filter(|(_, v)| !v.is_empty()) {
            let (onde, estilo) = (coluna(c) + &(r + 1).to_string(), if r == 0 { " s=\"1\"" } else { "" });
            match numero(v) {
                Some(x) => s.push_str(&format!("<c r=\"{onde}\"{estilo}><v>{x}</v></c>")),
                None => {
                    let t: String = v.chars().take(32_767).collect();
                    s.push_str(&format!("<c r=\"{onde}\"{estilo} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", xml(&t)));
                }
            }
        }
        s.push_str("</row>");
    }
    s.push_str("</sheetData></worksheet>");
    s
}

/// A tabela como documento.
pub fn para_doc(l: Linhas) -> Doc {
    if l.iter().all(Vec::is_empty) {
        return Doc::novo(Vec::new(), "");
    }
    let cabecalho = l.len() > 1;
    let linhas = l.into_iter().map(|x| x.into_iter().map(|c| vec![Trecho::novo(c)]).collect()).collect();
    Doc::novo(vec![Bloco::Tabela(Tabela::nova(linhas, cabecalho))], "")
}

/// Tabelas de um documento, uma por planilha.
pub fn tabelas_de(d: &Doc) -> Vec<Folha> {
    d.tabelas().enumerate().map(|(i, t)| Folha { nome: format!("Tabela {}", i + 1), linhas: t.textos() }).collect()
}
