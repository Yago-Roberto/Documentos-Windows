// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Um documento aberto: onde cada página fica, o que já foi desenhado e o que está selecionado.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;

use fltk::image::RgbImage;
use fltk::text::TextBuffer;
use nucleo::Imagem;
use nucleo::arquivo::nome;
use nucleo::comentarios::{Comentario, Forma};
use nucleo::medidas::{Medida, Tipo};
use nucleo::pdf::{Acerto, ItemSumario};

use crate::comparacao::Comparacao;
use crate::bancada::Qual;
use crate::medir::Medindo;
use crate::motor::{Conteudo, Motor, Pedido, Querer, Situacao};
use crate::tela::{R, r};

/// Pontos de tela por ponto de papel com zoom de 100%.
pub const PONTO: f32 = 96.0 / 72.0;
const VAO: f32 = 16.0;
/// Pontos de imagem que uma página inteira pode ter. Acima disto, a parte visível é desenhada à parte.
const MAXIMO: f32 = 14e6;
pub const LARGURA_MINI: f32 = 84.0;
pub const ZOOM: Range<f32> = 0.1..16.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Fase {
    Abrindo,
    Senha { errada: bool },
    Erro(String),
    /// Arquivo de outro programa.
    Externo,
    Texto,
    Pronta,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ferramenta {
    Marcar,
    Sublinhar,
    Riscar,
    Nota,
    Forma(Forma),
    Caneta,
    Texto,
    Tarjar,
    Numerar,
    Cortar,
    Medir(Tipo),
}

pub struct Desenhada {
    pub escala: f32,
    pub versao: u64,
    pub imagem: RgbImage,
}

/// Assinatura solta na página. [area] é esquerda, alto, largura e altura, em pontos do papel.
pub struct Posta {
    pub pagina: usize,
    pub png: Vec<u8>,
    pub imagem: RgbImage,
    pub area: R,
}

#[derive(Default)]
pub struct Busca {
    pub aberta: bool,
    pub texto: String,
    pub vez: u64,
    pub acertos: Vec<Acerto>,
    pub atual: usize,
    pub andando: bool,
}

pub struct Aba {
    pub id: u64,
    pub caminho: PathBuf,
    pub fase: Fase,
    pub motor: Option<Motor>,
    pub pdf: bool,
    pub tamanhos: Vec<(f32, f32)>,
    pub sumario: Vec<ItemSumario>,
    pub situacao: Situacao,
    /// Zero até a primeira vez que a página aparece, quando é ajustado à janela.
    pub zoom: f32,
    pub rolagem: (f32, f32),
    pub rolagem_painel: f32,
    /// Onde o alto da área das páginas estava no último desenho.
    pub alto: f32,
    pub folhas: HashMap<usize, Desenhada>,
    pub detalhe: Option<(usize, [i32; 4], Desenhada)>,
    pub minis: HashMap<usize, Desenhada>,
    pub conteudos: HashMap<usize, Conteudo>,
    pedidos: HashSet<(usize, u64)>,
    pub selecao: Option<(usize, Range<usize>)>,
    pub busca: Busca,
    pub ferramenta: Option<Ferramenta>,
    pub tarjas: Vec<(usize, R)>,
    /// As páginas escolhidas nas miniaturas, e a de onde o Shift conta.
    pub escolhidas: BTreeSet<usize>,
    pub ancora: usize,
    /// A parte da página que o corte deixa.
    pub corte: Option<(usize, R)>,
    pub medidas: Vec<Medida>,
    pub comentarios: Vec<Comentario>,
    /// A lista de comentários está aberta.
    pub lateral: bool,
    pub rolagem_lateral: f32,
    pub medindo: Medindo,
    pub comparacao: Option<Comparacao>,
    /// Quantas vezes o real é maior que o papel. Sem escolher, as medidas são as do papel.
    pub escala: Option<f32>,
    /// Os traços do desenho de cada página, ou nada se eles ainda não chegaram.
    pub linhas: HashMap<usize, Option<Vec<[f32; 4]>>>,
    pub posta: Option<Posta>,
    /// Anotação tocada: página, número e lugar.
    pub anotacao: Option<(usize, usize, R)>,
    pub texto: Option<TextBuffer>,
    /// Página para mostrar assim que o documento abrir.
    pub voltar_a: usize,
    pub fechar_ao_salvar: bool,
    pub tentou_senha: bool,
    /// A ferramenta que pediu este arquivo, para começar assim que ele abrir.
    pub depois: Option<Qual>,
}

impl Aba {
    pub fn nova(id: u64, caminho: PathBuf, voltar_a: usize) -> Aba {
        Aba {
            id,
            caminho,
            fase: Fase::Abrindo,
            motor: None,
            pdf: false,
            tamanhos: Vec::new(),
            sumario: Vec::new(),
            situacao: Situacao::default(),
            zoom: 0.0,
            rolagem: (0.0, 0.0),
            rolagem_painel: 0.0,
            alto: 0.0,
            folhas: HashMap::new(),
            detalhe: None,
            minis: HashMap::new(),
            conteudos: HashMap::new(),
            pedidos: HashSet::new(),
            selecao: None,
            busca: Busca::default(),
            ferramenta: None,
            tarjas: Vec::new(),
            escolhidas: BTreeSet::new(),
            ancora: 0,
            corte: None,
            medidas: Vec::new(),
            comentarios: Vec::new(),
            lateral: false,
            rolagem_lateral: 0.0,
            medindo: Medindo::default(),
            comparacao: None,
            escala: None,
            linhas: HashMap::new(),
            posta: None,
            anotacao: None,
            texto: None,
            voltar_a,
            fechar_ao_salvar: false,
            tentou_senha: false,
            depois: None,
        }
    }

    pub fn nome(&self) -> String {
        nome(&self.caminho)
    }

    pub fn pedir(&self, p: Pedido) {
        if let Some(m) = &self.motor {
            m.pedir(p);
        }
    }

    pub fn esquecer_desenhos(&mut self) {
        self.folhas.clear();
        self.minis.clear();
        self.detalhe = None;
    }

    pub fn esquecer_conteudos(&mut self) {
        self.conteudos.clear();
        self.linhas.clear();
        self.largar_medida();
        self.pedidos.clear();
    }

    // ---------- Onde cada página fica ----------

    /// Páginas por fileira.
    fn fileira(duas: bool) -> usize {
        if duas { 2 } else { 1 }
    }

    /// O lugar de cada página no rolo, e o tamanho do rolo.
    pub fn disposicao(&self, vista: &R, duas: bool) -> (Vec<R>, f32, f32) {
        let k = self.zoom * PONTO;
        let mut l = Vec::with_capacity(self.tamanhos.len());
        let (mut y, mut maior) = (20.0, 0f32);
        for f in self.tamanhos.chunks(Self::fileira(duas)) {
            let w: f32 = f.iter().map(|t| t.0 * k).sum::<f32>() + VAO * (f.len() - 1) as f32;
            let h = f.iter().map(|t| t.1 * k).fold(0.0, f32::max);
            let mut x = -w / 2.0;
            for t in f {
                l.push(r(x, y + (h - t.1 * k) / 2.0, t.0 * k, t.1 * k));
                x += t.0 * k + VAO;
            }
            maior = maior.max(w);
            y += h + VAO;
        }
        // Até aqui o meio era zero: agora a página mais larga define a esquerda
        let largura = (maior + 40.0).max(vista.w);
        for q in &mut l {
            q.x += largura / 2.0;
        }
        (l, largura, y + 4.0)
    }

    /// As páginas na tela, com a rolagem já descontada.
    pub fn visiveis(&self, vista: &R, duas: bool) -> Vec<(usize, R)> {
        let (l, ..) = self.disposicao(vista, duas);
        l.into_iter()
            .map(|q| r(q.x + vista.x - self.rolagem.0, q.y + vista.y - self.rolagem.1, q.w, q.h))
            .enumerate()
            .filter(|(_, q)| q.cruza(vista))
            .collect()
    }

    pub fn limitar(&mut self, vista: &R, duas: bool) {
        let (_, w, h) = self.disposicao(vista, duas);
        self.rolagem.0 = self.rolagem.0.clamp(0.0, (w - vista.w).max(0.0));
        self.rolagem.1 = self.rolagem.1.clamp(0.0, (h - vista.h).max(0.0));
    }

    /// A linha de opções empurra a área das páginas para [alto]: o que a pessoa vê fica onde estava.
    pub fn acompanhar(&mut self, alto: f32) {
        if self.alto > 0.0 && self.rolagem.1 > 0.0 {
            self.rolagem.1 = (self.rolagem.1 + alto - self.alto).max(0.0);
        }
        self.alto = alto;
    }

    /// Zoom em que a página atual ocupa a largura, ou cabe inteira.
    pub fn ajuste(&self, vista: &R, duas: bool, inteira: bool) -> f32 {
        let i = self.atual(vista, duas) / Self::fileira(duas) * Self::fileira(duas);
        let f = &self.tamanhos[i.min(self.tamanhos.len() - 1)..self.tamanhos.len().min(i + Self::fileira(duas))];
        let w: f32 = f.iter().map(|t| t.0 * PONTO).sum::<f32>();
        let h = f.iter().map(|t| t.1 * PONTO).fold(1.0, f32::max);
        let z = (vista.w - 48.0 - VAO * (f.len() - 1) as f32) / w.max(1.0);
        (if inteira { z.min((vista.h - 40.0) / h) } else { z }).clamp(ZOOM.start, ZOOM.end)
    }

    /// Muda o zoom sem tirar do lugar o ponto ([x], [y]) da tela.
    pub fn mudar_zoom(&mut self, novo: f32, vista: &R, duas: bool, x: f32, y: f32) {
        let novo = novo.clamp(ZOOM.start, ZOOM.end);
        let fixo = self.pagina_em(x, y, vista, duas).or_else(|| self.visiveis(vista, duas).into_iter().next());
        let antes = self.zoom;
        self.zoom = novo;
        if let Some((i, q)) = fixo {
            let (dx, dy) = ((x - q.x) / antes * novo, (y - q.y) / antes * novo);
            let n = self.disposicao(vista, duas).0[i];
            self.rolagem = (n.x + vista.x + dx - x, n.y + vista.y + dy - y);
        }
        self.limitar(vista, duas);
    }

    /// A página que ocupa o meio de cima da tela.
    pub fn atual(&self, vista: &R, duas: bool) -> usize {
        let meio = vista.y + vista.h * 0.35;
        let v = self.visiveis(vista, duas);
        v.iter().find(|(_, q)| q.pe() + VAO > meio).or(v.last()).map_or(0, |x| x.0)
    }

    pub fn ir_para(&mut self, pagina: usize, vista: &R, duas: bool) {
        if let Some(q) = self.disposicao(vista, duas).0.get(pagina) {
            self.rolagem.1 = q.y - 20.0;
            self.limitar(vista, duas);
        }
    }

    /// Traz para a tela um lugar da página, em pontos do papel.
    pub fn mostrar(&mut self, pagina: usize, x: f32, y: f32, vista: &R, duas: bool) {
        let Some(q) = self.disposicao(vista, duas).0.get(pagina).copied() else { return };
        let k = self.zoom * PONTO;
        let (tx, ty) = (q.x + x * k - self.rolagem.0, q.y + y * k - self.rolagem.1);
        if ty < 70.0 || ty > vista.h - 60.0 {
            self.rolagem.1 = q.y + y * k - vista.h / 3.0;
        }
        if tx < 20.0 || tx > vista.w - 80.0 {
            self.rolagem.0 = q.x + x * k - vista.w / 3.0;
        }
        self.limitar(vista, duas);
    }

    pub fn pagina_em(&self, x: f32, y: f32, vista: &R, duas: bool) -> Option<(usize, R)> {
        self.visiveis(vista, duas).into_iter().find(|(_, q)| q.tem(x, y))
    }

    /// Da tela para o papel.
    pub fn no_papel(&self, q: &R, x: f32, y: f32) -> (f32, f32) {
        let k = self.zoom * PONTO;
        ((x - q.x) / k, (y - q.y) / k)
    }

    /// Do papel para a tela.
    pub fn na_tela(&self, q: &R, a: R) -> R {
        let k = self.zoom * PONTO;
        r(q.x + a.x * k, q.y + a.y * k, a.w * k, a.h * k)
    }

    // ---------- O que falta desenhar ----------

    /// Pede os desenhos e o texto que faltam para o que está na tela.
    pub fn pedir_desenhos(&mut self, vista: &R, duas: bool, esc: f32, minis: &[usize]) {
        let v = self.visiveis(vista, duas);
        let versao = self.situacao.versao;
        let real = self.zoom * PONTO * esc;
        let mut l = Vec::new();
        let mut detalhe = None;
        for (i, q) in &v {
            let (w, h) = self.tamanhos[*i];
            let maxima = (MAXIMO / (w * h).max(1.0)).sqrt();
            // Com o detalhe por cima, a página inteira só aparece enquanto ele não chega: pode ser bem menor
            let escala = if real > maxima * 1.01 { maxima * 0.5 } else { real.min(maxima) };
            if !self.folhas.get(i).is_some_and(|d| d.versao == versao && (d.escala - escala).abs() < 1e-3) {
                l.push(Querer::Folha { pagina: *i, escala });
            }
            if real > maxima * 1.01 && detalhe.is_none() && q.tem(vista.cx(), vista.cy()) {
                let borda = |a: f32, b: f32, tam: f32| ((a * esc) as i32 - 96, ((b * esc) as i32 + 96).min((tam * real) as i32));
                let (x0, x1) = borda(vista.x - q.x, vista.dir() - q.x, w);
                let (y0, y1) = borda(vista.y - q.y, vista.pe() - q.y, h);
                let (x0, y0) = (x0.max(0), y0.max(0));
                detalhe = Some((*i, [x0, y0, x1 - x0, y1 - y0]));
            }
        }
        match detalhe {
            Some((pagina, area)) => {
                let serve = self.detalhe.as_ref().is_some_and(|(p, a, d)| {
                    let dentro = a[0] <= area[0] + 90 && a[1] <= area[1] + 90 && a[0] + a[2] >= area[0] + area[2] - 90 && a[1] + a[3] >= area[1] + area[3] - 90;
                    *p == pagina && d.versao == versao && (d.escala - real).abs() < 1e-3 && dentro
                });
                if !serve {
                    l.push(Querer::Detalhe { pagina, escala: real, area });
                }
            }
            None => self.detalhe = None,
        }
        // Só as páginas perto da tela ficam na memória
        if let (Some(a), Some(b)) = (v.first(), v.last()) {
            let perto = a.0.saturating_sub(1)..=b.0 + 1;
            self.folhas.retain(|i, _| perto.contains(i));
        }
        for i in minis {
            let escala = LARGURA_MINI * esc / self.tamanhos[*i].0;
            if !self.minis.get(i).is_some_and(|d| d.versao == versao && (d.escala - escala).abs() < 1e-3) {
                l.push(Querer::Miniatura { pagina: *i, escala });
            }
        }
        for (i, _) in &v {
            if !self.conteudos.get(i).is_some_and(|c| c.versao == versao) && self.pedidos.insert((*i, versao)) {
                self.pedir(Pedido::Conteudo(*i));
            }
        }
        if let Some(m) = &self.motor {
            m.querer(l);
        }
    }

    pub fn chegou(&mut self, q: Querer, versao: u64, imagem: Imagem, noturno: bool) {
        let imagem = if noturno { de_noite(imagem) } else { imagem };
        let Some(imagem) = crate::tela::para_tela(&imagem) else { return };
        match q {
            Querer::Folha { pagina, escala } => {
                self.folhas.insert(pagina, Desenhada { escala, versao, imagem });
            }
            Querer::Miniatura { pagina, escala } => {
                self.minis.insert(pagina, Desenhada { escala, versao, imagem });
            }
            Querer::Detalhe { pagina, escala, area } => self.detalhe = Some((pagina, area, Desenhada { escala, versao, imagem })),
        }
    }

    pub fn texto_selecionado(&self) -> Option<String> {
        let (p, s) = self.selecao.as_ref()?;
        let t = self.conteudos.get(p)?.texto.texto(s.clone());
        (!t.is_empty()).then_some(t)
    }
}

/// Papel escuro e letra clara, sem trocar o tom das cores.
fn de_noite(mut i: Imagem) -> Imagem {
    for p in i.rgb.as_chunks_mut::<3>().0 {
        let (a, b) = (p[0].min(p[1]).min(p[2]) as i32, p[0].max(p[1]).max(p[2]) as i32);
        let d = 255 - a - b;
        for c in p {
            // O preto puro cansa: o papel fica em cinza bem escuro
            *c = (24 + (*c as i32 + d) * 220 / 255) as u8;
        }
    }
    i
}
