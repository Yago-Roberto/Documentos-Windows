// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! As cores da janela, o destaque, a transparência do Mica e o controle de zoom. Nada aqui depende da janela.
//! As contas do destaque e da transparência vieram do FCE, do mesmo autor (Yago-Roberto/fce-estrutural, licença MIT).

/// 0xRRGGBB, já opaca.
pub type Cor = u32;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tema {
    pub escuro: bool,
    /// A janela, o menu e a barra de título. É a cor que o Mica substitui.
    pub fundo: Cor,
    /// A área de conteúdo.
    pub camada: Cor,
    pub cartao: Cor,
    pub linha: Cor,
    pub texto: Cor,
    pub apagado: Cor,
    /// Texto e ícone de um controle que não pode ser usado agora.
    pub desligado: Cor,
    /// Mouse em cima e item escolhido.
    pub alto: Cor,
    pub controle: Cor,
    pub borda: Cor,
    pub borda_baixo: Cor,
    /// Em volta das páginas.
    pub mesa: Cor,
    pub menu: Cor,
    pub primaria: Cor,
    pub na_primaria: Cor,
    /// O destaque bem fraco, atrás de uma página escolhida.
    pub cont: Cor,
    pub erro: Cor,
}

pub const CLARO: Tema = Tema {
    escuro: false,
    fundo: 0xF3F3F3,
    camada: 0xF9F9F9,
    cartao: 0xFFFFFF,
    linha: 0xE5E5E5,
    texto: 0x1B1B1B,
    apagado: 0x5C5C5C,
    desligado: 0xA0A0A0,
    alto: 0xEAEAEA,
    controle: 0xFEFEFE,
    borda: 0xDADADA,
    borda_baixo: 0xBDBDBD,
    mesa: 0xEBEBEB,
    menu: 0xFCFCFC,
    primaria: 0x005FB8,
    na_primaria: 0xFFFFFF,
    cont: 0xDCE9F5,
    erro: 0xB3261E,
};
pub const ESCURO: Tema = Tema {
    escuro: true,
    fundo: 0x202020,
    camada: 0x272727,
    cartao: 0x323232,
    linha: 0x3D3D3D,
    texto: 0xFFFFFF,
    apagado: 0xC8C8C8,
    desligado: 0x787878,
    alto: 0x2E2E2E,
    controle: 0x373737,
    borda: 0x454545,
    borda_baixo: 0x454545,
    mesa: 0x1C1C1C,
    menu: 0x2C2C2C,
    primaria: 0x60CDFF,
    na_primaria: 0x000000,
    cont: 0x38474F,
    erro: 0xF2B8B5,
};

/// Os sete tons da cor de destaque do Windows, do mais claro ao mais escuro.
pub type Tons = [Cor; 7];

/// A cor de destaque da janela.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Destaque {
    Windows(Tons),
    /// A cor do ícone do programa.
    Framboesa,
    /// O Windows não disse qual é a dele.
    Padrao,
}

