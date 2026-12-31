// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O que mudou entre duas versões de um documento: o texto, palavra por palavra, e os desenhos e imagens.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use mupdf::Document;

use crate::pdf::{desenhar, letras, tamanhos};
use crate::selecao::TextoDaPagina;
use crate::{Erro, Imagem};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mudou {
    Acrescentado,
    Removido,
    Trocado,
    /// Um desenho, uma imagem ou uma anotação.
    Desenho,
    /// A página mudou de tamanho.
    Tamanho,
}

/// Uma mudança, no lugar dela na versão nova.
#[derive(Debug, Clone, PartialEq)]
pub struct Diferenca {
    pub tipo: Mudou,
    pub antes: String,
    pub agora: String,
    pub pagina: usize,
    /// A página e os cantos de cada pedaço, na ordem de [`crate::selecao::Letra::cantos`]. O que foi removido tem um pedaço sem
    /// largura, onde estava o texto.
    pub faixas: Vec<(usize, [f32; 8])>,
}

struct Palavra {
    texto: String,
    pagina: usize,
    /// Uma palavra dividida no fim da linha tem dois pedaços.
    letras: Vec<Range<usize>>,
    centro: (f32, f32),
}

struct Versao {
    paginas: Vec<TextoDaPagina>,
    tamanhos: Vec<(f32, f32)>,
    palavras: Vec<Palavra>,
    /// As linhas perto do alto e do pé das páginas: a página, o número da linha e o texto.
    beiradas: Vec<(usize, usize, Vec<String>)>,
}

/// Uma linha da beirada em pedaços: os números separados do resto.
fn pedacos(s: &str) -> Vec<String> {
    let mut r: Vec<String> = Vec::new();
    for c in s.trim().chars() {
        match r.last_mut() {
            Some(u) if u.ends_with(|x: char| x.is_ascii_digit()) == c.is_ascii_digit() => u.push(c),
            _ => r.push(c.to_string()),
        }
    }
    r
}

/// Um cabeçalho ou rodapé. O número da página fica como nada, porque muda de uma para outra.
type Modelo = Vec<Option<String>>;

fn casa(m: &Modelo, l: &[String]) -> bool {
    let numero = |s: &String| s.starts_with(|c: char| c.is_ascii_digit());
    m.len() == l.len() && m.iter().zip(l).all(|(m, l)| m.as_ref().map_or_else(|| numero(l), |m| m == l))
}

impl Versao {
    fn ler(d: &Document, passo: &mut dyn FnMut() -> bool) -> Result<Versao, Erro> {
        let tamanhos = tamanhos(d)?;
        let mut paginas = Vec::with_capacity(tamanhos.len());
        for i in 0..tamanhos.len() {
            if !passo() {
                return Err(Erro::Cancelado);
            }
            paginas.push(letras(d, i as i32)?);
        }
        let mut v = Versao { paginas, tamanhos, palavras: Vec::new(), beiradas: Vec::new() };
        for (p, t) in v.paginas.iter().enumerate() {
            let alto = v.tamanhos[p].1;
            for (n, l) in t.linhas.iter().enumerate() {
                let y = (t.letras[l.inicio].cantos[1] + t.letras[l.inicio].cantos[5]) / 2.0;
                let mut s = pedacos(&v.escrito(p, &(l.inicio..l.fim)));
                if (y < alto * 0.1 || y > alto * 0.9) && !s.is_empty() {
                    // O mesmo texto no alto e no pé são dois modelos
                    s.insert(0, if y < alto / 2.0 { "alto" } else { "pé" }.into());
                    v.beiradas.push((p, n, s));
                }
            }
        }
        Ok(v)
    }

    fn escrito(&self, p: usize, r: &Range<usize>) -> String {
        self.paginas[p].letras[r.clone()].iter().map(|l| l.c).collect()
    }

