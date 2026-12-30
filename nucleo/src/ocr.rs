// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Reconhecimento de texto com os modelos PP-OCRv6 (Apache-2.0) e o ONNX Runtime: um acha as linhas na página, o outro
//! lê cada linha. Mesmo método do app para Android (`ocr/Ocr.kt`).

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};
use std::path::Path;
use std::sync::OnceLock;

use ort::environment::Environment;
use ort::ep;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;
use ort::value::Tensor;

use crate::{Erro, Imagem};

/// Altura, em pontos, com que uma linha entra no modelo de leitura.
const ALT: usize = 48;
/// Lado maior com que a página entra no modelo que acha as linhas.
const LADO_DET: f32 = 1600.0;
const MARCADOR: char = '\u{2022}';

/// Uma letra reconhecida: começo e fim ao longo da linha, em pixels a partir do início dela.
#[derive(Clone, Copy, Debug)]
pub struct LetraOcr {
    pub c: char,
    pub u0: f32,
    pub u1: f32,
}

/// Linha de texto: um retângulo com centro (`cx`, `cy`), girado em `ang` radianos.
#[derive(Clone, Debug)]
pub struct LinhaOcr {
    pub letras: Vec<LetraOcr>,
    pub confianca: f32,
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
    pub ang: f32,
}

impl LinhaOcr {
    pub fn texto(&self) -> String {
        self.letras.iter().map(|l| l.c).collect()
    }

    fn peso(&self) -> f64 {
        self.confianca as f64 * self.letras.len() as f64
    }
}

/// Página reconhecida. `ang` é a inclinação da folha: perto de 90° ou 180° quando ela está deitada ou de ponta-cabeça.
pub struct PaginaOcr {
    pub w: usize,
    pub h: usize,
    pub ang: f32,
    pub linhas: Vec<LinhaOcr>,
}

fn angulo(mut a: f32) -> f32 {
    while a > PI {
        a -= 2.0 * PI;
    }
    while a <= -PI {
        a += 2.0 * PI;
    }
    a
}

type Pt = [f32; 2];

/// Retângulo girado em volta de uma linha. `pontos` é o contorno, para medir de novo em outro ângulo.
#[derive(Clone)]
struct Caixa {
    cx: f32,
    cy: f32,
    w: f32,
    h: f32,
    ang: f32,
    pontos: Vec<Pt>,
    folga: f32,
}

impl Caixa {
    fn nova(pontos: Vec<Pt>, folga: f32, a: f32) -> Caixa {
        Caixa { cx: 0.0, cy: 0.0, w: 0.0, h: 0.0, ang: 0.0, pontos, folga }.em(a)
    }

    fn em(&self, a: f32) -> Caixa {
        let (s, c) = a.sin_cos();
        let (mut u0, mut u1, mut v0, mut v1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for p in &self.pontos {
            let u = p[0] * c + p[1] * s;
            let v = -p[0] * s + p[1] * c;
            u0 = u0.min(u);
            u1 = u1.max(u);
            v0 = v0.min(v);
            v1 = v1.max(v);
        }
        let (u, v) = ((u0 + u1) / 2.0, (v0 + v1) / 2.0);
        Caixa {
            cx: u * c - v * s,
            cy: u * s + v * c,
            w: u1 - u0 + 2.0 * self.folga,
            h: v1 - v0 + 2.0 * self.folga,
            ang: a,
            pontos: self.pontos.clone(),
            folga: self.folga,
        }
    }
}

/// Os dois modelos carregados. Uma leitura por vez.
pub struct Ocr {
    det: Session,
    rec: Session,
    /// Letras do modelo; `None` onde não há uma letra só.
    letras: Vec<Option<char>>,
    /// Só o alfabeto latino, o grego e os sinais: sem isso, uma mancha vira ideograma.
    aceitas: Vec<usize>,
}

fn falha(e: impl std::fmt::Display) -> Erro {
    Erro::Falhou(format!("reconhecimento de texto: {e}"))
}

/// Carrega a biblioteca uma vez por execução, com a telemetria desligada.
fn carregar(biblioteca: &Path) -> Result<&'static Environment, Erro> {
    static CARREGADA: OnceLock<Result<Environment, Erro>> = OnceLock::new();
    CARREGADA
        .get_or_init(|| {
            // SAFETY: roda uma vez só, antes de a biblioteca carregar; o ONNX Runtime lê a variável ao iniciar.
            unsafe { std::env::set_var("ORT_DISABLE_TELEMETRY", "1") };
            ort::init_from(biblioteca).map_err(falha)?.with_telemetry(false).build().map_err(falha)
        })
        .as_ref()
        .map_err(Clone::clone)
}

