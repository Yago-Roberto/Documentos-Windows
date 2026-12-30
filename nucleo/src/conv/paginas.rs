// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Reconstrói um documento editável a partir das letras soltas de um PDF: junta linhas em parágrafos, reconhece títulos
//! pelo tamanho, listas, colunas e tabelas, e tira cabeçalhos e rodapés repetidos.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use super::dados::numero;
use super::modelo::{Alinhar, Bloco, Celula, Doc, Figura, Lista, Paragrafo, Tabela, Trecho, aparar, compactar, cortar, juntar};
use super::{Achar, re};

/// Uma letra da página, na posição em que está desenhada (origem no alto à esquerda, em pontos).
#[derive(Debug, Clone)]
pub struct Letra {
    pub c: char,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub tamanho: f32,
    pub negrito: bool,
    pub italico: bool,
    pub mono: bool,
    pub cor: u32,
    pub link: Option<Arc<str>>,
}

impl Letra {
    fn branca(&self) -> bool {
        self.c.is_whitespace()
    }

    /// Espaço com o mesmo estilo, de [x0] a [x1].
    fn espaco(&self, c: char, x0: f32, x1: f32) -> Letra {
        Letra { c, x0, x1, link: None, ..self.clone() }
    }

    fn igual(&self, o: &Letra) -> bool {
        self.negrito == o.negrito
            && self.italico == o.italico
            && self.mono == o.mono
            && self.cor == o.cor
            && self.link == o.link
            && meio(self.tamanho) == meio(o.tamanho)
    }
}

/// Uma linha como o PDF a guarda. Numa tabela, cada célula costuma ser uma linha separada.
#[derive(Debug, Clone)]
pub struct LinhaPag {
    pub letras: Vec<Letra>,
    pub texto: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    /// O tamanho com mais letras.
    pub tamanho: f32,
}

impl LinhaPag {
    /// Nada se não houver letras.
    pub fn nova(letras: Vec<Letra>) -> Option<Self> {
        let primeira = letras.first()?;
        let (mut x0, mut y0, mut x1, mut y1) = (primeira.x0, primeira.y0, primeira.x1, primeira.y1);
        let mut conta: Vec<(f32, usize)> = Vec::new();
        for l in &letras {
            (x0, y0, x1, y1) = (x0.min(l.x0), y0.min(l.y0), x1.max(l.x1), y1.max(l.y1));
            if !l.branca() {
                match conta.iter_mut().find(|(t, _)| *t == l.tamanho) {
                    Some(c) => c.1 += 1,
                    None => conta.push((l.tamanho, 1)),
                }
            }
        }
        let tamanho = conta.iter().rev().max_by_key(|c| c.1).map_or(primeira.tamanho, |c| c.0);
        Some(LinhaPag { texto: letras.iter().map(|l| l.c).collect(), letras, x0, y0, x1, y1, tamanho })
    }

    fn alt(&self) -> f32 {
        self.y1 - self.y0
    }

    fn negrito(&self) -> bool {
        self.letras.iter().filter(|l| !l.branca()).all(|l| l.negrito)
    }
}

#[derive(Debug, Clone)]
pub struct FiguraPag {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub bytes: Vec<u8>,
    pub ext: &'static str,
}

impl FiguraPag {
    pub fn area(&self) -> f32 {
        (self.x1 - self.x0) * (self.y1 - self.y0)
    }

    fn bloco(&self) -> Bloco {
        Bloco::Figura(Figura { bytes: self.bytes.clone(), ext: self.ext, largura: self.x1 - self.x0, altura: self.y1 - self.y0 })
    }
}

#[derive(Debug, Clone, Default)]
pub struct PaginaLida {
    pub largura: f32,
    pub altura: f32,
    pub linhas: Vec<LinhaPag>,
    pub figuras: Vec<FiguraPag>,
    /// Parte da página ocupada pela maior imagem: perto de 1 numa digitalização.
    pub cobertura: f32,
}

/// Linha visual: uma ou mais células lado a lado.
struct Fileira(Vec<LinhaPag>);

impl Fileira {
    fn y0(&self) -> f32 {
        self.0.iter().map(|c| c.y0).fold(f32::MAX, f32::min)
    }
    fn y1(&self) -> f32 {
        self.0.iter().map(|c| c.y1).fold(f32::MIN, f32::max)
    }
    fn x0(&self) -> f32 {
        self.0.iter().map(|c| c.x0).fold(f32::MAX, f32::min)
    }
    fn x1(&self) -> f32 {
        self.0.iter().map(|c| c.x1).fold(f32::MIN, f32::max)
    }
    fn tamanho(&self) -> f32 {
        self.0.iter().map(|c| c.tamanho).fold(f32::MIN, f32::max)
    }

