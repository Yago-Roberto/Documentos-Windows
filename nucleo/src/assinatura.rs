// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Prepara a imagem de uma assinatura: tira o papel de trás e a sobra em volta.

use image::{Rgba, RgbaImage, imageops};

/// Nada quando não sobra nada visível.
pub fn preparar(img: &RgbaImage, tirar_fundo: bool) -> Option<RgbaImage> {
    let mut b = img.clone();
    if tirar_fundo {
        tirar_papel(&mut b);
    }
    let [x0, y0, x1, y1] = sobra(&b)?;
    Some(imageops::crop_imm(&b, x0, y0, x1 - x0, y1 - y0).to_image())
}

/// Verdadeiro se a imagem já vem recortada, e não só com um canto arredondado.
pub fn transparente(b: &RgbaImage) -> bool {
    b.pixels().filter(|p| p[3] < 128).count() > (b.width() * b.height()) as usize / 10
}

/// A assinatura desenhada com o mouse, em tinta [cor]. Os pontos e a [espessura] estão em pontos da imagem de [w] por [h].
pub fn de_tracos(tracos: &[Vec<(f32, f32)>], w: u32, h: u32, espessura: f32, cor: [u8; 3]) -> RgbaImage {
    let mut b = RgbaImage::from_pixel(w, h, Rgba([cor[0], cor[1], cor[2], 0]));
    let raio = espessura / 2.0;
    for t in tracos {
        let fim = t.last().copied();
        for ((ax, ay), (bx, by)) in t.iter().copied().zip(t.iter().copied().skip(1).chain(fim)) {
            let (dx, dy) = (bx - ax, by - ay);
            let folga = raio + 1.0;
            let faixa = |a: f32, b: f32, max: u32| ((a.min(b) - folga).max(0.0) as u32, ((a.max(b) + folga).max(0.0) as u32 + 1).min(max));
            let ((x0, x1), (y0, y1)) = (faixa(ax, bx, w), faixa(ay, by, h));
            for y in y0..y1 {
                for x in x0..x1 {
                    let (px, py) = (x as f32 + 0.5 - ax, y as f32 + 0.5 - ay);
                    let n = dx * dx + dy * dy;
                    let k = if n > 0.0 { ((px * dx + py * dy) / n).clamp(0.0, 1.0) } else { 0.0 };
                    let d = ((px - k * dx).powi(2) + (py - k * dy).powi(2)).sqrt();
                    let a = ((raio + 0.5 - d).clamp(0.0, 1.0) * 255.0) as u8;
                    let p = b.get_pixel_mut(x, y);
                    p[3] = p[3].max(a);
                }
            }
        }
    }
    b
}

/// Deixa só a tinta. O filtro iguala a luz do papel e o leva ao branco; depois, cada ponto vira a cor da tinta com a
/// transparência que, sobre branco, dá a mesma cor de antes.
fn tirar_papel(b: &mut RgbaImage) {
    const GRAO: i32 = 28;
    let (w, h) = (b.width() as usize, b.height() as usize);
    let mut px: Vec<[u8; 3]> = b
        .pixels()
        .map(|p| {
            let a = p[3] as u32;
            [0, 1, 2].map(|k| ((p[k] as u32 * a + 255 * (255 - a)) / 255) as u8)
        })
        .collect();
    clarear(&mut px, w, h);
    for (p, c) in b.pixels_mut().zip(px) {
        let a = 255 - c.iter().copied().min().unwrap_or(255) as i32;
        // Abaixo disto é grão do papel; logo acima, a transparência cresce aos poucos para o traço não serrilhar
        *p = if a <= GRAO {
            Rgba([0; 4])
        } else {
            let [r, g, z] = c.map(|v| (255 - (255 - v as i32) * 255 / a).clamp(0, 255) as u8);
            Rgba([r, g, z, ((a - GRAO) * 255 / (200 - GRAO)).min(255) as u8])
        };
    }
}

/// Esquerda, alto, direita e baixo do que aparece, com uma folga pequena. Um cisco solto não conta.
fn sobra(b: &RgbaImage) -> Option<[u32; 4]> {
    let (w, h) = b.dimensions();
    let (mut col, mut lin) = (vec![0u32; w as usize], vec![0u32; h as usize]);
    for (x, y, _) in b.enumerate_pixels().filter(|p| p.2[3] > 40) {
        col[x as usize] += 1;
        lin[y as usize] += 1;
    }
    let minimo = (w.min(h) / 200).max(1);
    let pontas = |v: &[u32]| {
        let a = v.iter().position(|n| *n >= minimo)?;
        Some((a as u32, v.iter().rposition(|n| *n >= minimo)? as u32 + 1))
    };
    let ((x0, x1), (y0, y1)) = (pontas(&col)?, pontas(&lin)?);
    let f = ((x1 - x0).max(y1 - y0) / 60).max(2);
    Some([x0.saturating_sub(f), y0.saturating_sub(f), (x1 + f).min(w), (y1 + f).min(h)])
}