impl Ocr {
    /// `biblioteca` é o caminho completo da onnxruntime; os outros são os dois modelos.
    pub fn novo(biblioteca: &Path, detector: &Path, leitor: &Path) -> Result<Ocr, Erro> {
        let amb = carregar(biblioteca)?;
        let det = sessao(amb, &std::fs::read(detector)?)?;
        let modelo = std::fs::read(leitor)?;
        let rec = sessao(amb, &modelo)?;
        let mut letras = vec![None];
        letras.extend(lista_de_letras(&modelo)?.iter().map(|s| {
            let mut c = s.chars();
            c.next().filter(|_| c.next().is_none())
        }));
        letras.push(Some(' '));
        let aceitas = (0..letras.len()).filter(|&i| i == 0 || letras[i].is_some_and(aceita)).collect();
        Ok(Ocr { det, rec, letras, aceitas })
    }

    /// Lê a página inteira. `seguir` é chamado entre as linhas; devolver falso cancela.
    pub fn ler(&mut self, img: &Imagem, seguir: &mut dyn FnMut() -> bool) -> Result<PaginaOcr, Erro> {
        let caixas = self.detectar(img)?;
        if caixas.is_empty() {
            return Ok(PaginaOcr { w: img.w, h: img.h, ang: 0.0, linhas: vec![] });
        }
        let cancelado = || Erro::Falhou("cancelado".into());
        // A inclinação vem das linhas compridas; caixas curtas, como um "9", não dizem nada sozinhas
        let mut longas: Vec<&Caixa> = caixas.iter().filter(|c| c.w > c.h * 3.0).collect();
        if longas.is_empty() {
            longas = caixas.iter().collect();
        }
        let em_pe = |a: &Caixa| a.ang.sin().abs() > 0.7;
        let deitada = longas.iter().map(|a| if em_pe(a) { a.w } else { -a.w }).sum::<f32>() > 0.0;
        let mut alinhadas: Vec<&Caixa> = longas.into_iter().filter(|a| em_pe(a) == deitada).collect();
        let mut angs: Vec<f32> = alinhadas.iter().map(|a| if deitada && a.ang < 0.0 { a.ang + PI } else { a.ang }).collect();
        angs.sort_by(f32::total_cmp);
        let mut ang = angs[angs.len() / 2];
        // De ponta-cabeça as letras saem erradas: lê umas linhas nos dois sentidos quando a primeira leitura é ruim
        alinhadas.sort_by(|a, b| b.w.total_cmp(&a.w));
        let amostra: Vec<Caixa> = alinhadas.into_iter().take(5).cloned().collect();
        let mut duvida = deitada;
        if !duvida {
            let mut soma = 0.0;
            for a in &amostra {
                soma += self.ler_linha(img, &a.em(ang), 0)?.confianca;
            }
            duvida = soma / (amostra.len() as f32) < 0.85;
        }
        if duvida {
            if !seguir() {
                return Err(cancelado());
            }
            let (mut reta, mut virada) = (0.0, 0.0);
            for a in &amostra {
                reta += self.ler_linha(img, &a.em(ang), 0)?.peso();
                virada += self.ler_linha(img, &a.em(ang + PI), 0)?.peso();
            }
            if virada > reta {
                ang += PI;
            }
        }
        ang = angulo(ang);
        let mut linhas = vec![];
        for a in &caixas {
            if !seguir() {
                return Err(cancelado());
            }
            let dif = (a.ang - ang).sin().abs();
            let l = if a.w > a.h * 2.5 && dif > 0.7 {
                // Texto na outra direção, como um carimbo na margem: tenta os dois sentidos
                let (x, y) = (self.ler_linha(img, &a.em(a.ang), 0)?, self.ler_linha(img, &a.em(a.ang + PI), 0)?);
                if y.confianca > x.confianca { y } else { x }
            } else if a.w > a.h * 3.0 && dif < 0.2 {
                let virar = (a.ang - ang).cos() < 0.0;
                self.ler_melhor(img, &a.em(if virar { a.ang + PI } else { a.ang }))?
            } else {
                self.ler_melhor(img, &a.em(ang))?
            };
            if l.confianca >= 0.5 && !l.texto().trim().is_empty() {
                linhas.push(com_marcador(img, l));
            }
        }
        Ok(PaginaOcr { w: img.w, h: img.h, ang, linhas })
    }