    /// As células numa linha só, separadas por tabulação.
    fn junta(&self) -> LinhaPag {
        if self.0.len() == 1 {
            return self.0[0].clone();
        }
        let mut l: Vec<Letra> = Vec::new();
        for c in &self.0 {
            if let Some(x) = l.last().map(|u| u.x1) {
                l.push(c.letras[0].espaco('\t', x, c.letras[0].x0));
            }
            l.extend(c.letras.iter().cloned());
        }
        LinhaPag::nova(l).unwrap_or_else(|| self.0[0].clone())
    }
}

/// Arredonda para meio ponto.
fn meio(t: f32) -> i32 {
    (t * 2.0).round() as i32
}

/// Início e tamanho, em letras, do marcador de lista no começo do texto.
fn marca(t: &str) -> Option<usize> {
    let bola = re!("^\\s*[•◦▪▫●○■□‣⁃∙·\u{F0B7}\u{F0A7}]\\s*");
    let traco = re!(r"^\s*[-–—]\s+(?=\S)");
    bola.grupos(t).or_else(|| traco.grupos(t)).map(|m| m[0].chars().count())
}

/// Texto que identifica uma linha de cabeçalho ou rodapé, com qualquer número trocado por "#".
fn chave(l: &LinhaPag) -> String {
    format!("{}@{}", re!("[0-9]+").troca(l.texto.trim(), |_| "#".into()), (l.y0 / 4.0).round())
}

/// Cabeçalhos e rodapés: a mesma linha, no mesmo lugar do alto ou do pé, na maioria das páginas.
fn repetidas(ps: &[PaginaLida]) -> HashSet<String> {
    let mut n: HashMap<String, usize> = HashMap::new();
    if ps.len() < 3 {
        return HashSet::new();
    }
    for p in ps {
        let borda = |l: &&LinhaPag| !l.texto.trim().is_empty() && (l.y1 < p.altura * 0.1 || l.y0 > p.altura * 0.9);
        for c in p.linhas.iter().filter(borda).map(chave).collect::<HashSet<_>>() {
            *n.entry(c).or_default() += 1;
        }
    }
    n.into_iter().filter(|(_, q)| *q >= 3 && *q * 2 >= ps.len()).map(|(c, _)| c).collect()
}

pub fn montar(paginas: &[PaginaLida], titulo: &str) -> Doc {
    let fora = repetidas(paginas);
    let mut conta: BTreeMap<i32, usize> = BTreeMap::new();
    for l in paginas.iter().flat_map(|p| &p.linhas).flat_map(|l| &l.letras).filter(|l| !l.branca()) {
        *conta.entry(meio(l.tamanho)).or_default() += 1;
    }
    let corpo = conta.iter().rev().max_by_key(|c| c.1).map_or(11.0, |c| *c.0 as f32 / 2.0);
    // Cada tamanho maior que o do corpo é um nível de título
    let grandes: Vec<f32> = conta.keys().rev().map(|k| *k as f32 / 2.0).filter(|t| *t >= corpo * 1.12 && *t >= corpo + 1.0).collect();
    let mut blocos: Vec<Bloco> = Vec::new();
    let mut titulos: HashSet<String> = HashSet::new();
    for p in paginas {
        let na_borda = |l: &LinhaPag| l.y1 < p.altura * 0.1 || l.y0 > p.altura * 0.9;
        let linhas: Vec<&LinhaPag> = p
            .linhas
            .iter()
            .filter(|l| {
                !l.texto.trim().is_empty()
                    && (!na_borda(l)
                        || !fora.contains(&chave(l))
                        // "Furo 1", "Furo 2": título no alto de cada página é conteúdo; só a repetição exata sai
                        || (grandes.last().is_some_and(|g| meio(l.tamanho) >= meio(*g)) && titulos.insert(l.texto.trim().to_owned())))
            })
            .collect();
        let letras: usize = linhas.iter().map(|l| l.letras.len()).sum();
        let figs: Vec<&FiguraPag> = p
            .figuras
            .iter()
            .filter(|f| {
                // Pontinhos e fios não interessam; fundo de página inteira só fica se a página não tiver texto
                f.x1 - f.x0 >= 12.0 && f.y1 - f.y0 >= 12.0 && !(f.area() > 0.8 * p.largura * p.altura && letras > 40)
            })
            .collect();
        let mut da_pagina: Vec<Bloco> = Vec::new();
        for r in regioes(&linhas, p.largura) {
            let daqui: Vec<&FiguraPag> = figs.iter().copied().filter(|f| dona(f, &linhas).is_some_and(|l| r.iter().any(|x| std::ptr::eq(*x, l)))).collect();
            let mut b = regiao(&r, corpo, &grandes, &daqui);
            emendar(&mut da_pagina, &mut b);
            da_pagina.extend(b);
        }
        // Página só de imagem
        if linhas.is_empty() {
            da_pagina.extend(figs.iter().map(|f| f.bloco()));
        }
        let quebra = match da_pagina.first() {
            None => continue,
            Some(Bloco::Figura(_)) => da_pagina.len() == 1,
            Some(Bloco::Paragrafo(p)) => p.nivel == 1,
            _ => false,
        };
        if !emendar(&mut blocos, &mut da_pagina) && !blocos.is_empty() && quebra {
            blocos.push(Bloco::QuebraPagina);
        }
        blocos.extend(da_pagina);
    }
    numerar(&mut blocos);
    let mut d = Doc::com_titulo(blocos, titulo.to_owned());
    d.titulo = d.titulo.chars().take(120).collect();
    if let Some(p) = paginas.first() {
        (d.largura, d.altura) = (p.largura, p.altura);
    }
    d
}