    /// Os cabeçalhos e rodapés: linhas da beirada que aparecem em pelo menos metade das páginas, iguais ou com um número que
    /// acompanha a página. No meio do texto, elas mudariam de lugar à toa.
    fn repetidos(&self) -> Vec<Modelo> {
        let mut grupos: HashMap<Vec<Option<&String>>, Vec<&(usize, usize, Vec<String>)>> = HashMap::new();
        let numero = |s: &String| s.parse::<i64>().ok();
        for l in &self.beiradas {
            grupos.entry(l.2.iter().map(|s| Some(s).filter(|s| numero(s).is_none())).collect()).or_default().push(l);
        }
        let mut r: Vec<Modelo> = Vec::new();
        for g in grupos.into_values() {
            let modelo: Option<Modelo> = (0..g[0].2.len())
                .map(|k| {
                    let passo = |l: &(usize, usize, Vec<String>)| numero(&l.2[k]).map(|n| n - l.0 as i64);
                    if g.iter().all(|l| l.2[k] == g[0].2[k]) {
                        Some(Some(g[0].2[k].clone()))
                    } else {
                        g.iter().all(|l| passo(l) == passo(g[0])).then_some(None)
                    }
                })
                .collect();
            // Sem um modelo só, ainda pode haver linhas iguais entre as outras
            let modelos = match modelo {
                Some(m) => vec![m],
                None => g.iter().map(|l| l.2.iter().cloned().map(Some).collect()).collect(),
            };
            for m in modelos {
                let paginas: HashSet<usize> = g.iter().filter(|l| casa(&m, &l.2)).map(|l| l.0).collect();
                if paginas.len() >= 3 && paginas.len() * 2 >= self.paginas.len() && !r.contains(&m) {
                    r.push(m);
                }
            }
        }
        r
    }

    /// Onde cada modelo aparece.
    fn onde(&self, m: &Modelo) -> Vec<(usize, usize)> {
        self.beiradas.iter().filter(|l| casa(m, &l.2)).map(|l| (l.0, l.1)).collect()
    }

    fn separar(&mut self, fora: &HashSet<(usize, usize)>) {
        let mut r: Vec<Palavra> = Vec::new();
        for (p, t) in self.paginas.iter().enumerate() {
            let mut cortada = false;
            for (n, l) in t.linhas.iter().enumerate() {
                if fora.contains(&(p, n)) {
                    continue;
                }
                let mut k = l.inicio;
                while k < l.fim {
                    if t.letras[k].c.is_whitespace() {
                        k += 1;
                        continue;
                    }
                    let fim = (k..l.fim).find(|i| t.letras[*i].c.is_whitespace()).unwrap_or(l.fim);
                    let texto = self.escrito(p, &(k..fim));
                    let c = &t.letras[k].cantos;
                    match r.last_mut().filter(|_| std::mem::take(&mut cortada) && texto.starts_with(char::is_lowercase)) {
                        Some(u) => {
                            u.texto.pop();
                            u.texto += &texto;
                            u.letras.push(k..fim);
                        }
                        None => r.push(Palavra { texto, pagina: p, letras: vec![k..fim], centro: ((c[0] + c[6]) / 2.0, (c[1] + c[7]) / 2.0) }),
                    }
                    k = fim;
                }
                cortada = r.last().is_some_and(|u| u.pagina == p && u.texto.chars().count() > 2 && u.texto.ends_with(['-', '\u{AD}']));
            }
        }
        self.palavras = r;
    }

    fn frase(&self, r: &Range<usize>) -> String {
        self.palavras[r.clone()].iter().map(|p| p.texto.as_str()).collect::<Vec<_>>().join(" ")
    }

    /// Os cantos das palavras [r], com as da mesma linha juntas.
    fn faixas(&self, r: &Range<usize>) -> Vec<(usize, [f32; 8])> {
        let mut trechos: Vec<(usize, Range<usize>)> = Vec::new();
        for p in &self.palavras[r.clone()] {
            for l in &p.letras {
                match trechos.last_mut() {
                    // Entre duas palavras seguidas só há espaços
                    Some((q, t)) if *q == p.pagina && t.end <= l.start && self.escrito(p.pagina, &(t.end..l.start)).trim().is_empty() => t.end = l.end,
                    _ => trechos.push((p.pagina, l.clone())),
                }
            }
        }
        trechos.into_iter().flat_map(|(p, t)| self.paginas[p].faixas(t).into_iter().map(move |f| (p, f))).collect()
    }

