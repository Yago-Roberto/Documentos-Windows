// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Desenho na tela: cores, cantos redondos, texto e ícones. As medidas são em pontos de tela a 100%; aqui elas viram os
//! pontos reais do monitor, para nada sair borrado.

use std::collections::HashMap;

use fltk::enums::{Color, ColorDepth, Font};
use fltk::image::RgbImage;
use fltk::prelude::*;
use fltk::{draw, enums};
use nucleo::Imagem;
use nucleo::leitor::desenho;

use crate::icones::{self, Icone};

/// Um retângulo: esquerda, alto, largura e altura.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}

impl R {
    pub fn tem(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    /// Menor em [d] de cada lado; negativo aumenta.
    pub fn dentro(&self, d: f32) -> R {
        r(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    pub fn dir(&self) -> f32 {
        self.x + self.w
    }
    pub fn pe(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn cruza(&self, o: &R) -> bool {
        self.x < o.dir() && o.x < self.dir() && self.y < o.pe() && o.y < self.pe()
    }
}

pub type Cor = u32;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tema {
    pub escuro: bool,
    pub fundo: Cor,
    pub cartao: Cor,
    pub texto: Cor,
    pub apagado: Cor,
    pub alto: Cor,
    pub linha: Cor,
    pub mesa: Cor,
    pub primaria: Cor,
    pub na_primaria: Cor,
    /// O círculo dos ícones das ferramentas, e o ícone em cima dele.
    pub cont: Cor,
    pub no_cont: Cor,
    pub erro: Cor,
}

pub const CLARO: Tema = Tema {
    escuro: false,
    fundo: 0xF2F2F2,
    cartao: 0xFAFAFA,
    texto: 0x000000,
    apagado: 0x636363,
    alto: 0xE6E6E6,
    linha: 0xDADADA,
    mesa: 0xE2E3E5,
    primaria: 0x294173,
    na_primaria: 0xFFFFFF,
    cont: 0xD6E0F5,
    no_cont: 0x1D3466,
    erro: 0xB3261E,
};
pub const ESCURO: Tema = Tema {
    escuro: true,
    fundo: 0x000000,
    cartao: 0x1A1A1A,
    texto: 0xFFFFFF,
    apagado: 0xA3A3A3,
    alto: 0x303030,
    linha: 0x3B3B3B,
    mesa: 0x0F0F0F,
    primaria: 0x96B4FA,
    na_primaria: 0x0B1F4B,
    cont: 0x2350A4,
    no_cont: 0xE3EBFF,
    erro: 0xF2B8B5,
};

/// As letras do programa. As duas últimas tomam o lugar de fontes que ele não usa.
pub const NORMAL: Font = Font::Helvetica;
pub const FORTE: Font = Font::HelveticaBold;
pub const LEVE: Font = Font::Times;
pub const FIXA: Font = Font::Courier;

pub fn cor(c: Cor) -> Color {
    Color::from_hex(c)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lado {
    Esquerda,
    Centro,
    Direita,
}

pub struct Tela {
    pub esc: f32,
    pub tema: Tema,
    cantos: HashMap<(i32, Cor, bool), [RgbImage; 4]>,
    icones: HashMap<(Icone, i32, Cor, bool), RgbImage>,
}

/// Quanto de um ponto fica dentro do quarto de círculo de raio [raio] com centro no canto de baixo à direita.
fn cobre(x: i32, y: i32, raio: i32) -> f32 {
    let (dx, dy) = ((raio - x) as f32 - 0.5, (raio - y) as f32 - 0.5);
    (raio as f32 + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0)
}

fn rgba(b: &[u8], w: i32, h: i32) -> Option<RgbImage> {
    RgbImage::new(b, w, h, ColorDepth::Rgba8).ok()
}

impl Tela {
    pub fn nova(esc: f32, tema: Tema) -> Tela {
        let f: &[(Font, &str)] = if cfg!(windows) {
            &[(NORMAL, "Segoe UI"), (FORTE, "Segoe UI Semibold"), (LEVE, "Segoe UI Light"), (FIXA, "Consolas")]
        } else {
            &[(NORMAL, " Liberation Sans"), (FORTE, "BLiberation Sans"), (LEVE, " Liberation Sans"), (FIXA, " Liberation Mono")]
        };
        for (slot, nome) in f {
            Font::set_font(*slot, nome);
        }
        Tela { esc, tema, cantos: HashMap::new(), icones: HashMap::new() }
    }

    pub fn mudar(&mut self, esc: f32, tema: Tema) {
        (self.esc, self.tema) = (esc, tema);
        self.cantos.clear();
        self.icones.clear();
    }

    pub fn p(&self, v: f32) -> i32 {
        (v * self.esc).round() as i32
    }

    /// As bordas em pontos reais, para dois retângulos vizinhos não deixarem vão.
    pub fn px(&self, a: R) -> (i32, i32, i32, i32) {
        let (x, y) = (self.p(a.x), self.p(a.y));
        (x, y, self.p(a.dir()) - x, self.p(a.pe()) - y)
    }

    pub fn cheio(&self, a: R, c: Cor) {
        let (x, y, w, h) = self.px(a);
        draw::draw_rect_fill(x, y, w, h, cor(c));
    }

    /// Linha de um ponto real, para dividir itens.
    pub fn linha(&self, x: f32, y: f32, w: f32) {
        draw::draw_rect_fill(self.p(x), self.p(y), self.p(w), self.p(1.0).max(1), cor(self.tema.linha));
    }

    fn canto(&mut self, raio: i32, c: Cor, avesso: bool) -> &mut [RgbImage; 4] {
        self.cantos.entry((raio, c, avesso)).or_insert_with(|| {
            std::array::from_fn(|q| {
                let mut b = Vec::with_capacity((raio * raio * 4) as usize);
                for y in 0..raio {
                    for x in 0..raio {
                        let k = cobre(if q % 2 == 0 { x } else { raio - 1 - x }, if q < 2 { y } else { raio - 1 - y }, raio);
                        let a = if avesso { 1.0 - k } else { k };
                        b.extend([(c >> 16) as u8, (c >> 8) as u8, c as u8, (a * 255.0) as u8]);
                    }
                }
                rgba(&b, raio, raio).expect("o canto tem o tamanho certo")
            })
        })
    }

    pub fn redondo(&mut self, a: R, raio: f32, c: Cor) {
        let (x, y, w, h) = self.px(a);
        let q = self.p(raio).min(w / 2).min(h / 2);
        if q < 1 {
            return self.cheio(a, c);
        }
        let k = cor(c);
        draw::draw_rect_fill(x + q, y, w - 2 * q, h, k);
        draw::draw_rect_fill(x, y + q, q, h - 2 * q, k);
        draw::draw_rect_fill(x + w - q, y + q, q, h - 2 * q, k);
        for (i, s) in self.canto(q, c, false).iter_mut().enumerate() {
            let (dx, dy) = (if i % 2 == 0 { 0 } else { w - q }, if i < 2 { 0 } else { h - q });
            s.draw(x + dx, y + dy, q, q);
        }
    }

    /// Cartão com borda fina.
    pub fn contornado(&mut self, a: R, raio: f32, c: Cor, borda: Cor, grossura: f32) {
        self.redondo(a, raio, borda);
        self.redondo(a.dentro(grossura), raio - grossura, c);
    }

    /// Cobre os cantos de uma área já desenhada, para ela parecer arredondada.
    pub fn aparar(&mut self, a: R, raio: f32, fora: Cor) {
        let (x, y, w, h) = self.px(a);
        let q = self.p(raio);
        for (i, s) in self.canto(q, fora, true).iter_mut().enumerate() {
            let (dx, dy) = (if i % 2 == 0 { 0 } else { w - q }, if i < 2 { 0 } else { h - q });
            s.draw(x + dx, y + dy, q, q);
        }
    }

    /// Cor por cima do que já está desenhado, com transparência de 0 a 255.
    pub fn veu(&self, a: R, c: Cor, alfa: u8) {
        let (x, y, w, h) = self.px(a);
        // Só a parte visível: uma seleção em zoom alto pode ser muito maior que a janela
        let (cx, cy, cw, ch) = draw_clip(x, y, w, h);
        if cw <= 0 || ch <= 0 {
            return;
        }
        let b = [(c >> 16) as u8, (c >> 8) as u8, c as u8, alfa].repeat((cw * ch) as usize);
        if let Some(mut i) = rgba(&b, cw, ch) {
            i.draw(cx, cy, cw, ch);
        }
    }

    pub fn icone(&mut self, i: Icone, cx: f32, cy: f32, lado: f32, c: Cor) {
        self.icone_de(i, cx, cy, lado, c, false);
    }

    pub fn icone_de(&mut self, i: Icone, cx: f32, cy: f32, lado: f32, c: Cor, espelho: bool) {
        let n = self.p(lado);
        let (x, y) = (self.p(cx) - n / 2, self.p(cy) - n / 2);
        let img = self.icones.entry((i, n, c, espelho)).or_insert_with(|| {
            let m = desenho(&icones::svg(i), n as f32 / 24.0).unwrap_or(Imagem { w: 1, h: 1, rgb: vec![255; 3] });
            let b: Vec<u8> = (0..m.h)
                .flat_map(|y| (0..m.w).map(move |x| (x, y)))
                .flat_map(|(x, y)| {
                    let a = 255 - m.ponto(if espelho { m.w - 1 - x } else { x }, y)[0];
                    [(c >> 16) as u8, (c >> 8) as u8, c as u8, a]
                })
                .collect();
            rgba(&b, m.w as i32, m.h as i32).expect("o ícone tem o tamanho certo")
        });
        img.draw(x, y, n, n);
    }

    fn fonte(&self, f: Font, tam: f32) {
        draw::set_font(f, self.p(tam));
    }

    /// Largura do texto, em pontos de tela a 100%.
    pub fn largura(&self, s: &str, f: Font, tam: f32) -> f32 {
        self.fonte(f, tam);
        draw::width(s) as f32 / self.esc
    }

    /// O texto cortado com reticências para caber em [max].
    pub fn cabe(&self, s: &str, f: Font, tam: f32, max: f32) -> String {
        if self.largura(s, f, tam) <= max {
            return s.into();
        }
        let l: Vec<char> = s.chars().collect();
        let (mut a, mut b) = (0, l.len());
        while a < b {
            let m = (a + b).div_ceil(2);
            let t: String = l[..m].iter().collect::<String>() + "…";
            if self.largura(&t, f, tam) <= max { a = m } else { b = m - 1 }
        }
        l[..a].iter().collect::<String>() + "…"
    }

    /// Escreve numa linha centrada em [cy]. [x] é a ponta do [lado] pedido.
    #[allow(clippy::too_many_arguments)]
    pub fn escrever(&self, s: &str, x: f32, cy: f32, f: Font, tam: f32, c: Cor, lado: Lado) {
        self.fonte(f, tam);
        let w = draw::width(s) as i32;
        let x = match lado {
            Lado::Esquerda => self.p(x),
            Lado::Centro => self.p(x) - w / 2,
            Lado::Direita => self.p(x) - w,
        };
        draw::set_draw_color(cor(c));
        // A linha de base fica onde a letra maiúscula parece centrada
        draw::draw_text(s, x, self.p(cy) + (self.p(tam) as f32 * 0.36).round() as i32);
    }

    /// Escreve em várias linhas dentro de [w] e devolve a altura usada.
    #[allow(clippy::too_many_arguments)]
    pub fn paragrafo(&self, s: &str, x: f32, y: f32, w: f32, f: Font, tam: f32, c: Cor, pintar: bool) -> f32 {
        let passo = tam * 1.45;
        let mut n = 0.0;
        for bloco in s.split('\n') {
            let mut linha = String::new();
            for p in bloco.split(' ') {
                let junto = if linha.is_empty() { p.to_string() } else { format!("{linha} {p}") };
                if !linha.is_empty() && self.largura(&junto, f, tam) > w {
                    if pintar {
                        self.escrever(&linha, x, y + (n + 0.5) * passo, f, tam, c, Lado::Esquerda);
                    }
                    n += 1.0;
                    linha = p.into();
                } else {
                    linha = junto;
                }
            }
            if pintar {
                let linha = self.cabe(&linha, f, tam, w);
                self.escrever(&linha, x, y + (n + 0.5) * passo, f, tam, c, Lado::Esquerda);
            }
            n += 1.0;
        }
        n * passo
    }

    pub fn recortar(&self, a: R) {
        let (x, y, w, h) = self.px(a);
        draw::push_clip(x, y, w, h);
    }

    /// Desenha a imagem esticada em [a].
    pub fn imagem(&self, i: &mut RgbImage, a: R) {
        let (x, y, w, h) = self.px(a);
        if w < 1 || h < 1 {
            return;
        }
        // Um ponto de diferença é só arredondamento: esticar por causa dele borraria a letra
        let (dw, dh) = (i.data_w(), i.data_h());
        let (iw, ih) = if (dw - w).abs() <= 2 && (dh - h).abs() <= 2 { (dw, dh) } else { (w, h) };
        if (dw, dh) != (iw, ih) && iw as i64 * ih as i64 > 6_000_000 {
            return pedaco(i, x, y, w, h);
        }
        if (i.w(), i.h()) != (iw, ih) {
            i.scale(iw, ih, false, true);
        }
        draw::push_clip(x, y, w, h);
        i.draw(x, y, iw, ih);
        draw::pop_clip();
    }

    /// Uma linha solta, como a da caneta, em pontos de tela a 100%.
    pub fn traco(&self, pontos: &[(f32, f32)], grossura: f32, c: Cor) {
        draw::set_draw_color(cor(c));
        draw::set_line_style(draw::LineStyle::Solid | draw::LineStyle::CapRound | draw::LineStyle::JoinRound, self.p(grossura).max(1));
        for p in pontos.windows(2) {
            draw::draw_line(self.p(p[0].0), self.p(p[0].1), self.p(p[1].0), self.p(p[1].1));
        }
        draw::set_line_style(draw::LineStyle::Solid, 0);
    }

    /// Borda tracejada de cantos redondos, para o lugar de soltar arquivos.
    pub fn tracejado(&self, a: R, raio: f32, c: Cor) {
        let q = raio.min(a.w / 2.0).min(a.h / 2.0);
        let mut l = Vec::new();
        for (cx, cy, de) in [(a.dir() - q, a.y + q, 270), (a.dir() - q, a.pe() - q, 0), (a.x + q, a.pe() - q, 90), (a.x + q, a.y + q, 180)] {
            l.extend((0..=18).map(|k| ((de + k * 5) as f32).to_radians()).map(|g| (cx + q * g.cos(), cy + q * g.sin())));
        }
        l.push(l[0]);
        // Anda pela borda e pinta quatro pontos a cada sete
        let mut andado = 0.0;
        for p in l.windows(2) {
            let (dx, dy) = (p[1].0 - p[0].0, p[1].1 - p[0].1);
            let n = (dx * dx + dy * dy).sqrt();
            let em = |d: f32| (p[0].0 + dx * d / n.max(0.001), p[0].1 + dy * d / n.max(0.001));
            let mut d = 0.0;
            while d < n {
                let fase = (andado + d) % 7.0;
                let passo = (if fase < 4.0 { 4.0 - fase } else { 7.0 - fase }).max(0.01).min(n - d);
                if fase < 4.0 {
                    self.traco(&[em(d), em(d + passo)], 1.0, c);
                }
                d += passo.max(0.01);
            }
            andado += n;
        }
    }

    pub fn moldura(&self, a: R, grossura: f32, c: Cor) {
        let (x, y, w, h) = self.px(a);
        let g = self.p(grossura).max(1);
        let c = cor(c);
        draw::draw_rect_fill(x, y, w, g, c);
        draw::draw_rect_fill(x, y + h - g, w, g, c);
        draw::draw_rect_fill(x, y, g, h, c);
        draw::draw_rect_fill(x + w - g, y, g, h, c);
    }
}

/// Estica só o que aparece na janela: a página inteira ampliada não caberia na memória.
fn pedaco(i: &RgbImage, x: i32, y: i32, w: i32, h: i32) {
    let (cx, cy, cw, ch) = draw_clip(x, y, w, h);
    if cw <= 0 || ch <= 0 {
        return;
    }
    let (dw, dh, d) = (i.data_w() as i64, i.data_h() as i64, i.depth() as i64);
    let (kx, ky) = (w as f64 / dw as f64, h as f64 / dh as f64);
    let faixa = |de: i32, tam: i32, k: f64, max: i64| (((de as f64 / k) as i64).min(max - 1), (((de + tam) as f64 / k).ceil() as i64).min(max));
    let ((x0, x1), (y0, y1)) = (faixa(cx - x, cw, kx, dw), faixa(cy - y, ch, ky, dh));
    let b = i.to_rgb_data();
    let l: Vec<u8> = (y0..y1).flat_map(|l| &b[((l * dw + x0) * d) as usize..((l * dw + x1) * d) as usize]).copied().collect();
    if let Ok(mut p) = RgbImage::new(&l, (x1 - x0) as i32, (y1 - y0) as i32, i.depth()) {
        let (px, py) = ((x0 as f64 * kx) as i32, (y0 as f64 * ky) as i32);
        let (pw, ph) = ((x1 as f64 * kx) as i32 - px, (y1 as f64 * ky) as i32 - py);
        p.scale(pw, ph, false, true);
        p.draw(x + px, y + py, pw, ph);
    }
}

/// A parte do retângulo que está dentro da janela.
fn draw_clip(x: i32, y: i32, w: i32, h: i32) -> (i32, i32, i32, i32) {
    let (jw, jh) = fltk::app::first_window().map_or((i32::MAX, i32::MAX), |j| (j.w(), j.h()));
    let (x0, y0) = (x.max(0), y.max(0));
    (x0, y0, (x + w).min(jw) - x0, (y + h).min(jh) - y0)
}

/// Uma imagem do núcleo pronta para a tela.
pub fn para_tela(i: &Imagem) -> Option<RgbImage> {
    RgbImage::new(&i.rgb, i.w as i32, i.h as i32, enums::ColorDepth::Rgb8).ok()
}

/// O ícone da janela, com os cantos redondos.
pub fn icone_do_programa() -> Option<RgbImage> {
    let m = desenho(icones::PROGRAMA, 64.0 / 72.0).ok()?;
    let (n, raio) = (m.w as i32, 14);
    let mut b = Vec::new();
    for y in 0..m.h as i32 {
        for x in 0..n {
            let (dx, dy) = (x.min(n - 1 - x), y.min(m.h as i32 - 1 - y));
            let a = if dx < raio && dy < raio { cobre(dx, dy, raio) } else { 1.0 };
            b.extend(m.ponto(x as usize, y as usize));
            b.push((a * 255.0) as u8);
        }
    }
    rgba(&b, n, m.h as i32)
}