/// Junta o parágrafo cortado no fim de uma coluna ou página com a continuação dele.
fn emendar(antes: &mut [Bloco], depois: &mut Vec<Bloco>) -> bool {
    let (Some(Bloco::Paragrafo(a)), Some(Bloco::Paragrafo(d))) = (antes.last_mut(), depois.first()) else { return false };
    let t = a.texto();
    if a.nivel != 0 || d.nivel != 0 || d.lista.is_some() || a.alinhar != Alinhar::Esquerda || t.chars().count() < 60 {
        return false;
    }
    if t.trim_end().ends_with(['.', ':', ';', '!', '?']) || !d.texto().starts_with(char::is_lowercase) {
        return false;
    }
    a.trechos = ligar(std::mem::take(&mut a.trechos), d.trechos.clone());
    depois.remove(0);
    true
}

/// Uma sequência que começa em 1 e segue sem pular vira lista numerada de verdade.
fn numerar(b: &mut [Bloco]) {
    // Número do item e quantas letras ele ocupa
    let num = |x: Option<&Bloco>| match x {
        Some(Bloco::Paragrafo(p)) if p.nivel == 0 && p.lista.is_none() => {
            let t = p.texto();
            let m = re!(r"^([0-9]{1,3})[.)]\s+(?=\S)").grupos(&t)?;
            Some((m[1].parse::<usize>().ok()?, m[0].chars().count()))
        }
        _ => None,
    };
    let mut i = 0;
    while i < b.len() {
        if num(b.get(i)).map(|x| x.0) != Some(1) || num(b.get(i + 1)).map(|x| x.0) != Some(2) {
            i += 1;
            continue;
        }
        let mut n = 1;
        while let Some((_, k)) = num(b.get(i)).filter(|x| x.0 == n) {
            if let Bloco::Paragrafo(p) = &mut b[i] {
                p.trechos = cortar(std::mem::take(&mut p.trechos), k);
                p.lista = Some(Lista::Numero);
                p.inicia_lista = n == 1;
            }
            n += 1;
            i += 1;
        }
    }
}

/// A linha mais perto da figura.
fn dona<'a>(f: &FiguraPag, todas: &[&'a LinhaPag]) -> Option<&'a LinhaPag> {
    let dist = |l: &LinhaPag| (l.y0 - f.y1).max(f.y0 - l.y1).max(0.0) + 0.5 * (l.x0 - f.x1).max(f.x0 - l.x1).max(0.0);
    todas.iter().copied().min_by(|a, b| dist(a).total_cmp(&dist(b)))
}