fn luz(p: [u8; 3]) -> i32 {
    (77 * p[0] as i32 + 150 * p[1] as i32 + 29 * p[2] as i32) >> 8
}

/// Tira a sombra e deixa o papel branco: estima a cor do papel em volta de cada ponto e divide por ela. A cor da tinta fica,
/// porque a divisão é a mesma conta para o papel e para o que está escrito nele.
fn clarear(px: &mut [[u8; 3]], w: usize, h: usize) {
    let passo = (w.max(h) / 110).max(4);
    let (gw, gh) = (w.div_ceil(passo), h.div_ceil(passo));
    let mut fundo = [vec![0f32; gw * gh], vec![0f32; gw * gh], vec![0f32; gw * gh]];
    // Cor do papel em cada quadradinho: a média dos pontos mais claros, que são os que não têm tinta
    for gy in 0..gh {
        for gx in 0..gw {
            let quadro = || (gy * passo..h.min((gy + 1) * passo)).flat_map(|y| (gx * passo..w.min((gx + 1) * passo)).map(move |x| y * w + x));
            let mut hist = [0u32; 256];
            let mut n = 0;
            for i in quadro() {
                hist[luz(px[i]) as usize] += 1;
                n += 1;
            }
            let (mut corte, mut acima) = (255, 0);
            while corte > 0 && ((acima + hist[corte]) as f32) < n as f32 * 0.3 {
                acima += hist[corte];
                corte -= 1;
            }
            let (mut soma, mut m) = ([0u32; 3], 0);
            for i in quadro().filter(|i| luz(px[*i]) >= corte as i32) {
                for k in 0..3 {
                    soma[k] += px[i][k] as u32;
                }
                m += 1;
            }
            for k in 0..3 {
                fundo[k][gy * gw + gx] = soma[k] as f32 / m.max(1) as f32;
            }
        }
    }
    // Papel típico, para não clarear uma parte escura como se fosse sombra
    let claros: Vec<f32> = (0..gw * gh).map(|i| (fundo[0][i] * 77.0 + fundo[1][i] * 150.0 + fundo[2][i] * 29.0) / 256.0).collect();
    let mut ordem = claros.clone();
    ordem.sort_by(f32::total_cmp);
    let tipico = ordem[((ordem.len() as f32 * 0.8) as usize).min(ordem.len() - 1)];
    preencher(&mut fundo, &claros, gw, gh, tipico);
    // O branco sai um pouco antes do papel estimado, para o grão do papel sumir; o meio escurece, para o traço fraco firmar
    let saida: Vec<u8> = (0..1025)
        .map(|i| {
            let t = ((i as f32 / 1024.0 * 1.12 - 0.12) / (0.98 - 0.12)).clamp(0.0, 1.0);
            (t * (0.72 + 0.28 * t) * 255.0) as u8
        })
        .collect();
    let grade = |v: usize, n: usize| {
        let f = ((v as f32 + 0.5) / passo as f32 - 0.5).clamp(0.0, n as f32 - 1.0);
        let i = (f as usize).min(n.saturating_sub(2));
        (i, (i + 1).min(n - 1), f - i as f32)
    };
    for y in 0..h {
        let (j, j2, ty) = grade(y, gh);
        for x in 0..w {
            let (i, i2, tx) = grade(x, gw);
            let p = &mut px[y * w + x];
            for k in 0..3 {
                let f = &fundo[k];
                let b = (f[j * gw + i] * (1.0 - tx) + f[j * gw + i2] * tx) * (1.0 - ty) + (f[j2 * gw + i] * (1.0 - tx) + f[j2 * gw + i2] * tx) * ty;
                p[k] = saida[((p[k] as f32 / b.max(12.0) / 1.12 * 1024.0) as usize).min(1024)];
            }
        }
    }
    limpar_beiras(px, w, h);
    nitidez(px, w, h);
}

