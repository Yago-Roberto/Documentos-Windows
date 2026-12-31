// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O que mudou entre duas versões, mostrado em cima da versão nova.

use guardado::icones::Icone;
use nucleo::comparar::{Diferenca, Mudou};

use crate::aba::Aba;
use crate::comentar::Item;
use crate::janela::{Acao, App};
use crate::pintura::{Estilo, em_volta};
use crate::tela::{Cor, FORTE, Lado, NORMAL, R, RAIO_GRANDE, Tela, r};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Comparar {
    /// Mostra uma mudança da lista.
    Escolher(usize),
    Anterior,
    Proxima,
    Fechar,
}

/// As mudanças do documento aberto em relação a outro.
pub struct Comparacao {
    /// O nome da versão antiga.
    pub antiga: String,
    pub mudancas: Vec<Diferenca>,
    pub atual: Option<usize>,
}

/// O alto da lista, com o título e os botões.
const TITULO: f32 = 72.0;

fn nome(m: Mudou) -> &'static str {
    match m {
        Mudou::Acrescentado => "Acrescentado",
        Mudou::Removido => "Removido",
        Mudou::Trocado => "Trocado",
        Mudou::Desenho => "Desenho ou imagem",
        Mudou::Tamanho => "Tamanho da página",
    }
}

fn icone(m: Mudou) -> Icone {
    match m {
        Mudou::Acrescentado => Icone::Acrescentar,
        Mudou::Removido => Icone::Menos,
        Mudou::Trocado => Icone::Trocar,
        Mudou::Desenho => Icone::Formas,
        Mudou::Tamanho => Icone::Cortar,
    }
}

fn cor(m: Mudou) -> Cor {
    match m {
        Mudou::Acrescentado => 0x2E9E4F,
        Mudou::Removido => 0xD13438,
        Mudou::Trocado => 0xD98200,
        Mudou::Desenho | Mudou::Tamanho => 0x8764B8,
    }
}

/// Onde a mudança está na página, em pontos. O que foi removido vira um traço fino entre as palavras.
fn lugar(f: &[f32; 8]) -> R {
    let q = em_volta(f);
    if q.w < 1.0 { r(q.x - 1.25, q.y, 2.5, q.h) } else { q }
}

impl Aba {
    pub fn escolher_mudanca(&mut self, n: usize, vista: &R, duas: bool) {
        let Some(c) = &mut self.comparacao else { return };
        let Some(d) = c.mudancas.get(n) else { return };
        c.atual = Some(n);
        let (p, q) = d.faixas.first().map_or((d.pagina, r(0.0, 0.0, 0.0, 0.0)), |f| (f.0, lugar(&f.1)));
        (self.selecao, self.anotacao) = (None, None);
        self.mostrar(p, q.cx(), q.cy(), vista, duas);
    }

    /// As marcas das mudanças numa página, que está em [q].
    pub fn pintar_mudancas(&self, tela: &Tela, p: usize, q: &R) {
        let Some(c) = &self.comparacao else { return };
        for (k, d) in c.mudancas.iter().enumerate() {
            for (_, f) in d.faixas.iter().filter(|f| f.0 == p) {
                let x = self.na_tela(q, lugar(f));
                match d.tipo {
                    Mudou::Desenho => tela.moldura(x.dentro(-2.0), 2.0, cor(d.tipo)),
                    Mudou::Removido => tela.veu(x, cor(d.tipo), 220),
                    _ => tela.veu(x, cor(d.tipo), 70),
                }
                if c.atual == Some(k) {
                    tela.moldura(x.dentro(-4.0), 2.0, tela.tema.primaria);
                }
            }
        }
    }
}

impl App {
    pub fn agir_na_comparacao(&mut self, c: Comparar) {
        let (v, duas) = (self.vista(), self.pref.duas);
        let Some(a) = self.aba() else { return };
        let Some(x) = &a.comparacao else { return };
        let n = x.mudancas.len();
        let i = match c {
            Comparar::Fechar => {
                (a.comparacao, a.rolagem_lateral) = (None, 0.0);
                return;
            }
            Comparar::Escolher(i) => i,
            Comparar::Proxima => x.atual.map_or(0, |i| (i + 1) % n.max(1)),
            Comparar::Anterior => x.atual.map_or(0, |i| (i + n - 1) % n.max(1)),
        };
        a.escolher_mudanca(i, &v, duas);
        if !matches!(c, Comparar::Escolher(_)) {
            // A lista acompanha os botões
            let (cima, h) = (i as f32 * 56.0, self.mesa().h - TITULO);
            let Some(a) = self.aba() else { return };
            a.rolagem_lateral = a.rolagem_lateral.min(cima).max(cima + 64.0 - h).max(0.0);
        }
    }