fn luminancia(c: Cor) -> f64 {
    let l = |v: u32| {
        let x = f64::from(v & 255) / 255.0;
        if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * l(c >> 16) + 0.7152 * l(c >> 8) + 0.0722 * l(c)
}

pub fn contraste(a: Cor, b: Cor) -> f64 {
    let (a, b) = (luminancia(a), luminancia(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// [k] de [a] e o resto de [b].
pub fn mistura(a: Cor, b: Cor, k: f64) -> Cor {
    [16, 8, 0].iter().fold(0, |s, d| s << 8 | (f64::from(a >> d & 255) * k + f64::from(b >> d & 255) * (1.0 - k)).round() as u32)
}

/// As cores da janela. Como no Fluent, o destaque é um tom abaixo da cor escolhida no claro e dois acima no escuro.
pub fn tema(escuro: bool, d: Destaque) -> Tema {
    let t = if escuro { ESCURO } else { CLARO };
    let alvo = match (d, escuro) {
        (Destaque::Windows(l), false) => l[4],
        (Destaque::Windows(l), true) => l[1],
        (Destaque::Framboesa, false) => 0xD6246A,
        (Destaque::Framboesa, true) => 0xFF9DBE,
        (Destaque::Padrao, _) => t.primaria,
    };
    let ponta = if escuro { 0xFFFFFF } else { 0 };
    // Ele também é letra e marca em cima destes fundos
    let le = |c: &Cor| [t.fundo, t.camada, t.cartao, t.mesa, t.alto].iter().all(|f| contraste(*c, *f) >= 4.5);
    let primaria = (0..=20).map(|i| mistura(ponta, alvo, f64::from(i) / 20.0)).find(le).unwrap_or(t.texto);
    let na_primaria = if contraste(primaria, 0xFFFFFF) >= contraste(primaria, 0) { 0xFFFFFF } else { 0 };
    Tema { primaria, na_primaria, cont: mistura(primaria, t.cartao, if escuro { 0.22 } else { 0.14 }), ..t }
}

/// Dá transparência ao fundo da janela para o Mica aparecer (BGRA). Dentro das áreas [opacas], com o raio dos cantos no
/// fim, nada muda; fora, cada cor vira a
/// de maior transparência que, sobre [fundo], daria a mesma cor: texto e botões ficam como estavam e o fundo some.
pub fn vidro(px: &mut [u8], larg: i32, opacas: &[[i32; 5]], fundo: Cor) {
    let b = [fundo & 255, fundo >> 8 & 255, fundo >> 16 & 255].map(|v| v as f32);
    let cru = [b[0] as u8, b[1] as u8, b[2] as u8];
    let grava = |p: &mut [u8], a: f32| {
        let alfa = (a * 255.0).round().clamp(0.0, 255.0);
        for i in 0..3 {
            p[i] = (p[i] as f32 - (1.0 - a) * b[i]).round().clamp(0.0, alfa) as u8;
        }
        p[3] = alfa as u8;
    };
    for (y, linha) in px.chunks_exact_mut(larg as usize * 4).enumerate() {
        let y = y as i32;
        let mut x = 0;
        while x < larg {
            // Um canto de uma área pode estar no meio de outra: vale a que cobre mais
            let mut cobertura: Option<f32> = None;
            let mut fim = x + 1;
            for &[cx, cy, cw, ch, r] in opacas.iter().filter(|c| x >= c[0] && x < c[0] + c[2] && y >= c[1] && y < c[1] + c[3]) {
                let (dx, dy) = ((x - cx).min(cx + cw - 1 - x), (y - cy).min(cy + ch - 1 - y));
                if dx >= r || dy >= r {
                    // O miolo: até a borda direita, ou até o canto dela
                    cobertura = Some(1.0);
                    fim = if dy >= r { cx + cw } else { cx + cw - r }.clamp(x + 1, larg);
                    break;
                }
                let raio = r as f32;
                let d = ((raio - dx as f32 - 0.5).powi(2) + (raio - dy as f32 - 0.5).powi(2)).sqrt();
                cobertura = Some(cobertura.unwrap_or(0.0).max((raio + 0.5 - d).clamp(0.0, 1.0)));
            }
            let p = &mut linha[x as usize * 4..fim as usize * 4];
            match cobertura {
                Some(k) if k >= 1.0 => p.chunks_exact_mut(4).for_each(|q| q[3] = 255),
                _ if p[..3] == cru => p.fill(0),
                _ => {
                    let falta = |i: usize| {
                        let c = p[i] as f32;
                        if c > b[i] { (c - b[i]) / (255.0 - b[i]) } else if c < b[i] { (b[i] - c) / b[i] } else { 0.0 }
                    };
                    let a = (0..3).map(falta).fold(0.0, f32::max);
                    grava(p, a.max(cobertura.unwrap_or(0.0)));
                }
            }
            x = fim;
        }
    }
}

/// O zoom em cada ponta do controle deslizante. Os 100% ficam no meio.
pub const FAIXA: (f32, f32) = (0.25, 4.0);

/// O lugar do zoom no controle, de 0 a 1.
pub fn do_zoom(z: f32) -> f32 {
    ((z / FAIXA.0).ln() / (FAIXA.1 / FAIXA.0).ln()).clamp(0.0, 1.0)
}

pub fn para_zoom(k: f32) -> f32 {
    FAIXA.0 * (FAIXA.1 / FAIXA.0).powf(k.clamp(0.0, 1.0))
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Azul de fábrica, amarelo (claro demais) e preto (escuro demais).
    const TONS: [Tons; 3] = [
        [0x99EBFF, 0x4CC2FF, 0x0091F8, 0x0078D4, 0x0067C0, 0x003E92, 0x001A68],
        [0xFFF2A0, 0xFFE94D, 0xFFDF10, 0xFFB900, 0xE0A200, 0xA87900, 0x6B4D00],
        [0x606060, 0x404040, 0x202020, 0, 0, 0, 0],
    ];

    #[test]
    fn da_para_ler_tudo() {
        for escuro in [false, true] {
            for d in TONS.map(Destaque::Windows).into_iter().chain([Destaque::Framboesa, Destaque::Padrao]) {
                let t = tema(escuro, d);
                for f in [t.fundo, t.camada, t.cartao, t.alto, t.controle, t.mesa, t.menu] {
                    for c in [t.texto, t.apagado] {
                        assert!(contraste(c, f) >= 4.5, "{c:06x} em {f:06x}");
                    }
                }
                assert!(contraste(t.texto, t.cont) >= 4.5);
                for f in [t.fundo, t.camada, t.cartao, t.alto, t.mesa] {
                    assert!(contraste(t.primaria, f) >= 4.5, "{:06x} em {f:06x}, {d:?}", t.primaria);
                }
                assert!(contraste(t.na_primaria, t.primaria) >= 4.5, "{d:?}");
                assert!(contraste(t.erro, t.cartao) >= 4.5 && contraste(t.erro, t.camada) >= 4.5);
            }
        }
    }

    #[test]
    fn destaque_segue_a_escolha() {
        let azul = Destaque::Windows(TONS[0]);
        assert_eq!((tema(false, azul).primaria, tema(true, azul).primaria), (0x0067C0, 0x4CC2FF));
        assert_eq!((tema(false, Destaque::Padrao), tema(true, Destaque::Padrao).primaria), (Tema { cont: tema(false, Destaque::Padrao).cont, ..CLARO }, 0x60CDFF));
        assert_eq!(tema(true, Destaque::Framboesa).primaria, 0xFF9DBE);
    }

    /// Sobre a cor de fundo, o resultado é o desenho original.
    #[test]
    fn vidro_conserva_o_desenho() {
        for p in [CLARO, ESCURO] {
            let (w, h) = (40i32, 30i32);
            let dentro = |x: i32, y: i32| (10..30).contains(&x) && (8..26).contains(&y);
            let cor = |x: i32, y: i32| if dentro(x, y) { p.cartao } else { [p.fundo, p.texto, p.primaria, p.controle][(x + 3 * y) as usize % 4] };
            // O GDI deixa a transparência com qualquer valor
            let crua: Vec<u8> = (0..w * h)
                .flat_map(|i| {
                    let c = cor(i % w, i / w);
                    [c as u8, (c >> 8) as u8, (c >> 16) as u8, (i % 256) as u8]
                })
                .collect();
            let mut px = crua.clone();
            vidro(&mut px, w, &[[10, 8, 20, 18, 5]], p.fundo);
            for (i, q) in px.chunks_exact(4).enumerate() {
                let (x, y) = (i as i32 % w, i as i32 / w);
                let volta = (0..3).fold(0, |s, k| {
                    s << 8 | (f64::from(q[2 - k]) + f64::from(255 - q[3]) / 255.0 * f64::from(p.fundo >> (16 - 8 * k) & 255)).round() as u32
                });
                for d in [16, 8, 0] {
                    assert!((volta >> d & 255).abs_diff(cor(x, y) >> d & 255) <= 2, "{x},{y}: {volta:06x} {:06x}", cor(x, y));
                }
                if (15..25).contains(&x) && dentro(x, y) {
                    assert_eq!(q[3], 255);
                }
                if cor(x, y) == p.fundo {
                    assert_eq!(q, [0, 0, 0, 0]);
                }
            }
        }
    }

    #[test]
    fn vidro_nao_fura_uma_area_embaixo_de_outra() {
        let c = 0x2C2C2Cu32.to_le_bytes();
        let mut px = [c[0], c[1], c[2], 0].repeat(20 * 20);
        // O canto da segunda área cai no meio da primeira
        vidro(&mut px, 20, &[[0, 0, 40, 40, 4], [8, 8, 10, 10, 4]], ESCURO.fundo);
        assert_eq!(px[(8 * 20 + 8) * 4 + 3], 255);
        assert_eq!(px[3], 14, "o canto da primeira fica quase transparente");
    }

    #[test]
    fn vidro_sem_raio_tem_canto_reto() {
        let c = ESCURO.camada.to_le_bytes();
        let mut px = [c[0], c[1], c[2], 0].repeat(10 * 10);
        vidro(&mut px, 10, &[[2, 2, 8, 8, 0]], ESCURO.fundo);
        assert_eq!(px[(2 * 10 + 2) * 4 + 3], 255);
        assert!(px[(10 + 2) * 4 + 3] < 20);
    }

    #[test]
    fn zoom_vai_e_volta() {
        assert_eq!((do_zoom(0.25), do_zoom(4.0)), (0.0, 1.0));
        assert!((do_zoom(1.0) - 0.5).abs() < 1e-6 && (para_zoom(0.5) - 1.0).abs() < 1e-6);
        assert_eq!((do_zoom(0.1), do_zoom(16.0)), (0.0, 1.0));
        for z in [0.25, 0.5, 0.9, 1.0, 1.7, 4.0] {
            assert!((para_zoom(do_zoom(z)) - z).abs() < 1e-4);
        }
    }
}
