// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Seleção de texto numa página: que letra está sob o mouse, a palavra, o parágrafo e o texto para copiar.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::OnceLock;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::conv::re;

/// O texto em minúsculas e sem acentos, para comparar.
pub fn simples(t: &str) -> String {
    t.nfkd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase).collect()
}

/// Uma letra da página. [cantos]: alto esquerdo, alto direito, baixo esquerdo e baixo direito, em pontos.
#[derive(Debug, Clone)]
pub struct Letra {
    pub c: char,
    pub cantos: [f32; 8],
}

impl Letra {
    fn caixa(&self) -> Caixa {
        let c = &self.cantos;
        Caixa {
            x0: c[0].min(c[2]).min(c[4]).min(c[6]),
            y0: c[1].min(c[3]).min(c[5]).min(c[7]),
            x1: c[0].max(c[2]).max(c[4]).max(c[6]),
            y1: c[1].max(c[3]).max(c[5]).max(c[7]),
        }
    }
}

/// Letras de [inicio] até antes de [fim], escritas na direção ([dx], [dy]). [bloco] junta as linhas de um parágrafo ou coluna.
#[derive(Debug, Clone)]
pub struct LinhaTexto {
    pub inicio: usize,
    pub fim: usize,
    pub dx: f32,
    pub dy: f32,
    pub bloco: usize,
}