/// Separa a página em regiões na ordem de leitura. Texto em duas colunas vira uma região por coluna.
fn regioes<'a>(ls: &[&'a LinhaPag], largura: f32) -> Vec<Vec<&'a LinhaPag>> {
    if ls.len() < 12 {
        return vec![ls.to_vec()];
    }
    let (mut melhor, mut menos) = (0.0, usize::MAX);
    let mut x = largura * 0.35;
    while x <= largura * 0.65 {
        let c = ls.iter().filter(|l| l.x0 < x - 2.0 && l.x1 > x + 2.0).count();
        if c < menos || (c == menos && (x - largura / 2.0).abs() < (melhor - largura / 2.0).abs()) {
            (menos, melhor) = (c, x);
        }
        x += 3.0;
    }
    let lado = |l: &LinhaPag| if l.x1 <= melhor + 2.0 { -1 } else if l.x0 >= melhor - 2.0 { 1 } else { 0 };
    let do_lado = |k: i32| ls.iter().copied().filter(|l| lado(l) == k).collect::<Vec<_>>();
    let (esq, dir, mut cruzam) = (do_lado(-1), do_lado(1), do_lado(0));
    let cheia = |l: &[&LinhaPag], w: f32| l.len() >= 6 && l.iter().filter(|x| x.x1 - x.x0 > w * 0.6).count() as f32 >= l.len() as f32 * 0.55;
    let x0 = ls.iter().map(|l| l.x0).fold(f32::MAX, f32::min);
    let x1 = ls.iter().map(|l| l.x1).fold(f32::MIN, f32::max);
    if menos as f32 > ls.len() as f32 * 0.2 || !cheia(&esq, melhor - x0) || !cheia(&dir, x1 - melhor) {
        return vec![ls.to_vec()];
    }
    // Linhas que atravessam o meio dividem a página em faixas
    cruzam.sort_by(|a, b| a.y0.total_cmp(&b.y0));
    let mut r = Vec::new();
    let mut pend = Vec::new();
    let mut y = f32::MIN;
    for i in 0..=cruzam.len() {
        let c = cruzam.get(i).map_or(f32::MAX, |l| l.y0);
        let faixa = |l: &[&'a LinhaPag]| l.iter().copied().filter(|x| x.y0 >= y && x.y0 < c).collect::<Vec<_>>();
        let (e, d) = (faixa(&esq), faixa(&dir));
        if !e.is_empty() || !d.is_empty() {
            r.extend([std::mem::take(&mut pend), e, d].into_iter().filter(|x| !x.is_empty()));
        }
        if let Some(l) = cruzam.get(i) {
            pend.push(*l);
            y = c;
        }
    }
    if !pend.is_empty() {
        r.push(pend);
    }
    r
}

fn regiao(ls: &[&LinhaPag], corpo: f32, grandes: &[f32], figs: &[&FiguraPag]) -> Vec<Bloco> {
    if ls.is_empty() {
        return Vec::new();
    }
    let mut ord = ls.to_vec();
    ord.sort_by(|a, b| (a.y0 + a.y1).total_cmp(&(b.y0 + b.y1)));
    let mut fil: Vec<Fileira> = Vec::new();
    for l in ord {
        match fil.last_mut() {
            Some(u) if u.y1().min(l.y1) - u.y0().max(l.y0) > 0.55 * (u.y1() - u.y0()).min(l.alt()) => u.0.push(l.clone()),
            _ => fil.push(Fileira(vec![l.clone()])),
        }
    }
    fil.iter_mut().for_each(juntar_pedacos);
    let esq = ls.iter().map(|l| l.x0).fold(f32::MAX, f32::min);
    let dir = ls.iter().map(|l| l.x1).fold(f32::MIN, f32::max);
    let mut saida: Vec<(f32, Bloco)> = Vec::new();
    let mut i = 0;
    while i < fil.len() {
        let fim = fim_tabela(&fil, i);
        if let Some(t) = (fim > i + 1).then(|| tabela(&fil[i..fim])).flatten() {
            saida.push((fil[i].y0(), Bloco::Tabela(t)));
            i = fim;
        } else {
            let (p, fim) = paragrafo(&fil, i, esq, dir, corpo, grandes);
            if let Some(p) = p {
                saida.push((fil[i].y0(), Bloco::Paragrafo(p)));
            }
            i = fim;
        }
    }
    saida.extend(figs.iter().map(|f| (f.y0, f.bloco())));
    saida.sort_by(|a, b| a.0.total_cmp(&b.0));
    saida.into_iter().map(|x| x.1).collect()
}