    /// Um risco sem largura entre a palavra [i] e a anterior.
    fn vao(&self, i: usize) -> Vec<(usize, [f32; 8])> {
        let antes = i.checked_sub(1).and_then(|k| self.faixas(&(k..k + 1)).pop());
        if let Some((p, f)) = antes {
            return vec![(p, [f[2], f[3], f[2], f[3], f[6], f[7], f[6], f[7]])];
        }
        match self.palavras.get(i).and_then(|_| self.faixas(&(i..i + 1)).into_iter().next()) {
            Some((p, f)) => vec![(p, [f[0], f[1], f[0], f[1], f[4], f[5], f[4], f[5]])],
            None => Vec::new(),
        }
    }
}

// ---------- A comparação das palavras ----------

/// A maior subsequência crescente de [l], pelo segundo valor.
fn crescente(l: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut pontas: Vec<usize> = Vec::new();
    let mut antes = vec![usize::MAX; l.len()];
    for (i, x) in l.iter().enumerate() {
        let k = pontas.partition_point(|p| l[*p].1 < x.1);
        if k > 0 {
            antes[i] = pontas[k - 1];
        }
        if k == pontas.len() { pontas.push(i) } else { pontas[k] = i }
    }
    let mut r = Vec::new();
    let mut i = pontas.last().copied().unwrap_or(usize::MAX);
    while i != usize::MAX {
        r.push(l[i]);
        i = antes[i];
    }
    r.reverse();
    r
}

/// Os trechos de [k] palavras que aparecem uma vez só em cada lado.
fn unicos(a: &[u32], b: &[u32], k: usize) -> Vec<(usize, usize)> {
    let mut m: HashMap<&[u32], (usize, usize, usize, usize)> = HashMap::new();
    for (i, w) in a.windows(k).enumerate() {
        let e = m.entry(w).or_default();
        (e.0, e.2) = (e.0 + 1, i);
    }
    for (j, w) in b.windows(k).enumerate() {
        if let Some(e) = m.get_mut(w) {
            (e.1, e.3) = (e.1 + 1, j);
        }
    }
    let mut l: Vec<(usize, usize)> = m.into_values().filter(|e| e.0 == 1 && e.1 == 1).map(|e| (e.2, e.3)).collect();
    l.sort_unstable();
    crescente(&l)
}

/// Junta em [r] os pares de palavras iguais. ([i0], [j0]) é onde os trechos começam.
fn parear(a: &[u32], b: &[u32], i0: usize, j0: usize, r: &mut Vec<(usize, usize)>) {
    let cabeca = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    r.extend((0..cabeca).map(|k| (i0 + k, j0 + k)));
    let (a, b, i0, j0) = (&a[cabeca..], &b[cabeca..], i0 + cabeca, j0 + cabeca);
    let pe = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count();
    let (na, nb) = (a.len() - pe, b.len() - pe);
    let (meio_a, meio_b) = (&a[..na], &b[..nb]);
    if na > 0 && nb > 0 {
        // Trechos maiores primeiro: uma palavra solta que se repete por acaso não puxa o resto para o lugar errado
        let ancoras = [4, 2, 1].into_iter().map(|k| unicos(meio_a, meio_b, k)).find(|l| !l.is_empty());
        if let Some(l) = ancoras {
            let (mut i, mut j) = (0, 0);
            for (x, y) in l {
                if x < i || y < j {
                    continue;
                }
                parear(&meio_a[i..x], &meio_b[j..y], i0 + i, j0 + j, r);
                r.push((i0 + x, j0 + y));
                (i, j) = (x + 1, y + 1);
            }
            parear(&meio_a[i..], &meio_b[j..], i0 + i, j0 + j, r);
        } else if na.saturating_mul(nb) <= 4_000_000 {
            // Só palavras repetidas: a maior sequência comum, pela tabela inteira
            let mut t = vec![0u16; (na + 1) * (nb + 1)];
            let em = |i: usize, j: usize| i * (nb + 1) + j;
            for i in (0..na).rev() {
                for j in (0..nb).rev() {
                    t[em(i, j)] = if meio_a[i] == meio_b[j] { t[em(i + 1, j + 1)] + 1 } else { t[em(i + 1, j)].max(t[em(i, j + 1)]) };
                }
            }
            let (mut i, mut j) = (0, 0);
            while i < na && j < nb {
                if meio_a[i] == meio_b[j] {
                    r.push((i0 + i, j0 + j));
                    (i, j) = (i + 1, j + 1);
                } else if t[em(i + 1, j)] >= t[em(i, j + 1)] {
                    i += 1;
                } else {
                    j += 1;
                }
            }
        }
    }
    r.extend((0..pe).map(|k| (i0 + na + k, j0 + nb + k)));
}