    fn ler_melhor(&mut self, img: &Imagem, a: &Caixa) -> Result<LinhaOcr, Erro> {
        let mut r = self.ler_linha(img, a, 0)?;
        if r.confianca < 0.93 {
            // Papel granulado confunde o modelo: lê de novo com a imagem suavizada e fica com a leitura mais segura
            for suave in 1..=2 {
                let o = self.ler_linha(img, a, suave)?;
                if o.confianca > r.confianca {
                    r = o;
                }
            }
        }
        Ok(r)
    }

    /// Acha as linhas de texto da página.
    fn detectar(&mut self, img: &Imagem) -> Result<Vec<Caixa>, Erro> {
        let (iw, ih) = (img.w as f32, img.h as f32);
        let maior = LADO_DET / iw.max(ih);
        let mut k = maior.min(1.0);
        if iw.min(ih) * k < 480.0 {
            k = (480.0 / iw.min(ih)).min(maior);
        }
        let w = ((iw * k / 32.0).round() as usize * 32).max(32);
        let h = ((ih * k / 32.0).round() as usize * 32).max(32);
        let (ex, ey) = (iw / w as f32, ih / h as f32);
        let mut e = vec![0f32; 3 * w * h];
        amostrar(img, w, h, &mut e, w, 0, |x, y| [(x + 0.5) * ex, (y + 0.5) * ey]);
        let t = Tensor::from_array(([1usize, 3, h, w], e)).map_err(falha)?;
        let r = self.det.run(ort::inputs!["x" => t]).map_err(falha)?;
        let (_, mapa) = r[0].try_extract_tensor::<f32>().map_err(falha)?;
        if mapa.len() < w * h {
            return Err(falha("o modelo devolveu um mapa menor que a página"));
        }
        // Junta pixels vizinhos; a dilatação de 1 pixel emenda letras soltas da mesma linha
        let mut m = vec![false; w * h];
        for y in 0..h {
            for x in 0..w {
                if mapa[y * w + x] > 0.3 {
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        if x + dx < w && y + dy < h {
                            m[(y + dy) * w + x + dx] = true;
                        }
                    }
                }
            }
        }
        let mut saida = vec![];
        let mut fila: Vec<usize> = vec![];
        for ini in 0..w * h {
            if !m[ini] {
                continue;
            }
            fila.clear();
            fila.push(ini);
            m[ini] = false;
            let (mut soma, mut fortes) = (0f64, 0u32);
            let mut faixas: HashMap<usize, (usize, usize)> = HashMap::new();
            let mut i = 0;
            while i < fila.len() {
                let q = fila[i];
                i += 1;
                let (x, y) = (q % w, q / w);
                if mapa[q] > 0.3 {
                    soma += mapa[q] as f64;
                    fortes += 1;
                }
                let f = faixas.entry(y).or_insert((x, x));
                *f = (f.0.min(x), f.1.max(x));
                for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                    for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                        if m[ny * w + nx] {
                            m[ny * w + nx] = false;
                            fila.push(ny * w + nx);
                        }
                    }
                }
            }
            if fortes < 6 || soma / (fortes as f64) < 0.5 {
                continue;
            }
            let cantos = faixas.iter().flat_map(|(&y, &(a, b))| {
                let (x0, x1, y0, y1) = (a as f32 * ex, (b + 1) as f32 * ex, y as f32 * ey, (y + 1) as f32 * ey);
                [[x0, y0], [x1, y0], [x0, y1], [x1, y1]]
            });
            let casco = casco(cantos.collect());
            // Menor retângulo: um dos lados encosta num lado do casco
            let mut melhor: Option<Caixa> = None;
            for j in 0..casco.len() {
                let (a, b) = (casco[j], casco[(j + 1) % casco.len()]);
                let c = Caixa::nova(casco.clone(), 0.0, (b[1] - a[1]).atan2(b[0] - a[0]));
                if melhor.as_ref().is_none_or(|m| c.w * c.h < m.w * m.h) {
                    melhor = Some(c);
                }
            }
            let Some(mut c) = melhor else { continue };
            if c.h > c.w {
                c = c.em(c.ang + FRAC_PI_2);
            }
            if c.w.min(c.h) < 3.0 * ex {
                continue;
            }
            let mut a = angulo(c.ang);
            if a > FRAC_PI_2 + 1e-3 {
                a -= PI;
            } else if a <= -FRAC_PI_2 + 1e-3 {
                a += PI;
            }
            // O modelo marca só o miolo da linha; a folga devolve o topo e o pé das letras
            let folga = c.w * c.h * 1.6 / (2.0 * (c.w + c.h));
            saida.push(Caixa::nova(casco, folga, a));
        }
        Ok(saida)
    }

    fn ler_linha(&mut self, img: &Imagem, a: &Caixa, suave: u32) -> Result<LinhaOcr, Erro> {
        let util = ((ALT as f32 * a.w / a.h).ceil() as usize).clamp(8, 3200);
        let larg = util.max(320);
        let mut e = vec![0f32; 3 * ALT * larg];
        let (s, c) = a.ang.sin_cos();
        let (ex, ey) = (a.w / util as f32, a.h / ALT as f32);
        let ox = a.cx - a.w / 2.0 * c + a.h / 2.0 * s;
        let oy = a.cy - a.w / 2.0 * s - a.h / 2.0 * c;
        amostrar(img, util, ALT, &mut e, larg, suave, |x, y| {
            let (u, v) = ((x + 0.5) * ex, (y + 0.5) * ey);
            [ox + u * c - v * s, oy + u * s + v * c]
        });
        let t = Tensor::from_array(([1usize, 3, ALT, larg], e)).map_err(falha)?;
        let r = self.rec.run(ort::inputs!["x" => t]).map_err(falha)?;
        let (forma, b) = r[0].try_extract_tensor::<f32>().map_err(falha)?;
        let (passos, n) = (forma[1] as usize, forma[2] as usize);
        if n != self.letras.len() {
            return Err(falha(format!("o modelo tem {n} letras e a lista dele tem {}", self.letras.len())));
        }
        // Uma letra por pico; repetições seguidas são a mesma letra
        let mut pos: Vec<(char, f32, f32)> = vec![];
        let (mut ult, mut ini, mut conf) = (0usize, 0usize, 0f32);
        for i in 0..=passos {
            let (m, v) = if i == passos {
                (0, 0.0)
            } else {
                let linha = &b[i * n..(i + 1) * n];
                self.aceitas.iter().fold((0, -1f32), |(m, v), &q| if linha[q] > v { (q, linha[q]) } else { (m, v) })
            };
            if m != ult || i == passos {
                if let Some(ch) = self.letras[ult] {
                    pos.push((ch, (ini + i) as f32 / 2.0, conf));
                }
                (ult, ini, conf) = (m, i, v);
            } else {
                conf = conf.max(v);
            }
        }
        let k = larg as f32 / passos as f32 * ex;
        // Espaço no começo ou no fim não é texto
        let i0 = pos.iter().position(|p| p.0 != ' ').unwrap_or(pos.len());
        let i1 = pos.iter().rposition(|p| p.0 != ' ').map_or(i0, |i| i + 1);
        let p = &pos[i0..i1];
        let linha = |letras, confianca| LinhaOcr { letras, confianca, cx: a.cx, cy: a.cy, w: a.w, h: a.h, ang: a.ang };
        if p.is_empty() {
            return Ok(linha(vec![], 0.0));
        }
        let fim = p.len() - 1;
        let meia = if fim > 0 { (p[fim].1 - p[0].1) / fim as f32 / 2.0 } else { 2.0 } * k;
        let letras = (0..p.len())
            .map(|i| {
                let (ch, x, _) = p[i];
                // O marcador vazado de uma sublista parece um grau
                let vazado = i == 0 && ch == '°' && p.len() > 2 && p[if p[1].0 == ' ' { 2 } else { 1 }].0.is_alphabetic();
                let u0 = if i == 0 { x * k - meia } else { (x + p[i - 1].1) / 2.0 * k };
                let u1 = if i == fim { x * k + meia } else { (x + p[i + 1].1) / 2.0 * k };
                LetraOcr { c: if vazado { MARCADOR } else { ch }, u0: u0.clamp(0.0, a.w), u1: u1.clamp(0.0, a.w) }
            })
            .collect();
        Ok(linha(letras, p.iter().map(|x| x.2).sum::<f32>() / p.len() as f32))
    }
}