/// Troca os quadradinhos cobertos por tinta pelo papel em volta e alisa o resultado.
fn preencher(fundo: &mut [Vec<f32>; 3], claros: &[f32], gw: usize, gh: usize, tipico: f32) {
    // Um quadradinho bem mais escuro que os vizinhos claros está coberto; sombra muda devagar e passa
    let teto = maximo(claros, gw, gh, (gw.max(gh) / 14).max(2));
    let peso: Vec<f32> = claros.iter().zip(&teto).map(|(c, t)| if *c >= t * 0.86 && *c >= tipico * 0.3 { 1.0 } else { 0.0 }).collect();
    if peso.iter().all(|p| *p == 0.0) {
        return;
    }
    for f in fundo.iter_mut() {
        f.iter_mut().zip(&peso).for_each(|(v, p)| *v *= p);
    }
    // Média em janelas cada vez maiores, até todos terem um valor
    let mut soma = [vec![0f32; claros.len()], vec![0f32; claros.len()], vec![0f32; claros.len()]];
    let mut visto = vec![false; claros.len()];
    let mut raio = 1;
    while raio < 2 * gw.max(gh) && visto.contains(&false) {
        let p = caixa(&peso, gw, gh, raio);
        let c = [0, 1, 2].map(|k| caixa(&fundo[k], gw, gh, raio));
        let minimo = if raio > gw.max(gh) { 0.0 } else { 0.24 };
        for i in 0..claros.len() {
            if !visto[i] && p[i] > minimo {
                visto[i] = true;
                (0..3).for_each(|k| soma[k][i] = c[k][i] / p[i]);
            }
        }
        raio *= 2;
    }
    for k in 0..3 {
        fundo[k] = caixa(&caixa(&soma[k], gw, gh, 1), gw, gh, 1);
    }
}

fn maximo(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let maior = |i: &mut dyn Iterator<Item = f32>| i.fold(0.0, f32::max);
    let faixa = |c: usize, n: usize| c.saturating_sub(r)..(c + r + 1).min(n);
    let a: Vec<f32> = (0..v.len()).map(|i| maior(&mut faixa(i % w, w).map(|u| v[i / w * w + u]))).collect();
    (0..v.len()).map(|i| maior(&mut faixa(i / w, h).map(|u| a[u * w + i % w]))).collect()
}

/// Média numa janela quadrada de raio [r].
fn caixa(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let l = w + 1;
    let mut s = vec![0f64; l * (h + 1)];
    for y in 0..h {
        let mut linha = 0.0;
        for x in 0..w {
            linha += v[y * w + x] as f64;
            s[(y + 1) * l + x + 1] = s[y * l + x + 1] + linha;
        }
    }
    (0..v.len())
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let (x0, x1, y0, y1) = (x.saturating_sub(r), w.min(x + r + 1), y.saturating_sub(r), h.min(y + r + 1));
            ((s[y1 * l + x1] - s[y0 * l + x1] - s[y1 * l + x0] + s[y0 * l + x0]) / ((x1 - x0) * (y1 - y0)) as f64) as f32
        })
        .collect()
}

/// A foto pode pegar uma lasca da mesa na beira. Ela só some quando o papel branco aparece logo depois.
fn limpar_beiras(px: &mut [[u8; 3]], w: usize, h: usize) {
    let mut trilha = |onde: &dyn Fn(usize) -> usize, limite: usize| {
        let n = (0..limite).take_while(|k| luz(px[onde(*k)]) < 200).count();
        if n > 0 && n < limite {
            // Mais dois pontos de folga para a transição entre a mesa e o papel
            (0..limite.min(n + 2)).for_each(|k| px[onde(k)] = [255; 3]);
        }
    };
    let (lx, ly) = ((w / 40).max(3).min(w), (h / 40).max(3).min(h));
    for y in 0..h {
        trilha(&|k| y * w + k, lx);
        trilha(&|k| y * w + w - 1 - k, lx);
    }
    for x in 0..w {
        trilha(&|k| k * w + x, ly);
        trilha(&|k| (h - 1 - k) * w + x, ly);
    }
}

/// Realce leve das bordas, medido na luz para não criar contornos coloridos.
fn nitidez(px: &mut [[u8; 3]], w: usize, h: usize) {
    let l: Vec<i32> = px.iter().map(|p| luz(*p)).collect();
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let i = y * w + x;
            let lados = l[i - 1] + l[i + 1] + l[i - w] + l[i + w];
            let cantos = l[i - w - 1] + l[i - w + 1] + l[i + w - 1] + l[i + w + 1];
            let d = (l[i] - (4 * l[i] + 2 * lados + cantos) / 16) * 7 / 10;
            if d.abs() > 2 {
                px[i] = px[i].map(|v| (v as i32 + d).clamp(0, 255) as u8);
            }
        }
    }
}