fn pares(a: &Versao, b: &Versao) -> Vec<(usize, usize)> {
    let mut nomes: HashMap<&str, u32> = HashMap::new();
    let [x, y] = [a, b].map(|v| {
        v.palavras.iter().map(|p| {
            let novo = nomes.len() as u32;
            *nomes.entry(&p.texto).or_insert(novo)
        }).collect::<Vec<u32>>()
    });
    let mut r = Vec::new();
    parear(&x, &y, 0, 0, &mut r);
    r
}

/// Os vãos entre as palavras iguais. Um "de" sozinho entre duas trocas entra nelas, para a frase não sair em pedaços.
fn trocas(a: &Versao, b: &Versao, iguais: &[(usize, usize)]) -> Vec<(Range<usize>, Range<usize>)> {
    let mut r: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (x, y) in iguais.iter().copied().chain([(a.palavras.len(), b.palavras.len())]) {
        if x > i || y > j {
            let curta = |u: &(Range<usize>, Range<usize>)| {
                i - u.0.end == 1 && j - u.1.end == 1 && b.palavras[u.1.end].texto.chars().count() <= 3 && !u.0.is_empty() && !u.1.is_empty() && x > i && y > j
            };
            match r.last_mut() {
                Some(u) if curta(u) => (u.0.end, u.1.end) = (x, y),
                _ => r.push((i..x, j..y)),
            }
        }
        (i, j) = (x + 1, y + 1);
    }
    r
}

// ---------- A comparação dos desenhos ----------

const QUADRO: usize = 8;

/// Os retângulos em que as duas imagens são diferentes, em pontos da imagem. [tapados] ficam de fora.
fn diferentes(a: &Imagem, b: &Imagem, tapados: &[[f32; 4]]) -> Vec<[f32; 4]> {
    let (w, h) = (a.w.min(b.w), a.h.min(b.h));
    let (nx, ny) = (w.div_ceil(QUADRO), h.div_ceil(QUADRO));
    let mut mudou = vec![false; nx * ny];
    for ty in 0..ny {
        for tx in 0..nx {
            let (x0, y0) = (tx * QUADRO, ty * QUADRO);
            let (x1, y1) = ((x0 + QUADRO).min(w), (y0 + QUADRO).min(h));
            if tapados.iter().any(|t| t[0] < x1 as f32 && t[2] > x0 as f32 && t[1] < y1 as f32 && t[3] > y0 as f32) {
                continue;
            }
            let longe = |x: usize, y: usize| a.ponto(x, y).iter().zip(b.ponto(x, y)).any(|(p, q)| p.abs_diff(q) > 64);
            // Um ponto ou dois são só a beirada de um traço
            mudou[ty * nx + tx] = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|(x, y)| longe(*x, *y)).nth(2).is_some();
        }
    }
    agrupar(mudou, nx, ny)
}

/// Os retângulos em volta dos quadros vizinhos.
fn agrupar(mut mudou: Vec<bool>, nx: usize, ny: usize) -> Vec<[f32; 4]> {
    let mut r = Vec::new();
    for k in 0..mudou.len() {
        if !mudou[k] {
            continue;
        }
        // Quadros vizinhos, com até dois de distância, são a mesma mudança
        let (mut pilha, mut c) = (vec![k], [nx, ny, 0, 0]);
        mudou[k] = false;
        while let Some(k) = pilha.pop() {
            let (x, y) = (k % nx, k / nx);
            c = [c[0].min(x), c[1].min(y), c[2].max(x + 1), c[3].max(y + 1)];
            for vy in y.saturating_sub(3)..(y + 4).min(ny) {
                for vx in x.saturating_sub(3)..(x + 4).min(nx) {
                    if std::mem::take(&mut mudou[vy * nx + vx]) {
                        pilha.push(vy * nx + vx);
                    }
                }
            }
        }
        r.push(c.map(|v| (v * QUADRO) as f32));
    }
    r
}