/// Pedaços da mesma frase voltam a ser um só; o que fica separado por um vão largo é célula.
fn juntar_pedacos(f: &mut Fileira) {
    let mut c: Vec<LinhaPag> = f.0.drain(..).flat_map(dividir).collect();
    c.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    for x in c {
        let n = f.0.len();
        let Some(u) = f.0.last_mut() else {
            f.0.push(x);
            continue;
        };
        let vao = x.x0 - u.x1;
        let so_marca = marca(&u.texto) == Some(u.texto.chars().count()) || re!(r"^\s*([0-9]{1,3}(\.[0-9]+)*[.)]|[-–])\s*$").tem(&u.texto);
        let inicio_lista = n == 1 && so_marca && vao < 40.0;
        if vao >= x.tamanho && !inicio_lista {
            f.0.push(x);
            continue;
        }
        let mut l = std::mem::take(&mut u.letras);
        if let Some(e) = l.last().filter(|_| vao > x.tamanho * 0.12 || inicio_lista).map(|e| e.espaco(' ', e.x1, x.x0)) {
            l.push(e);
        }
        l.extend(x.letras);
        if let Some(nova) = LinhaPag::nova(l) {
            *u = nova;
        }
    }
}

/// Quebra uma linha onde há um vão largo: alguns PDFs guardam a fileira inteira da tabela numa linha só.
fn dividir(l: LinhaPag) -> Vec<LinhaPag> {
    let mut r: Vec<Vec<Letra>> = vec![Vec::new()];
    let mut ult: Option<f32> = None;
    for c in l.letras {
        let n = r.len() - 1;
        if !c.branca() {
            if ult.is_some_and(|u| c.x0 - u > l.tamanho * 1.6) {
                r.push(Vec::new());
            }
            ult = Some(c.x1);
        } else if r[n].is_empty() {
            continue;
        }
        let n = r.len() - 1;
        r[n].push(c);
    }
    for p in &mut r {
        while p.last().is_some_and(Letra::branca) {
            p.pop();
        }
    }
    r.into_iter().filter_map(LinhaPag::nova).collect()
}

fn fim_tabela(f: &[Fileira], de: usize) -> usize {
    if f[de].0.len() < 2 {
        return de;
    }
    let depois_da_primeira = |k: usize| f[k].x0() > f[de].0[0].x1;
    let mut k = de + 1;
    let mut ultima = de + 1;
    while k < f.len() {
        let vao = f[k].y0() - f[k - 1].y1();
        if vao > f[k].tamanho().max(f[k - 1].tamanho()) * 2.4 {
            break;
        }
        if f[k].0.len() >= 2 {
            ultima = k + 1;
        } else {
            // Uma fileira com uma célula só continua a tabela se for resto de uma célula de cima
            let resto = vao < f[k].tamanho() * 0.7 && depois_da_primeira(k) && k + 1 - ultima <= 3;
            let curta = f[k].x1() - f[k].x0() < (f[de].x1() - f[de].x0()) * 0.35 && f.get(k + 1).is_some_and(|x| x.0.len() >= 2);
            if !resto && !curta {
                break;
            }
        }
        k += 1;
    }
    // As células soltas no fim, logo abaixo da última fileira, ainda são dela
    while ultima < f.len()
        && f[ultima].0.len() == 1
        && depois_da_primeira(ultima)
        && f[ultima].y0() - f[ultima - 1].y1() < f[ultima].tamanho() * 0.5
    {
        ultima += 1;
    }
    ultima
}