fn sessao(amb: &Environment, modelo: &[u8]) -> Result<Session, Erro> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    let mut b = Session::builder(amb)
        .map_err(falha)?
        // A página muda de tamanho a cada linha: guardar a memória de todas gastaria demais
        .with_execution_providers([ep::CPU::default().with_arena_allocator(false).build()])
        .map_err(falha)?
        .with_intra_threads(threads)
        .map_err(falha)?
        .with_optimization_level(GraphOptimizationLevel::All)
        .map_err(falha)?
        // Sem isto as threads giram à toa entre uma linha e outra
        .with_config_entry("session.intra_op.allow_spinning", "0")
        .map_err(falha)?;
    b.commit_from_memory(modelo).map_err(falha)
}

/// A lista de letras vem nos metadados do modelo, no campo `character`.
fn lista_de_letras(m: &[u8]) -> Result<Vec<String>, Erro> {
    let chave = b"character\x12";
    let i = m.windows(chave.len()).rposition(|j| j == chave).ok_or_else(|| falha("modelo sem lista de letras"))?;
    // Tamanho do texto em blocos de 7 bits, como o protobuf grava
    let mut p = i + chave.len();
    let (mut n, mut d) = (0usize, 0);
    while d < 35 {
        let b = *m.get(p).ok_or_else(|| falha("modelo cortado"))?;
        p += 1;
        n |= ((b & 127) as usize) << d;
        d += 7;
        if b < 128 {
            break;
        }
    }
    let t = m.get(p..p + n).ok_or_else(|| falha("modelo cortado"))?;
    let t = std::str::from_utf8(t).map_err(falha)?;
    Ok(t.strip_suffix('\n').unwrap_or(t).split('\n').map(str::to_owned).collect())
}

