// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Documento em memória, no meio do caminho entre um formato e outro.

/// Pedaço de texto com a mesma aparência.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Trecho {
    pub texto: String,
    pub negrito: bool,
    pub italico: bool,
    pub sublinhado: bool,
    pub riscado: bool,
    pub codigo: bool,
    pub link: Option<String>,
    /// Cor RGB, ou nada para a cor normal do texto.
    pub cor: Option<u32>,
    /// Tamanho em pontos, ou nada para o tamanho do estilo.
    pub tamanho: Option<f32>,
}

impl Trecho {
    pub fn novo(texto: impl Into<String>) -> Self {
        Trecho { texto: texto.into(), ..Default::default() }
    }

    /// O mesmo estilo com outro texto.
    pub fn com(&self, texto: impl Into<String>) -> Self {
        Trecho {
            texto: texto.into(),
            negrito: self.negrito,
            italico: self.italico,
            sublinhado: self.sublinhado,
            riscado: self.riscado,
            codigo: self.codigo,
            link: self.link.clone(),
            cor: self.cor,
            tamanho: self.tamanho,
        }
    }

    fn mesmo_estilo(&self, o: &Trecho) -> bool {
        self.negrito == o.negrito
            && self.italico == o.italico
            && self.sublinhado == o.sublinhado
            && self.riscado == o.riscado
            && self.codigo == o.codigo
            && self.link == o.link
            && self.cor == o.cor
            && self.tamanho == o.tamanho
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Alinhar {
    #[default]
    Esquerda,
    Centro,
    Direita,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lista {
    Marcador,
    Numero,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paragrafo {
    pub trechos: Vec<Trecho>,
    /// 0 é texto normal; de 1 a 6, título.
    pub nivel: usize,
    pub lista: Option<Lista>,
    pub recuo: usize,
    pub alinhar: Alinhar,
    pub citacao: bool,
    pub codigo: bool,
    /// Primeiro item de uma lista numerada nova.
    pub inicia_lista: bool,
}

impl Paragrafo {
    pub fn novo(trechos: Vec<Trecho>) -> Self {
        Paragrafo { trechos, ..Default::default() }
    }

    pub fn texto(&self) -> String {
        juntar(&self.trechos)
    }
}

/// Só o texto dos trechos, em seguida.
pub fn juntar(l: &[Trecho]) -> String {
    l.iter().map(|t| t.texto.as_str()).collect()
}

/// Trechos de uma célula.
pub type Celula = Vec<Trecho>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tabela {
    pub linhas: Vec<Vec<Celula>>,
    pub cabecalho: bool,
}

impl Tabela {
    /// Todas as linhas ficam com o mesmo número de células.
    pub fn nova(mut linhas: Vec<Vec<Celula>>, cabecalho: bool) -> Self {
        let n = linhas.iter().map(Vec::len).max().unwrap_or(0);
        linhas.iter_mut().for_each(|l| l.resize(n, Vec::new()));
        Tabela { linhas, cabecalho }
    }

    pub fn colunas(&self) -> usize {
        self.linhas.iter().map(Vec::len).max().unwrap_or(0)
    }

    pub fn textos(&self) -> Vec<Vec<String>> {
        self.linhas.iter().map(|l| l.iter().map(|c| juntar(c).trim().to_owned()).collect()).collect()
    }
}

/// Imagem com o tamanho em que aparece, em pontos.
#[derive(Debug, Clone, PartialEq)]
pub struct Figura {
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    pub largura: f32,
    pub altura: f32,
}

impl Figura {
    /// Tipo da imagem em arquivos HTML e EPUB.
    pub fn mime(&self) -> &'static str {
        match self.ext {
            "jpg" => "image/jpeg",
            "gif" => "image/gif",
            _ => "image/png",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Bloco {
    Paragrafo(Paragrafo),
    Tabela(Tabela),
    Figura(Figura),
    QuebraPagina,
    Regua,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    pub blocos: Vec<Bloco>,
    pub titulo: String,
    /// Folha, em pontos.
    pub largura: f32,
    pub altura: f32,
}

impl Doc {
    pub fn novo(blocos: Vec<Bloco>, titulo: impl Into<String>) -> Self {
        Doc { blocos, titulo: titulo.into(), largura: 595.0, altura: 842.0 }
    }

    /// Usa o primeiro título do texto quando [titulo] está vazio.
    pub(crate) fn com_titulo(blocos: Vec<Bloco>, titulo: String) -> Self {
        let mut d = Doc::novo(blocos, titulo);
        if d.titulo.is_empty() {
            let t = d.paragrafos().find(|p| p.nivel == 1).map(Paragrafo::texto);
            d.titulo = t.unwrap_or_default();
        }
        d
    }

    pub fn paragrafos(&self) -> impl Iterator<Item = &Paragrafo> {
        self.blocos.iter().filter_map(|b| if let Bloco::Paragrafo(p) = b { Some(p) } else { None })
    }

    pub fn tabelas(&self) -> impl Iterator<Item = &Tabela> {
        self.blocos.iter().filter_map(|b| if let Bloco::Tabela(t) = b { Some(t) } else { None })
    }
}

/// Junta trechos vizinhos com o mesmo estilo e tira os vazios.
pub fn compactar(l: impl IntoIterator<Item = Trecho>) -> Vec<Trecho> {
    let mut r: Vec<Trecho> = Vec::new();
    for t in l {
        if t.texto.is_empty() {
            continue;
        }
        match r.last_mut() {
            Some(u) if u.mesmo_estilo(&t) => u.texto.push_str(&t.texto),
            _ => r.push(t),
        }
    }
    r
}

/// [`compactar`] e tira o espaço das pontas.
pub fn aparar(l: impl IntoIterator<Item = Trecho>) -> Vec<Trecho> {
    let mut r = compactar(l);
    while r.last().is_some_and(|t| t.texto.trim().is_empty()) {
        r.pop();
    }
    let vazios = r.iter().take_while(|t| t.texto.trim().is_empty()).count();
    r.drain(..vazios);
    if let Some(t) = r.first_mut() {
        t.texto = t.texto.trim_start().to_owned();
    }
    if let Some(t) = r.last_mut() {
        t.texto.truncate(t.texto.trim_end().len());
    }
    r
}

/// Tira as primeiras [n] letras dos trechos.
pub(crate) fn cortar(l: Vec<Trecho>, mut n: usize) -> Vec<Trecho> {
    l.into_iter()
        .filter_map(|mut t| {
            if n > 0 {
                let k = n.min(t.texto.chars().count());
                n -= k;
                t.texto = t.texto.chars().skip(k).collect();
            }
            (!t.texto.is_empty()).then_some(t)
        })
        .collect()
}

/// Escapa texto para XML e tira os caracteres de controle que o XML 1.0 proíbe.
pub fn xml(s: &str) -> String {
    let mut r = String::with_capacity(s.len() + 16);
    for c in s.chars() {
        match c {
            '&' => r.push_str("&amp;"),
            '<' => r.push_str("&lt;"),
            '>' => r.push_str("&gt;"),
            '"' => r.push_str("&quot;"),
            '\t' | '\n' | '\r' => r.push(c),
            '\0'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}' => {}
            _ => r.push(c),
        }
    }
    r
}

/// Extensão de uma imagem pelos primeiros bytes, ou nada se não for um formato que o Word e os navegadores leem.
pub fn ext_imagem(b: &[u8]) -> Option<&'static str> {
    match b {
        [0x89, 0x50, _, _, _, _, _, _, ..] => Some("png"),
        [0xFF, 0xD8, _, _, _, _, _, _, ..] => Some("jpg"),
        [0x47, 0x49, _, _, _, _, _, _, ..] => Some("gif"),
        _ => None,
    }
}

/// Figura no tamanho natural (96 pixels por polegada), sem passar da largura útil da página.
pub fn figura_de(b: Vec<u8>, largura_max: f32) -> Option<Figura> {
    let ext = ext_imagem(&b)?;
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(&b)).with_guessed_format().ok()?.into_dimensions().ok()?;
    if w == 0 || h == 0 {
        return None;
    }
    let wp = w as f32 * 0.75;
    let k = if wp > largura_max { largura_max / wp } else { 1.0 };
    Some(Figura { bytes: b, ext, largura: wp * k, altura: h as f32 * 0.75 * k })
}

/// Largura útil de uma folha A4 com margem de 2,5 cm.
pub const LARGURA_UTIL: f32 = 451.0;