/// Os quadros desenhados em [de] que não aparecem em nenhum dos lugares possíveis: outra imagem e quanto andar até o ponto nela.
/// Serve para uma página em que o texto correu e levou os desenhos junto.
fn sumidos(de: &Imagem, em: &[(Arc<Imagem>, isize, isize)], tapados: &[[f32; 4]]) -> Vec<[f32; 4]> {
    let (nx, ny) = (de.w.div_ceil(QUADRO), de.h.div_ceil(QUADRO));
    let mut mudou = vec![false; nx * ny];
    for ty in 0..ny {
        for tx in 0..nx {
            let (x0, y0) = (tx * QUADRO, ty * QUADRO);
            let (x1, y1) = ((x0 + QUADRO).min(de.w), (y0 + QUADRO).min(de.h));
            let tem_tinta = (y0..y1).any(|y| (x0..x1).any(|x| de.ponto(x, y).iter().any(|v| *v < 160)));
            if !tem_tinta || tapados.iter().any(|t| t[0] < x1 as f32 && t[2] > x0 as f32 && t[1] < y1 as f32 && t[3] > y0 as f32) {
                continue;
            }
            let achou = em.iter().any(|(m, dx, dy)| {
                // O deslocamento não cai num ponto inteiro: basta a cor existir entre os vizinhos
                let igual = |x: usize, y: usize| {
                    let p = de.ponto(x, y);
                    (-1..=1).any(|vy| {
                        (-1..=1).any(|vx| {
                            let (x, y) = (x as isize + dx + vx, y as isize + dy + vy);
                            let dentro = x >= 0 && y >= 0 && (x as usize) < m.w && (y as usize) < m.h;
                            dentro && m.ponto(x as usize, y as usize).iter().zip(p).all(|(a, b)| a.abs_diff(b) <= 64)
                        })
                    })
                };
                (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|(x, y)| !igual(*x, *y)).nth(2).is_none()
            });
            mudou[ty * nx + tx] = !achou;
        }
    }
    agrupar(mudou, nx, ny)
}

/// Desenha as páginas e guarda as últimas.
struct Desenhos<'a> {
    d: &'a Document,
    prontos: Vec<(usize, u32, Arc<Imagem>)>,
}

impl Desenhos<'_> {
    fn pagina(&mut self, p: usize, k: f32) -> Result<Arc<Imagem>, Erro> {
        if let Some(x) = self.prontos.iter().find(|x| (x.0, x.1) == (p, k.to_bits())) {
            return Ok(x.2.clone());
        }
        let i = Arc::new(desenhar(self.d, p as i32, k)?);
        if self.prontos.len() == 6 {
            self.prontos.remove(0);
        }
        self.prontos.push((p, k.to_bits(), i.clone()));
        Ok(i)
    }
}

/// Uma área só, quando a página mudou por toda parte.
fn resumir(l: Vec<[f32; 4]>) -> Vec<[f32; 4]> {
    if l.len() <= 12 {
        return l;
    }
    l.into_iter().reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]).into_iter().collect()
}

fn quadrado([x0, y0, x1, y1]: [f32; 4]) -> [f32; 8] {
    [x0, y0, x1, y0, x0, y1, x1, y1]
}

/// A página antiga que corresponde a cada uma das novas.
fn correspondentes(a: &Versao, b: &Versao, iguais: &[(usize, usize)]) -> Vec<Option<usize>> {
    let mut votos: HashMap<(usize, usize), usize> = HashMap::new();
    for (i, j) in iguais {
        *votos.entry((b.palavras[*j].pagina, a.palavras[*i].pagina)).or_default() += 1;
    }
    let mut r = vec![None; b.paginas.len()];
    let mut l: Vec<_> = votos.into_iter().collect();
    l.sort_by_key(|x| (x.0.0, std::cmp::Reverse(x.1), x.0.1));
    for ((p, q), _) in l {
        r[p].get_or_insert(q);
    }
    // Páginas só de desenho seguem a anterior
    let com_texto = |v: &Versao, p: usize| v.palavras.iter().any(|x| x.pagina == p);
    for p in 0..r.len() {
        if r[p].is_none() && !com_texto(b, p) {
            let q = p.checked_sub(1).map_or(Some(0), |x| r[x].map(|q| q + 1));
            r[p] = q.filter(|q| *q < a.paginas.len() && !com_texto(a, *q));
        }
    }
    r
}