#[derive(Debug, Clone, Copy)]
struct Caixa {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

impl Caixa {
    fn ao_lado(&self, x: f32) -> f32 {
        (self.x0 - x).max(x - self.x1).max(0.0)
    }
    fn acima(&self, y: f32) -> f32 {
        (self.y0 - y).max(y - self.y1).max(0.0)
    }
    fn mais(self, o: Caixa) -> Caixa {
        Caixa { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
    fn alt(&self) -> f32 {
        self.y1 - self.y0
    }
}

/// O texto de uma página com o lugar de cada letra. As posições de seleção ficam entre as letras: a posição n é antes da
/// letra n.
pub struct TextoDaPagina {
    pub letras: Vec<Letra>,
    pub linhas: Vec<LinhaTexto>,
    caixas: Vec<Caixa>,
    /// Parágrafo ou coluna de cada linha.
    grupo: Vec<usize>,
    blocos: Vec<Caixa>,
    palavras: OnceLock<HashSet<String>>,
}

impl TextoDaPagina {
    /// Cada linha precisa ter pelo menos uma letra.
    pub fn novo(letras: Vec<Letra>, linhas: Vec<LinhaTexto>) -> Self {
        let caixas: Vec<Caixa> = linhas
            .iter()
            .map(|l| letras[l.inicio..l.fim].iter().map(Letra::caixa).reduce(Caixa::mais).unwrap_or(Caixa { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 }))
            .collect();
        // O MuPDF já separa em blocos, mas com entrelinha larga cada linha vira um; por isso, linhas alinhadas à esquerda,
        // da mesma altura e com o mesmo passo entram no mesmo grupo
        let mut grupo: Vec<usize> = Vec::with_capacity(linhas.len());
        for k in 0..linhas.len() {
            let Some(i) = k.checked_sub(1) else {
                grupo.push(0);
                continue;
            };
            let passo = (i > 0 && grupo[i] == grupo[i - 1]).then(|| caixas[i].y0 - caixas[i - 1].y0);
            let retas = linhas[i].dx > 0.99 && linhas[k].dx > 0.99;
            let junto = linhas[k].bloco == linhas[i].bloco || (retas && logo_abaixo(&caixas[i], &caixas[k], passo));
            grupo.push(if junto { grupo[i] } else { grupo[i] + 1 });
        }
        let mut blocos: Vec<Caixa> = Vec::new();
        for (g, c) in grupo.iter().zip(&caixas) {
            match blocos.get_mut(*g) {
                Some(b) => *b = b.mais(*c),
                None => blocos.push(*c),
            }
        }
        TextoDaPagina { letras, linhas, caixas, grupo, blocos, palavras: OnceLock::new() }
    }

    /// A linha mais perto. Primeiro vale a altura, para o vazio ao lado de uma linha curta ainda ser dela; para os lados
    /// conta a largura do bloco inteiro, para o mouse não pular para a outra coluna no vão entre dois parágrafos.
    fn linha_perto(&self, x: f32, y: f32) -> Option<usize> {
        let nota = |i: usize| 4.0 * self.caixas[i].acima(y) + self.blocos[self.grupo[i]].ao_lado(x).min(40.0);
        (0..self.linhas.len())
            .min_by(|a, b| nota(*a).total_cmp(&nota(*b)).then_with(|| self.caixas[*a].ao_lado(x).total_cmp(&self.caixas[*b].ao_lado(x))))
    }

    /// Meio da letra ao longo da linha.
    fn meio(&self, k: usize, l: &LinhaTexto) -> f32 {
        let c = &self.letras[k].cantos;
        ((c[4] + c[6]) * l.dx + (c[5] + c[7]) * l.dy) / 2.0
    }

    /// A posição entre letras mais perto do ponto, ou nada se a página não tem texto.
    pub fn posicao(&self, x: f32, y: f32) -> Option<usize> {
        let l = &self.linhas[self.linha_perto(x, y)?];
        let t = x * l.dx + y * l.dy;
        Some((l.inicio..l.fim).find(|k| t < self.meio(*k, l)).unwrap_or(l.fim))
    }

    /// Verdadeiro se o ponto está sobre o texto, com [folga] em volta. Decide o desenho do cursor.
    pub fn sobre_texto(&self, x: f32, y: f32, folga: f32) -> bool {
        self.linha_perto(x, y).is_some_and(|i| self.caixas[i].ao_lado(x) <= folga && self.caixas[i].acima(y) <= folga)
    }

    /// A palavra sob o ponto. Nada se não há texto ali.
    pub fn palavra(&self, x: f32, y: f32) -> Option<Range<usize>> {
        if !self.sobre_texto(x, y, 6.0) {
            return None;
        }
        let l = &self.linhas[self.linha_perto(x, y)?];
        let t = x * l.dx + y * l.dy;
        let dist = |k: &usize| (t - self.meio(*k, l)).abs();
        let branca = |k: usize| self.letras[k].c.is_whitespace();
        let k = (l.inicio..l.fim).filter(|k| !branca(*k)).min_by(|a, b| dist(a).total_cmp(&dist(b)))?;
        let tipo = self.da_palavra(k, l);
        let igual = |j: usize| !branca(j) && self.da_palavra(j, l) == tipo;
        let (mut a, mut z) = (k, k + 1);
        while a > l.inicio && igual(a - 1) {
            a -= 1;
        }
        while z < l.fim && igual(z) {
            z += 1;
        }
        Some(a..z)
    }

    /// O parágrafo inteiro em que a letra [k] está.
    pub fn paragrafo(&self, k: usize) -> Range<usize> {
        let Some(i) = self.linhas.iter().position(|l| (l.inicio..l.fim).contains(&k)) else { return k..k };
        let (mut a, mut z) = (i, i);
        while a > 0 && self.continua(a - 1, a) {
            a -= 1;
        }
        while z + 1 < self.linhas.len() && self.continua(z, z + 1) {
            z += 1;
        }
        self.linhas[a].inicio..self.linhas[z].fim
    }

    fn simples(&self, k: usize) -> bool {
        self.letras[k].c.is_alphanumeric() || is_combining_mark(self.letras[k].c)
    }

    /// Letras e números, e os sinais que ficam no meio deles: "guarda-corpo", "3,50", "nome@obra.com".
    fn da_palavra(&self, k: usize, l: &LinhaTexto) -> bool {
        if self.simples(k) {
            return true;
        }
        if k <= l.inicio || k + 1 >= l.fim || !self.simples(k - 1) || !self.simples(k + 1) {
            return false;
        }
        match self.letras[k].c {
            '-' | '\'' | '’' | '.' | '@' | '_' | '\u{AD}' => true,
            ',' => self.letras[k - 1].c.is_numeric() && self.letras[k + 1].c.is_numeric(),
            _ => false,
        }
    }

    fn cru(&self, r: Range<usize>) -> String {
        self.letras[r].iter().map(|l| l.c).collect()
    }

    /// O texto entre as duas posições, com cada parágrafo numa linha só: a quebra que existe porque a folha acabou some, e a
    /// palavra dividida com hífen volta a ser uma.
    pub fn texto(&self, r: Range<usize>) -> String {
        let mut s = String::new();
        let mut antes: Option<usize> = None;
        for (i, l) in self.linhas.iter().enumerate() {
            let (a, z) = (r.start.max(l.inicio), r.end.min(l.fim));
            if a >= z {
                continue;
            }
            let t = self.cru(a..z);
            if let Some(u) = antes {
                s.truncate(s.trim_end_matches(' ').len());
                if !self.continua(u, i) {
                    s.push(if self.mesma_altura(u, i) { '\t' } else { '\n' });
                } else if self.dividida(&s, &t) {
                    s.pop();
                } else if !s.strip_suffix('-').is_some_and(|x| x.ends_with(char::is_alphabetic)) {
                    s.push(' ');
                }
                s.push_str(t.trim_start());
            } else {
                s.push_str(&t);
            }
            antes = Some(i);
        }
        s.truncate(s.trim_end().len());
        s
    }

    fn retas(&self, i: usize, k: usize) -> bool {
        self.linhas[i].dx > 0.99 && self.linhas[k].dx > 0.99
    }

    fn mesma_altura(&self, i: usize, k: usize) -> bool {
        let (a, b) = (&self.caixas[i], &self.caixas[k]);
        self.retas(i, k) && b.x0 > a.x1 && a.y1.min(b.y1) - a.y0.max(b.y0) > 0.6 * a.alt().min(b.alt())
    }

    /// Se a linha [k] é a continuação da [i]: a primeira palavra dela não caberia no que sobrou da outra.
    fn continua(&self, i: usize, k: usize) -> bool {
        if self.grupo[i] != self.grupo[k] || !self.retas(i, k) {
            return false;
        }
        let (a, b) = (&self.caixas[i], &self.caixas[k]);
        let alt = a.alt();
        if b.y0 < a.y0 + alt / 2.0 || b.y0 - a.y1 > alt || (b.alt() - alt).abs() > alt * 0.25 {
            return false;
        }
        // Item de lista e linha recuada começam coisa nova
        let n = &self.linhas[k];
        if "•◦▪–—*".contains(self.letras[n.inicio].c) || (b.x0 - a.x0 > alt * 0.8 && i > 0 && self.grupo[i - 1] == self.grupo[i]) {
            return false;
        }
        let fim = (n.inicio..n.fim).take_while(|j| !self.letras[*j].c.is_whitespace()).last();
        let Some(fim) = fim else { return false };
        let falta = self.letras[fim].caixa().x1 - self.letras[n.inicio].caixa().x0;
        self.blocos[self.grupo[i]].x1 - a.x1 < falta + alt * 0.35
    }

    /// Se o hífen no fim de [antes] só existe porque a linha acabou. Na dúvida, o resto da página diz como a palavra é escrita.
    fn dividida(&self, antes: &str, depois: &str) -> bool {
        if antes.ends_with('\u{AD}') {
            return true;
        }
        let Some(sem) = antes.strip_suffix('-').filter(|t| t.ends_with(char::is_alphabetic)) else { return false };
        if !depois.starts_with(char::is_lowercase) {
            return false;
        }
        let um = sem.rsplit(|c: char| !c.is_alphabetic()).next().unwrap_or("").to_lowercase();
        let dois = depois.split(|c: char| !c.is_alphabetic()).next().unwrap_or("").to_lowercase();
        let palavras = self.palavras.get_or_init(|| {
            let achar = |l: &LinhaTexto| {
                let t = self.cru(l.inicio..l.fim).to_lowercase();
                re!(r"\p{L}+(?:-\p{L}+)*").find_iter(&t).filter_map(Result::ok).map(|m| m.as_str().to_owned()).collect::<Vec<_>>()
            };
            self.linhas.iter().flat_map(achar).collect()
        });
        // "fazê-lo", "usá-la": o acento no fim só fica assim antes do pronome
        let pronome = um.ends_with(|c| "áâêéíîôó".contains(c)) && matches!(dois.as_str(), "lo" | "la" | "los" | "las");
        palavras.contains(&format!("{um}{dois}")) || (!palavras.contains(&format!("{um}-{dois}")) && !pronome)
    }

    /// Onde [procurado] aparece, sem diferenciar maiúsculas nem acentos. Acha também o que está dividido entre duas linhas.
    pub fn buscar(&self, procurado: &str) -> Vec<Range<usize>> {
        let simples = |c: char| simples(&String::from(c)).chars().collect::<Vec<_>>();
        let alvo: Vec<char> = procurado.split_whitespace().collect::<Vec<_>>().join(" ").chars().flat_map(simples).collect();
        if alvo.is_empty() {
            return Vec::new();
        }
        let mut achados = Vec::new();
        // O hífen do fim da linha pode ser da palavra ou só da quebra: procura dos dois jeitos
        for juntar in [false, true] {
            let mut t: Vec<(char, usize)> = Vec::new();
            let mut hifen = false;
            for l in &self.linhas {
                let quebra = t.last().filter(|u| matches!(u.0, '-' | '\u{AD}' | '\u{2010}')).is_some();
                hifen |= quebra;
                if quebra && juntar {
                    t.pop();
                } else if !quebra {
                    t.push((' ', l.inicio));
                }
                for (k, letra) in self.letras.iter().enumerate().take(l.fim).skip(l.inicio) {
                    match letra.c {
                        c if c.is_whitespace() => t.push((' ', k)),
                        c => t.extend(simples(c).into_iter().map(|c| (c, k))),
                    }
                }
                while t.last().is_some_and(|u| u.0 == ' ') {
                    t.pop();
                }
            }
            t.dedup_by(|b, a| a.0 == ' ' && b.0 == ' ');
            let mut i = 0;
            while i + alvo.len() <= t.len() {
                if t[i..].iter().zip(&alvo).all(|(a, b)| a.0 == *b) {
                    achados.push(t[i].1..t[i + alvo.len() - 1].1 + 1);
                    i += alvo.len();
                } else {
                    i += 1;
                }
            }
            if !hifen {
                break;
            }
        }
        achados.sort_by_key(|r| (r.start, r.end));
        achados.dedup();
        achados
    }

    /// Os quatro cantos de cada trecho de linha entre as duas posições, na ordem de [`Letra::cantos`].
    pub fn faixas(&self, r: Range<usize>) -> Vec<[f32; 8]> {
        let faixa = |l: &LinhaTexto| {
            let g = self.letras.get(r.start.max(l.inicio)..r.end.min(l.fim))?;
            let (p, u) = (&g.first()?.cantos, &g.last()?.cantos);
            if l.dx <= 0.99 {
                return Some([p[0], p[1], u[2], u[3], p[4], p[5], u[6], u[7]]);
            }
            let c = g.iter().map(Letra::caixa).reduce(Caixa::mais)?;
            Some([c.x0, c.y0, c.x1, c.y0, c.x0, c.y1, c.x1, c.y1])
        };
        self.linhas.iter().filter_map(faixa).collect()
    }
}

fn logo_abaixo(a: &Caixa, b: &Caixa, passo: Option<f32>) -> bool {
    let alt = a.alt();
    let desce = b.y0 - a.y0;
    desce > alt / 2.0
        && b.y0 - a.y1 < alt
        && (b.alt() - alt).abs() < alt * 0.1
        && (b.x0 - a.x0).abs() < alt * 0.3
        && passo.is_none_or(|p| (desce - p).abs() < p * 0.15)
}