fn aceita(c: char) -> bool {
    matches!(c as u32, 0x20..=0x17F | 0x370..=0x3FF | 0x2010..=0x2044 | 0x2070..=0x209F | 0x20AC | 0x2100..=0x2193
        | 0x2200..=0x22FF | 0x25A0..=0x25CF | 0x2713 | 0x2611)
}

/// Menor contorno convexo em volta dos pontos.
fn casco(mut s: Vec<Pt>) -> Vec<Pt> {
    s.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    fn meio(l: impl Iterator<Item = Pt>) -> Vec<Pt> {
        let mut r: Vec<Pt> = vec![];
        for q in l {
            while let [.., a, b] = r[..] {
                if (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]) > 0.0 {
                    break;
                }
                r.pop();
            }
            r.push(q);
        }
        r.pop();
        r
    }
    let mut r = meio(s.iter().copied());
    r.extend(meio(s.iter().rev().copied()));
    r
}

/// A bolinha de uma lista é pequena demais para o detector: procura uma mancha redonda sozinha à esquerda da linha.
fn com_marcador(img: &Imagem, l: LinhaOcr) -> LinhaOcr {
    let (s, c) = l.ang.sin_cos();
    let (alcance, alt) = ((l.h * 2.2) as usize, l.h as usize);
    if alt < 10 || l.letras[0].c == MARCADOR {
        return l;
    }
    let ox = l.cx - l.w / 2.0 * c + l.h / 2.0 * s;
    let oy = l.cy - l.w / 2.0 * s - l.h / 2.0 * c;
    let luz = |u: f32, v: f32| -> i32 {
        let (mut t, mut n) = (0, 0);
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (a, b) = (u + dx as f32, v + dy as f32);
                let (x, y) = ((ox + a * c - b * s) as i32, (oy + a * s + b * c) as i32);
                if x >= 0 && y >= 0 && (x as usize) < img.w && (y as usize) < img.h {
                    t += img.ponto(x as usize, y as usize)[1] as i32;
                    n += 1;
                }
            }
        }
        if n == 0 { 255 } else { t / n }
    };
    let g: Vec<Vec<i32>> = (0..alcance).map(|x| (0..alt).map(|y| luz(x as f32 - alcance as f32, y as f32)).collect()).collect();
    let mut todos: Vec<i32> = g.iter().flatten().copied().collect();
    todos.sort_unstable();
    let papel = todos[todos.len() * 3 / 4];
    if papel - todos[todos.len() / 200] < 60 {
        return l;
    }
    let lim = papel - (papel - todos[0]) / 2;
    let escura: Vec<bool> = g.iter().map(|col| col.iter().any(|&v| v < lim)).collect();
    let Some(fim) = escura.iter().rposition(|&e| e) else { return l };
    if ((alcance - fim) as f32) < l.h * 0.12 {
        return l;
    }
    let mut ini = fim;
    while ini > 0 && escura[ini - 1] {
        ini -= 1;
    }
    // Tem que haver papel limpo dos dois lados, senão é o fim de outra palavra
    if (ini as f32) < l.h * 0.3 || escura[ini.saturating_sub((l.h * 0.6) as usize)..ini].iter().any(|&e| e) {
        return l;
    }
    let linhas: Vec<usize> = (0..alt).filter(|&y| (ini..=fim).any(|x| g[x][y] < lim)).collect();
    let (topo, pe) = (linhas[0], linhas[linhas.len() - 1]);
    let (lw, lh) = ((fim - ini + 1) as f32, (pe - topo + 1) as f32);
    let meio = (topo + pe) as f32 / 2.0 / alt as f32;
    if lw < l.h * 0.09 || lw > l.h * 0.42 || !(0.65..=1.5).contains(&(lh / lw)) || !(0.3..=0.72).contains(&meio) {
        return l;
    }
    let dx = (alcance - ini) as f32;
    let mut letras = vec![LetraOcr { c: MARCADOR, u0: 0.0, u1: lw }, LetraOcr { c: ' ', u0: lw, u1: dx }];
    letras.extend(l.letras.iter().map(|t| LetraOcr { c: t.c, u0: t.u0 + dx, u1: t.u1 + dx }));
    LinhaOcr { letras, cx: l.cx - dx / 2.0 * c, cy: l.cy - dx / 2.0 * s, w: l.w + dx, ..l }
}

