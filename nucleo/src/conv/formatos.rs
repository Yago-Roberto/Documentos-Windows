// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Catálogo de formatos e as conversões que o app sabe fazer.

/// Família dos formatos de saída.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grupo {
    Documento,
    Tabela,
    Imagem,
    Legenda,
}

/// Um formato de saída. [cor] pinta o cartaz do resultado; o texto por cima é sempre branco.
#[derive(Debug, PartialEq, Eq)]
pub struct Fmt {
    pub id: &'static str,
    pub nome: &'static str,
    pub grupo: Grupo,
    pub cor: u32,
}

/// O que dá para fazer com cada tipo de arquivo de entrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Origem {
    Pdf,
    Livro,
    Epub,
    Imagem,
    /// Imagem que o MuPDF abre em páginas.
    ImagemMu,
    Texto,
    Markdown,
    Html,
    Tabela,
    Json,
    Legenda,
}

const fn f(id: &'static str, nome: &'static str, grupo: Grupo, cor: u32) -> Fmt {
    Fmt { id, nome, grupo, cor }
}

pub static TODOS: &[Fmt] = &[
    f("pdf", "PDF", Grupo::Documento, 0xC0392B),
    f("docx", "Word", Grupo::Documento, 0x2459B3),
    f("md", "Markdown", Grupo::Documento, 0x3B4252),
    f("html", "Página web", Grupo::Documento, 0xB4490F),
    f("epub", "Livro digital", Grupo::Documento, 0x6B3FA0),
    f("txt", "Texto puro", Grupo::Documento, 0x55606E),
    f("xlsx", "Excel", Grupo::Tabela, 0x1B7346),
    f("csv", "CSV", Grupo::Tabela, 0x00796B),
    f("json", "JSON", Grupo::Tabela, 0x7A5C00),
    f("jpg", "JPEG", Grupo::Imagem, 0xA83268),
    f("png", "PNG", Grupo::Imagem, 0x1D6FA5),
    f("webp", "WebP", Grupo::Imagem, 0x2A7F62),
    f("svg", "SVG", Grupo::Imagem, 0x9A5B00),
    f("srt", "SubRip", Grupo::Legenda, 0x4A5568),
    f("vtt", "WebVTT", Grupo::Legenda, 0x2C5282),
];

pub fn de(id: &str) -> Option<&'static Fmt> {
    TODOS.iter().find(|f| f.id == id)
}

/// Extensão em minúsculas, sem o ponto; vazia se não houver.
pub fn extensao(nome: &str) -> String {
    nome.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default()
}

/// Extensão sem as variações de escrita: .jpeg vira jpg e .htm vira html.
pub fn sigla(nome: &str) -> String {
    let e = extensao(nome);
    match e.as_str() {
        "jpeg" => "jpg".into(),
        "htm" | "xhtml" => "html".into(),
        "markdown" => "md".into(),
        "tiff" => "tif".into(),
        _ => e,
    }
}

pub fn origem(nome: &str) -> Option<Origem> {
    Some(match extensao(nome).as_str() {
        "pdf" | "xps" | "oxps" => Origem::Pdf,
        "epub" => Origem::Epub,
        "mobi" | "fb2" | "cbz" | "cbt" => Origem::Livro,
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "heic" | "heif" | "avif" => Origem::Imagem,
        "svg" => Origem::ImagemMu,
        "txt" | "log" => Origem::Texto,
        "md" | "markdown" => Origem::Markdown,
        "html" | "htm" | "xhtml" => Origem::Html,
        "csv" | "tsv" => Origem::Tabela,
        "json" => Origem::Json,
        "srt" | "vtt" => Origem::Legenda,
        _ => return None,
    })
}

/// Destinos de cada origem, do mais para o menos usado.
fn alvos_de(o: Origem) -> &'static str {
    match o {
        Origem::Pdf => "docx jpg txt xlsx png md html epub csv webp svg pdf",
        Origem::Epub => "pdf docx txt html md jpg png",
        Origem::Livro => "pdf jpg png txt docx epub html md",
        Origem::Imagem | Origem::ImagemMu => "pdf jpg png webp docx txt md xlsx",
        Origem::Texto => "pdf docx md html epub",
        Origem::Markdown => "pdf docx html epub txt",
        Origem::Html => "pdf docx md epub txt",
        Origem::Tabela => "xlsx pdf json html docx md csv",
        Origem::Json => "xlsx csv pdf html docx md",
        Origem::Legenda => "srt vtt txt pdf docx",
    }
}

/// Formatos para onde [nome] pode ir, do mais para o menos usado, sem o próprio formato.
pub fn alvos(nome: &str) -> Vec<&'static Fmt> {
    let propria = sigla(nome);
    origem(nome).map(|o| alvos_de(o).split(' ').filter(|x| *x != propria).filter_map(de).collect()).unwrap_or_default()
}

/// Formatos que servem para todos os arquivos escolhidos.
pub fn alvos_comuns<S: AsRef<str>>(nomes: &[S]) -> Vec<&'static Fmt> {
    let mut l = nomes.iter().map(|n| alvos(n.as_ref()));
    let Some(mut r) = l.next() else { return Vec::new() };
    for x in l {
        r.retain(|f| x.contains(f));
    }
    r
}

/// O alvo gera páginas como imagem, então a resolução importa.
pub fn usa_dpi(o: Option<Origem>, alvo: &str) -> bool {
    matches!(alvo, "jpg" | "png" | "webp") && o != Some(Origem::Imagem)
}

/// O alvo precisa do texto do arquivo, então páginas digitalizadas e fotos passam pelo reconhecimento.
pub fn usa_ocr(o: Option<Origem>, alvo: &str) -> bool {
    matches!(o, Some(Origem::Pdf | Origem::Livro | Origem::Imagem | Origem::ImagemMu))
        && matches!(alvo, "docx" | "txt" | "md" | "html" | "epub" | "xlsx" | "csv" | "json")
}

pub fn usa_qualidade(alvo: &str) -> bool {
    matches!(alvo, "jpg" | "webp")
}