fn tabela(f: &[Fileira]) -> Option<Tabela> {
    // Colunas: faixas de x em que as células das várias fileiras se sobrepõem. As fileiras com mais células mandam.
    let max = f.iter().map(|r| r.0.len()).max()?;
    let mut guia: Vec<&LinhaPag> = f.iter().filter(|r| r.0.len() == max).flat_map(|r| &r.0).collect();
    guia.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    let mut cols: Vec<(f32, f32)> = Vec::new();
    for c in guia {
        match cols.last_mut() {
            Some(u) if c.x0 < u.1 - 1.0 => u.1 = u.1.max(c.x1),
            _ => cols.push((c.x0, c.x1)),
        }
    }
    if cols.len() < 2 || cols.len() < max || f.iter().filter(|r| r.0.len() >= 2).count() < 2 {
        return None;
    }
    // Texto corrido em dois lados não é tabela
    if cols.len() == 2 && f.iter().all(|r| r.0.len() == 2 && r.0.iter().all(|c| c.texto.chars().count() > 45)) {
        return None;
    }
    let mut linhas: Vec<Vec<Celula>> = Vec::new();
    let mut antes: Option<&Fileira> = None;
    for r in f {
        // Célula cheia na fileira de cima, no mesmo começo de linha
        let cheia = |a: &Fileira, c: &LinhaPag| {
            a.0.iter().any(|u| {
                (u.x0 - c.x0).abs() < 3.0
                    && u.texto.chars().count() > 12
                    && cols.iter().find(|k| u.x0 >= k.0 - 1.0 && u.x1 <= k.1 + 1.0).is_some_and(|k| u.x1 - k.0 > (k.1 - k.0) * 0.85)
            })
        };
        // Resto da fileira de cima: sem a primeira coluna, ou uma célula cheia que continua em minúscula
        let continua = antes.filter(|a| r.y0() - a.y1() < r.tamanho() * 0.45).is_some_and(|a| {
            (r.0.len() < cols.len() && r.0[0].x0 > cols[0].1)
                || r.0.iter().any(|c| c.texto.trim_start().starts_with(char::is_lowercase) && cheia(a, c))
        });
        if !continua {
            linhas.push(vec![Vec::new(); cols.len()]);
        }
        for c in &r.0 {
            let sobra = |k: &(f32, f32)| c.x1.min(k.1) - c.x0.max(k.0);
            let k = (0..cols.len()).rev().max_by(|a, b| sobra(&cols[*a]).total_cmp(&sobra(&cols[*b]))).unwrap_or(0);
            if let Some(cel) = linhas.last_mut().map(|l| &mut l[k]) {
                if !cel.is_empty() {
                    cel.push(Trecho::novo(" "));
                }
                cel.extend(trechos(c, false));
            }
        }
        antes = Some(r);
    }
    let linhas: Vec<Vec<Celula>> = linhas.into_iter().map(|l| l.into_iter().map(aparar).collect()).collect();
    let com_numero = |l: &Vec<Celula>| l.iter().any(|c| numero(&juntar(c)).is_some());
    let cabecalho = f[0].0.iter().all(LinhaPag::negrito) || (!com_numero(&linhas[0]) && linhas[1..].iter().any(com_numero));
    Some(Tabela::nova(linhas, cabecalho))
}

/// Junta as letras de mesmo estilo. Fora de tabela, guarda também o tamanho da fonte.
fn trechos(l: &LinhaPag, com_tamanho: bool) -> Vec<Trecho> {
    let pronto = |c: &Letra, texto: String| {
        // Texto quase preto fica com a cor normal, para seguir o tema de quem abre
        let escuro = c.cor.to_be_bytes()[1..].iter().all(|v| *v < 60);
        let t = meio(c.tamanho) as f32 / 2.0;
        Trecho {
            negrito: c.negrito,
            italico: c.italico,
            codigo: c.mono,
            link: c.link.as_deref().map(str::to_owned),
            cor: (!escuro && c.link.is_none()).then_some(c.cor & 0xFFFFFF),
            tamanho: (com_tamanho && (t - 11.0).abs() >= 0.5).then_some(t),
            ..Trecho::novo(texto)
        }
    };
    let mut r = Vec::new();
    let mut s = String::new();
    let mut refe = &l.letras[0];
    for c in &l.letras {
        if !c.branca() && !refe.igual(c) {
            r.push(pronto(refe, std::mem::take(&mut s)));
            refe = c;
        }
        match c.c {
            '\u{FB00}' => s.push_str("ff"),
            '\u{FB01}' => s.push_str("fi"),
            '\u{FB02}' => s.push_str("fl"),
            '\u{FB03}' => s.push_str("ffi"),
            '\u{FB04}' => s.push_str("ffl"),
            '\u{AD}' => s.push('-'),
            '\u{A0}' => s.push(' '),
            c => s.push(c),
        }
    }
    r.push(pronto(refe, s));
    compactar(r)
}

/// Junta duas linhas do mesmo parágrafo, com um espaço ou refazendo a palavra cortada.
fn ligar(mut a: Vec<Trecho>, b: Vec<Trecho>) -> Vec<Trecho> {
    if let Some(u) = a.last_mut() {
        u.texto.truncate(u.texto.trim_end().len());
        // Palavra cortada no fim da linha: "constru-" + "ção"
        let sem = u.texto.strip_suffix(['-', '\u{2010}']).filter(|t| t.ends_with(char::is_alphabetic)).map(str::len);
        match sem.filter(|_| b.first().is_some_and(|t| t.texto.trim_start().starts_with(char::is_lowercase))) {
            Some(n) => u.texto.truncate(n),
            None => u.texto.push(' '),
        }
    }
    a.extend(b);
    compactar(a)
}