/// Preenche `e` (canais azul, verde e vermelho, de -1 a 1) com `w` x `h` pontos da imagem. Quando a saída é menor que a
/// origem, tira a média de vários pontos para não serrilhar; `suave` borra mais um pouco.
fn amostrar(img: &Imagem, w: usize, h: usize, e: &mut [f32], passo: usize, suave: u32, onde: impl Fn(f32, f32) -> Pt) {
    let (a, b, d) = (onde(0.0, 0.0), onde(1.0, 0.0), onde(0.0, 1.0));
    let esc = (b[0] - a[0]).hypot(b[1] - a[1]);
    let n = ((esc - 0.05).ceil() as i32).max(if suave > 0 { 3 } else { 1 }).min(6);
    let raio = if suave > 0 { ((0.8 + 0.7 * suave as f32) * 2.0 / esc).max(1.0) } else { 1.0 };
    let plano = e.len() / 3;
    let desl: Vec<f32> = (0..n).map(|i| ((i as f32 + 0.5) / n as f32 - 0.5) * raio).collect();
    let k = 1.0 / ((n * n) as f32 * 127.5);
    for y in 0..h {
        for x in 0..w {
            let mut t = [0f32; 3];
            for j in &desl {
                for i in &desl {
                    let (px, py) = (x as f32 + i, y as f32 + j);
                    let sx = a[0] + px * (b[0] - a[0]) + py * (d[0] - a[0]) - 0.5;
                    let sy = a[1] + px * (b[1] - a[1]) + py * (d[1] - a[1]) - 0.5;
                    let (fx, fy) = (sx.clamp(0.0, img.w as f32 - 1.0), sy.clamp(0.0, img.h as f32 - 1.0));
                    let (x0, y0) = (fx as usize, fy as usize);
                    let (x1, y1) = ((x0 + 1).min(img.w - 1), (y0 + 1).min(img.h - 1));
                    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
                    for (qx, qy, q) in [
                        (x0, y0, (1.0 - tx) * (1.0 - ty)),
                        (x1, y0, tx * (1.0 - ty)),
                        (x0, y1, (1.0 - tx) * ty),
                        (x1, y1, tx * ty),
                    ] {
                        let c = img.ponto(qx, qy);
                        for z in 0..3 {
                            t[z] += c[z] as f32 * q;
                        }
                    }
                }
            }
            let q = y * passo + x;
            e[q] = t[2] * k - 1.0;
            e[plano + q] = t[1] * k - 1.0;
            e[2 * plano + q] = t[0] * k - 1.0;
        }
    }
}