/// Compara a versão [antiga] com a [nova]. As mudanças vêm na ordem das páginas da nova.
pub fn comparar(antiga: &Document, nova: &Document, andar: &mut dyn FnMut(usize, usize) -> bool) -> Result<Vec<Diferenca>, Erro> {
    let (na, nb) = (antiga.page_count()? as usize, nova.page_count()? as usize);
    let total = na + nb * 2;
    let mut feito = 0;
    let mut passo = || {
        feito += 1;
        andar(feito - 1, total)
    };
    let mut a = Versao::ler(antiga, &mut passo)?;
    let mut b = Versao::ler(nova, &mut passo)?;
    // O que é cabeçalho numa versão também é na outra, mesmo que lá ele apareça em menos páginas
    let mut modelos = a.repetidos();
    for m in b.repetidos() {
        if !modelos.contains(&m) {
            modelos.push(m);
        }
    }
    let (la, lb): (Vec<_>, Vec<_>) = modelos.iter().map(|m| (a.onde(m), b.onde(m))).unzip();
    let (fa, fb): (HashSet<_>, HashSet<_>) = (la.iter().flatten().copied().collect(), lb.iter().flatten().copied().collect());
    a.separar(&fa);
    b.separar(&fb);
    let iguais = pares(&a, &b);
    let mut r = Vec::new();
    let mut mexidas: (HashSet<usize>, HashSet<usize>) = Default::default();
    for (x, y) in trocas(&a, &b, &iguais) {
        mexidas.0.extend(x.clone());
        mexidas.1.extend(y.clone());
        let tipo = match (x.is_empty(), y.is_empty()) {
            (true, _) => Mudou::Acrescentado,
            (_, true) => Mudou::Removido,
            _ => Mudou::Trocado,
        };
        let faixas = if y.is_empty() { b.vao(y.start) } else { b.faixas(&y) };
        let pagina = faixas.first().map_or(0, |f| f.0);
        r.push(Diferenca { tipo, antes: a.frase(&x), agora: b.frase(&y), pagina, faixas });
    }
    // Cabeçalho e rodapé: basta dizer uma vez
    let linha = |v: &Versao, (p, n): (usize, usize)| {
        let l = &v.paginas[p].linhas[n];
        (p, l.inicio..l.fim)
    };
    let dito = |v: &Versao, x: (usize, usize)| {
        let (p, l) = linha(v, x);
        v.escrito(p, &l).trim().to_string()
    };
    let so_em = |l: &[Vec<(usize, usize)>], outro: &[Vec<(usize, usize)>]| {
        let mut r: Vec<_> = l.iter().zip(outro).filter(|(x, y)| y.is_empty() && !x.is_empty()).map(|(x, _)| x[0]).collect();
        r.sort_unstable();
        r
    };
    let em_cima = |v: &Versao, x: (usize, usize)| {
        let (p, l) = linha(v, x);
        v.paginas[p].letras[l.start].cantos[1] < v.tamanhos[p].1 / 2.0
    };
    let mut sairam = so_em(&la, &lb);
    for x in so_em(&lb, &la) {
        // Um cabeçalho novo toma o lugar de um cabeçalho, e um rodapé o de um rodapé
        let par = sairam.iter().position(|y| em_cima(&a, *y) == em_cima(&b, x)).map(|k| sairam.remove(k));
        let (p, l) = linha(&b, x);
        let faixas = b.paginas[p].faixas(l).into_iter().map(|f| (p, f)).collect();
        let tipo = if par.is_some() { Mudou::Trocado } else { Mudou::Acrescentado };
        r.push(Diferenca { tipo, antes: par.map(|y| dito(&a, y)).unwrap_or_default(), agora: dito(&b, x), pagina: p, faixas });
    }
    for x in sairam {
        r.push(Diferenca { tipo: Mudou::Removido, antes: dito(&a, x), agora: String::new(), pagina: x.0.min(nb.saturating_sub(1)), faixas: Vec::new() });
    }

    let mut por_pagina: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for (i, j) in &iguais {
        por_pagina.entry(b.palavras[*j].pagina).or_default().push((*i, *j));
    }
    let (mut da, mut db) = (Desenhos { d: antiga, prontos: Vec::new() }, Desenhos { d: nova, prontos: Vec::new() });
    let mut correram = Vec::new();
    for (p, q) in correspondentes(&a, &b, &iguais).into_iter().enumerate() {
        if !passo() {
            return Err(Erro::Cancelado);
        }
        let Some(q) = q else { continue };
        let ((aw, ah), (bw, bh)) = (a.tamanhos[q], b.tamanhos[p]);
        if (aw - bw).abs() > 1.0 || (ah - bh).abs() > 1.0 {
            let mm = |w: f32, h: f32| format!("{} x {} mm", (w * 25.4 / 72.0).round(), (h * 25.4 / 72.0).round());
            r.push(Diferenca { tipo: Mudou::Tamanho, antes: mm(aw, ah), agora: mm(bw, bh), pagina: p, faixas: Vec::new() });
            continue;
        }
        let daqui = por_pagina.get(&p).map(Vec::as_slice).unwrap_or_default();
        let andou = |(i, j): &(usize, usize)| {
            let (m, n) = (&a.palavras[*i], &b.palavras[*j]);
            m.pagina != q || (m.centro.0 - n.centro.0).abs() > 2.0 || (m.centro.1 - n.centro.1).abs() > 2.0
        };
        let fora: Vec<_> = daqui.iter().filter(|x| andou(x)).collect();
        let k = (1400.0 / bw.max(bh)).min(1.0);
        if fora.len() * 10 > daqui.len() {
            correram.push((p, q));
            continue;
        }
        // As palavras que mudaram já estão na lista
        let caixa = |v: &Versao, i: usize| {
            v.faixas(&(i..i + 1)).into_iter().map(|(_, f)| [f[0].min(f[4]) - 3.0, f[1].min(f[3]) - 3.0, f[2].max(f[6]) + 3.0, f[5].max(f[7]) + 3.0].map(|v| v * k)).collect::<Vec<_>>()
        };
        let mut tapados = Vec::new();
        let da_pagina = |v: &Versao, l: &HashSet<usize>, p: usize| l.iter().copied().filter(|i| v.palavras[*i].pagina == p).collect::<Vec<_>>();
        for i in da_pagina(&a, &mexidas.0, q).into_iter().chain(fora.iter().map(|x| x.0)) {
            tapados.extend(caixa(&a, i));
        }
        for j in da_pagina(&b, &mexidas.1, p).into_iter().chain(fora.iter().map(|x| x.1)) {
            tapados.extend(caixa(&b, j));
        }
        // Os cabeçalhos já foram comparados, e o número da página muda quando ela corre
        for (v, p, l) in [(&a, q, &fa), (&b, p, &fb)] {
            for x in l.iter().filter(|x| x.0 == p) {
                let (_, l) = linha(v, *x);
                tapados.extend(v.paginas[p].faixas(l).into_iter().map(|f| [f[0] - 3.0, f[1] - 3.0, f[6] + 3.0, f[7] + 3.0].map(|v| v * k)));
            }
        }
        let l = resumir(diferentes(&*da.pagina(q, k)?, &*db.pagina(p, k)?, &tapados));
        for x in l {
            let x = x.map(|v| v / k);
            let area = quadrado([x[0], x[1], x[2].min(bw), x[3].min(bh)]);
            r.push(Diferenca { tipo: Mudou::Desenho, antes: String::new(), agora: String::new(), pagina: p, faixas: vec![(p, area)] });
        }
    }
    // Nas páginas em que o texto correu, os desenhos são procurados onde as palavras em volta foram parar
    let mut andares: HashMap<(usize, usize), HashMap<i32, usize>> = HashMap::new();
    for (i, j) in &iguais {
        let (m, n) = (&a.palavras[*i], &b.palavras[*j]);
        if (m.centro.0 - n.centro.0).abs() < 1.0 {
            *andares.entry((n.pagina, m.pagina)).or_default().entry((n.centro.1 - m.centro.1).round() as i32).or_default() += 1;
        }
    }
    // De cada página, as outras e quanto o texto desceu, com os mais comuns primeiro
    let caminhos = |de_b: bool, p: usize, igual: usize| {
        let mut l: Vec<(usize, i32, usize)> = Vec::new();
        for ((pb, pa), v) in &andares {
            let (este, outro) = if de_b { (*pb, *pa) } else { (*pa, *pb) };
            if este == p {
                l.extend(v.iter().map(|(dy, n)| (outro, if de_b { -dy } else { *dy }, *n)));
            }
        }
        l.sort_by_key(|x| (std::cmp::Reverse(x.2), x.0, x.1));
        l.truncate(8);
        l.push((igual, 0, 0));
        l
    };
    let textos = |v: &Versao, p: usize, k: f32| -> Vec<[f32; 4]> {
        let t = &v.paginas[p];
        t.linhas.iter().flat_map(|l| t.faixas(l.inicio..l.fim)).map(|f| {
            let (x, y) = ([f[0], f[2], f[4], f[6]], [f[1], f[3], f[5], f[7]]);
            let (menor, maior) = (|l: [f32; 4]| l.into_iter().fold(f32::MAX, f32::min), |l: [f32; 4]| l.into_iter().fold(f32::MIN, f32::max));
            [menor(x) - 2.0, menor(y) - 2.0, maior(x) + 2.0, maior(y) + 2.0].map(|v| v * k)
        }).collect()
    };
    for (p, q) in correram {
        let (w, h) = b.tamanhos[p];
        let k = (1400.0 / w.max(h)).min(1.0);
        let area = |x: [f32; 4], desce: f32| {
            let x = x.map(|v| v / k);
            quadrado([x[0], (x[1] + desce).clamp(0.0, h - 8.0), x[2].min(w), (x[3] + desce).clamp(8.0, h)])
        };
        let mut lugares = Vec::new();
        for (o, dy, _) in caminhos(true, p, q) {
            lugares.push((da.pagina(o, k)?, 0, (dy as f32 * k).round() as isize));
        }
        let novos: Vec<_> = sumidos(&*db.pagina(p, k)?, &lugares, &textos(&b, p, k)).into_iter().map(|x| area(x, 0.0)).collect();
        let volta = caminhos(false, q, p);
        let mut lugares = Vec::new();
        for (o, dy, _) in &volta {
            lugares.push((db.pagina(*o, k)?, 0, (*dy as f32 * k).round() as isize));
        }
        // O que sumiu é mostrado onde estaria hoje, se ele continua nesta página
        let desce = volta.iter().find(|x| x.0 == p).map_or(0.0, |x| x.1 as f32);
        let velhos = sumidos(&*da.pagina(q, k)?, &lugares, &textos(&a, q, k)).into_iter().map(|x| area(x, desce));
        // Um desenho que mudou aparece dos dois lados
        let toca = |x: &[f32; 8], y: &[f32; 8]| x[0] < y[6] && x[6] > y[0] && x[1] < y[7] && x[7] > y[1];
        let velhos: Vec<_> = velhos.filter(|x| !novos.iter().any(|y| toca(x, y))).collect();
        let l = resumir(novos.into_iter().chain(velhos).map(|f| [f[0], f[1], f[6], f[7]]).collect());
        r.extend(l.into_iter().map(|x| Diferenca { tipo: Mudou::Desenho, antes: String::new(), agora: String::new(), pagina: p, faixas: vec![(p, quadrado(x))] }));
    }
    let alto = |d: &Diferenca| d.faixas.first().map_or(0.0, |f| f.1[1]);
    r.sort_by(|a, b| a.pagina.cmp(&b.pagina).then(alto(a).total_cmp(&alto(b))));
    Ok(r)
}