    pub fn altura_da_comparacao(n: usize) -> f32 {
        TITULO + 8.0 + n as f32 * 56.0
    }

    pub fn pintar_comparacao(&mut self, i: usize, m: R) {
        let t = self.tela.tema;
        let Some(c) = &self.abas[i].comparacao else { return };
        let n = c.mudancas.len();
        let sub = format!("Em relação a {}", c.antiga);
        let itens = c.mudancas.iter().enumerate().map(|(k, d)| {
            let escrito = match d.tipo {
                Mudou::Removido => d.antes.clone(),
                Mudou::Desenho => String::new(),
                Mudou::Tamanho => format!("{}, antes {}", d.agora, d.antes),
                _ => d.agora.clone(),
            };
            Item {
                icone: icone(d.tipo),
                cor: Some(cor(d.tipo)),
                sub: if escrito.is_empty() { format!("Página {}", d.pagina + 1) } else { format!("{}, página {}", nome(d.tipo), d.pagina + 1) },
                nome: if escrito.is_empty() { nome(d.tipo).into() } else { escrito },
                valor: String::new(),
                escolhido: c.atual == Some(k),
                acao: Acao::Comparar(Comparar::Escolher(k)),
            }
        });
        let itens = itens.collect();
        self.pintar_lista_lateral(i, r(m.x, m.y + TITULO, m.w, m.h - TITULO), "", "", itens);
        self.tela.cheio(r(m.x, m.y, 1.0, TITULO), t.linha);
        let titulo = if n == 1 { "1 mudança".to_string() } else { format!("{n} mudanças") };
        self.tela.escrever(&titulo, m.x + 16.0, m.y + 24.0, FORTE, 14.0, t.texto, Lado::Esquerda);
        let sub = self.tela.cabe(&sub, NORMAL, 12.0, m.w - 32.0);
        self.tela.escrever(&sub, m.x + 16.0, m.y + 52.0, NORMAL, 12.0, t.apagado, Lado::Esquerda);
        let mut x = m.dir() - 40.0;
        for (ic, acao, dica) in [
            (Icone::Fechar, Comparar::Fechar, "Fechar a comparação"),
            (Icone::Baixo, Comparar::Proxima, "Próxima mudança"),
            (Icone::Cima, Comparar::Anterior, "Mudança anterior"),
        ] {
            self.botao(x, m.y + 8.0, 32.0, "", Some(ic), Estilo::Simples, Acao::Comparar(acao), dica);
            x -= 32.0;
        }
    }

    /// O que havia antes no lugar da mudança escolhida.
    pub fn pintar_antes(&mut self, i: usize) {
        let (v, duas) = (self.vista(), self.pref.duas);
        let a = &self.abas[i];
        let Some(d) = a.comparacao.as_ref().and_then(|c| c.mudancas.get(c.atual?)) else { return };
        let titulo = match d.tipo {
            Mudou::Removido => "Removido",
            Mudou::Trocado | Mudou::Tamanho => "Antes",
            Mudou::Acrescentado | Mudou::Desenho => return,
        };
        let (p, x) = d.faixas.first().map_or((d.pagina, None), |f| (f.0, Some(lugar(&f.1))));
        let Some((_, q)) = a.visiveis(&v, duas).into_iter().find(|q| q.0 == p) else { return };
        let x = x.map_or(r(q.cx(), q.y, 0.0, 0.0), |x| a.na_tela(&q, x));
        let (texto, c) = (d.antes.clone(), cor(d.tipo));
        let t = self.tela.tema;
        let w = (self.tela.largura(&texto, NORMAL, 14.0) + 26.0).clamp(96.0, 320.0);
        let h = self.tela.paragrafo(&texto, 0.0, 0.0, w - 24.0, NORMAL, 14.0, t.texto, false).min(v.h * 0.5) + 40.0;
        let y = if x.y - h - 10.0 > v.y { x.y - h - 10.0 } else { (x.pe() + 10.0).min(v.pe() - h - 10.0) };
        let b = r((x.cx() - w / 2.0).clamp(v.x + 8.0, (v.dir() - w - 8.0).max(v.x + 8.0)), y, w, h);
        self.solta(b, RAIO_GRANDE);
        self.area(b, Acao::Nada, "");
        self.tela.escrever(titulo, b.x + 12.0, b.y + 18.0, FORTE, 12.0, c, Lado::Esquerda);
        self.tela.recortar(b.dentro(1.0));
        self.tela.paragrafo(&texto, b.x + 12.0, b.y + 30.0, w - 24.0, NORMAL, 14.0, t.texto, true);
        fltk::draw::pop_clip();
    }
}