/// O parágrafo que começa na fileira [de] e a primeira fileira depois dele.
fn paragrafo(f: &[Fileira], de: usize, esq: f32, dir: f32, corpo: f32, grandes: &[f32]) -> (Option<Paragrafo>, usize) {
    let l0 = f[de].junta();
    let t0 = l0.texto.trim();
    let tam = meio(l0.tamanho) as f32 / 2.0;
    let tem_marca = marca(&l0.texto).is_some();
    let largo = dir - esq;
    let vao_abaixo = f.get(de + 1).map(|x| (x.junta().negrito(), x.y0() - f[de].y1()));
    let nivel = if tem_marca || t0.chars().count() > 200 || !t0.contains(char::is_alphabetic) {
        0
    } else if let Some(k) = grandes.iter().position(|g| (g - tam).abs() < 0.3) {
        (k + 1).min(4)
    } else if l0.negrito()
        && t0.chars().count() < 90
        && !t0.ends_with(['.', ';', ','])
        && tam >= corpo - 0.2
        && l0.x1 < dir - largo * 0.12
        && vao_abaixo.is_none_or(|(negrito, vao)| !negrito || vao > tam * 0.6)
    {
        (grandes.len() + 1).clamp(2, 5)
    } else {
        0
    };
    let no_centro = |l: &LinhaPag| ((l.x0 + l.x1) / 2.0 - (esq + dir) / 2.0).abs() < 5.0;
    let centro = no_centro(&l0) && l0.x0 - esq > largo * 0.12;
    let mut tr = trechos(&l0, true);
    let mut ultimo = l0.clone();
    let mut k = de + 1;
    while k < f.len() && f[k].0.len() == 1 && f[k - 1].0.len() == 1 {
        let l = &f[k].0[0];
        let vao = f[k].y0() - f[k - 1].y1();
        if (meio(l.tamanho) as f32 / 2.0 - tam).abs() > 0.6 || vao > tam * 0.75 || vao < -tam || marca(&l.texto).is_some() {
            break;
        }
        let numerado = re!(r"^\s*([0-9]{1,3}(\.[0-9]{1,3})*[.)]?|[a-zA-Z][.)])\s+\S").tem(&l.texto);
        if numerado && ultimo.x1 < dir - largo * 0.1 {
            break;
        }
        if nivel > 0 {
            if l.negrito() != l0.negrito() || vao > tam * 0.6 {
                break;
            }
        } else {
            // Linha curta termina o parágrafo; recuo na primeira linha começa outro
            let palavra = l.texto.trim().split(' ').next().map_or(0, |p| p.chars().count()) as f32 * tam * 0.5;
            if (!centro && ultimo.x1 + palavra < dir - largo * 0.06)
                || (!tem_marca && l.x0 > ultimo.x0 + tam * 0.9 && k > de + 1)
                || (centro && !no_centro(l))
                || (l0.negrito() && !l.negrito() && ultimo.texto.trim().ends_with(['.', ':']))
            {
                break;
            }
        }
        tr = ligar(tr, trechos(l, true));
        ultimo = l.clone();
        k += 1;
    }
    let mut ts = aparar(tr);
    // O marcador vira item de lista de verdade
    if let Some(n) = marca(&juntar(&ts)).filter(|_| tem_marca) {
        ts = aparar(cortar(ts, n));
    }
    if ts.is_empty() {
        return (None, k);
    }
    if nivel > 0 {
        ts.iter_mut().for_each(|t| (t.negrito, t.tamanho) = (false, None));
        ts = compactar(ts);
    }
    let alinhar = if centro {
        Alinhar::Centro
    } else if l0.x1 > dir - 3.0 && l0.x0 > esq + largo * 0.45 && k == de + 1 {
        Alinhar::Direita
    } else {
        Alinhar::Esquerda
    };
    let p = Paragrafo {
        nivel,
        lista: tem_marca.then_some(Lista::Marcador),
        recuo: if tem_marca { (((l0.x0 - esq) / 18.0) as usize).min(4) } else { 0 },
        alinhar,
        ..Paragrafo::novo(ts)
    };
    (Some(p), k)
}
