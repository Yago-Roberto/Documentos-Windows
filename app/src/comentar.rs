// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O grupo Comentar: sublinhar, riscar, notas, formas e a lista de comentários.

use guardado::icones::Icone;
use nucleo::comentarios::{Comentario, Especie, Forma};

use crate::aba::{Aba, Fase, Ferramenta};
use crate::janela::{Acao, App, Grupo, Uso};
use crate::pintura::{Estilo, cortado};
use crate::tela::{Cor, FORTE, Lado, NORMAL, R, RAIO, r};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Comentar {
    EscolherForma,
    /// Mostra um comentário da lista.
    Escolher(usize),
    /// Escreve na anotação tocada.
    Escrever,
    /// Mostra ou esconde a lista.
    Lista,
}

/// Largura da lista do lado, e a janela em que ela ainda cabe.
const LATERAL: f32 = 260.0;
const CABE: f32 = 900.0;

/// Uma linha da lista do lado.
pub struct Item {
    pub icone: Icone,
    pub nome: String,
    pub sub: String,
    pub valor: String,
    pub escolhido: bool,
    pub acao: Acao,
    /// Do ícone; sem ela, é a de destaque.
    pub cor: Option<Cor>,
}

fn icone(e: Especie) -> Icone {
    match e {
        Especie::Marcado => Icone::Marcar,
        Especie::Sublinhado => Icone::Sublinhar,
        Especie::Riscado => Icone::Riscar,
        Especie::Nota | Especie::Outro => Icone::Nota,
        Especie::Texto => Icone::Texto,
        Especie::Desenho => Icone::Caneta,
        Especie::Forma(_) => Icone::Formas,
    }
}

/// Os pontos do contorno de uma forma, para mostrar enquanto ela é desenhada.
pub fn contorno(f: Forma, de: (f32, f32), ate: (f32, f32), espessura: f32) -> Vec<(f32, f32)> {
    match f {
        Forma::Retangulo => vec![de, (ate.0, de.1), ate, (de.0, ate.1), de],
        Forma::Elipse => {
            let (cx, cy, rx, ry) = ((de.0 + ate.0) / 2.0, (de.1 + ate.1) / 2.0, (ate.0 - de.0) / 2.0, (ate.1 - de.1) / 2.0);
            (0..=48).map(|k| (k as f32 / 24.0 * std::f32::consts::PI).sin_cos()).map(|(s, c)| (cx + rx * c, cy + ry * s)).collect()
        }
        Forma::Linha => vec![de, ate],
        Forma::Seta => {
            let g = (de.1 - ate.1).atan2(de.0 - ate.0);
            let ponta = |d: f32| (ate.0 + 9.0 * espessura * (g + d).cos(), ate.1 + 9.0 * espessura * (g + d).sin());
            vec![de, ate, ponta(0.5), ate, ponta(-0.5)]
        }
    }
}

/// Com Shift: lados iguais, ou uma linha de 45 em 45 graus.
pub fn regular(f: Forma, de: (f32, f32), ate: (f32, f32)) -> (f32, f32) {
    let (dx, dy) = (ate.0 - de.0, ate.1 - de.1);
    if matches!(f, Forma::Retangulo | Forma::Elipse) {
        let l = dx.abs().min(dy.abs());
        return (de.0 + l * dx.signum(), de.1 + l * dy.signum());
    }
    let g = (dy.atan2(dx) / std::f32::consts::FRAC_PI_4).round() * std::f32::consts::FRAC_PI_4;
    let n = dx * g.cos() + dy * g.sin();
    (de.0 + n * g.cos(), de.1 + n * g.sin())
}

impl Aba {
    /// O comentário da anotação tocada.
    pub fn comentario_tocado(&self) -> Option<&Comentario> {
        let a = self.anotacao.as_ref()?;
        self.comentarios.iter().find(|c| (c.pagina, c.indice) == (a.0, a.1))
    }

    /// Leva à anotação e a deixa escolhida.
    pub fn mostrar_anotacao(&mut self, pagina: usize, indice: usize, area: R, vista: &R, duas: bool) {
        self.largar_medida();
        (self.ferramenta, self.selecao, self.anotacao) = (None, None, Some((pagina, indice, area)));
        self.mostrar(pagina, area.cx(), area.cy(), vista, duas);
    }
}

impl App {
    /// Qual das cores guardadas a ferramenta usa.
    pub fn cor_da(f: Option<Ferramenta>) -> usize {
        match f {
            Some(Ferramenta::Caneta | Ferramenta::Forma(_)) => 1,
            Some(Ferramenta::Texto) => 2,
            Some(Ferramenta::Sublinhar | Ferramenta::Riscar) => 3,
            Some(Ferramenta::Nota) => 4,
            _ => 0,
        }
    }

    pub fn agir_no_comentar(&mut self, c: Comentar) {
        let (v, duas) = (self.vista(), self.pref.duas);
        let Some(a) = self.aba() else { return };
        match c {
            Comentar::EscolherForma => {
                let usa = a.ferramenta;
                let itens = Forma::TODAS.iter().map(|(f, s)| (s.to_string(), usa == Some(Ferramenta::Forma(*f)), Acao::Usar(Ferramenta::Forma(*f)))).collect();
                self.abrir_lista(&Acao::Comentar(c), itens);
            }
            Comentar::Escolher(n) => {
                let Some(c) = a.comentarios.get(n) else { return };
                let (p, i, q) = (c.pagina, c.indice, r(c.area[0], c.area[1], c.area[2] - c.area[0], c.area[3] - c.area[1]));
                a.mostrar_anotacao(p, i, q, &v, duas);
            }
            Comentar::Escrever => {
                let Some(texto) = a.comentario_tocado().map(|c| c.texto.clone()) else { return };
                let Some((pagina, indice, q)) = a.anotacao.take() else { return };
                self.digitar(Uso::Nota { pagina, x: q.x, y: q.pe(), indice: Some(indice) }, &texto);
            }
            Comentar::Lista => {
                // A comparação ocupa o mesmo lugar
                a.lateral = a.comparacao.take().is_some() || !a.lateral;
                a.rolagem_lateral = 0.0;
            }
        }
    }

    // ---------- Desenho ----------

    /// Quanto da direita a lista do lado ocupa.
    pub fn largura_lateral(&self) -> f32 {
        // Sem a lista, as cores na página não diriam o que são: ela fica em qualquer largura
        if self.indice().is_some_and(|i| self.abas[i].fase == Fase::Pronta && self.abas[i].comparacao.is_some()) {
            return LATERAL;
        }
        let aberta = match self.grupo {
            Some(Grupo::Medir) => true,
            Some(Grupo::Comentar) => self.indice().is_some_and(|i| self.abas[i].lateral),
            _ => false,
        };
        if aberta && self.tem_opcoes() && self.tamanho().0 >= CABE { LATERAL } else { 0.0 }
    }

    /// Os botões do grupo. Devolve onde eles terminam e onde começa o da lista, à direita.
    pub fn pintar_comentar(&mut self, i: usize, a: R) -> (f32, f32) {
        let cy = a.cy();
        let usa = self.abas[i].ferramenta;
        let usar = [
            (Icone::Marcar, "Marcar", Ferramenta::Marcar),
            (Icone::Sublinhar, "Sublinhar", Ferramenta::Sublinhar),
            (Icone::Riscar, "Riscar", Ferramenta::Riscar),
            (Icone::Nota, "Nota", Ferramenta::Nota),
            (Icone::Caneta, "Caneta", Ferramenta::Caneta),
            (Icone::Texto, "Texto", Ferramenta::Texto),
        ];
        let forma = Forma::TODAS.iter().find(|f| usa == Some(Ferramenta::Forma(f.0))).map(|f| f.1);
        let formas = forma.unwrap_or("Formas");
        let n = self.abas[i].comentarios.len();
        let lista = if n == 0 { "Comentários".to_string() } else { format!("Comentários ({n})") };
        // As cores e o tamanho da ferramenta ligada precisam de lugar
        let resto = match usa {
            None => 0.0,
            Some(Ferramenta::Caneta | Ferramenta::Texto | Ferramenta::Forma(_)) => 430.0,
            Some(_) => 250.0,
        };
        let cabe_lista = self.tamanho().0 >= CABE;
        let nomes = usar.iter().map(|u| self.largura_botao(u.1, true) + 2.0).sum::<f32>() + self.largura_botao(formas, true) + 30.0;
        let da_lista = if cabe_lista { self.largura_botao(&lista, true) + 12.0 } else { 0.0 };
        let curto = nomes + resto + da_lista > a.w;
        let mut x = a.x + 6.0;
        for (ic, s, f) in usar {
            if f == Ferramenta::Caneta {
                x = self.divisa(x - 2.0, cy);
            }
            let e = if usa == Some(f) { Estilo::Escolhido } else { Estilo::Simples };
            x += self.botao(x, cy - 16.0, 32.0, if curto { "" } else { s }, Some(ic), e, Acao::Usar(f), if curto { s } else { "" }) + 2.0;
        }
        let e = if forma.is_some() { Estilo::Escolhido } else { Estilo::Simples };
        x += self.botao(x, cy - 16.0, 32.0, if curto { "" } else { formas }, Some(Icone::Formas), e, Acao::Comentar(Comentar::EscolherForma), "Retângulo, elipse, linha ou seta") + 2.0;
        let mut dir = a.dir() - 6.0;
        if cabe_lista {
            // Se nem assim couber, o botão da lista também fica só com o ícone
            let so = curto && 7.0 * 34.0 + 26.0 + resto + da_lista > a.w;
            let s = if so { "" } else { lista.as_str() };
            dir -= if so { 32.0 } else { self.largura_botao(s, true) };
            let e = if self.abas[i].lateral && self.abas[i].comparacao.is_none() { Estilo::Ligado } else { Estilo::Simples };
            self.botao(dir, cy - 16.0, 32.0, s, Some(Icone::Comentarios), e, Acao::Comentar(Comentar::Lista), "Mostrar ou esconder a lista de comentários");
            dir -= 12.0;
        }
        (x, dir)
    }

    pub fn altura_lateral(&self, i: usize) -> f32 {
        let a = &self.abas[i];
        if let Some(c) = &a.comparacao {
            return Self::altura_da_comparacao(c.mudancas.len());
        }
        52.0 + if self.grupo == Some(Grupo::Medir) { a.medidas.len() } else { a.comentarios.len() } as f32 * 56.0
    }

    pub fn pintar_lateral(&mut self, i: usize, m: R) {
        if self.abas[i].comparacao.is_some() {
            return self.pintar_comparacao(i, m);
        }
        if self.grupo == Some(Grupo::Medir) {
            let l = self.itens_das_medidas(i);
            return self.pintar_lista_lateral(i, m, "Medidas", "Escolha Distância, Perímetro ou Área e clique nos pontos do desenho.", l);
        }
        let a = &self.abas[i];
        let tocado = a.comentario_tocado().map(|c| (c.pagina, c.indice));
        let itens = a.comentarios.iter().enumerate().map(|(n, c)| {
            let escrito = [&c.texto, &c.trecho].into_iter().find(|s| !s.is_empty()).map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "));
            let sub = if escrito.is_some() { format!("{}, página {}", c.especie.nome(), c.pagina + 1) } else { format!("Página {}", c.pagina + 1) };
            Item {
                icone: icone(c.especie),
                nome: escrito.unwrap_or_else(|| c.especie.nome().to_string()),
                sub,
                valor: String::new(),
                escolhido: tocado == Some((c.pagina, c.indice)),
                acao: Acao::Comentar(Comentar::Escolher(n)),
                cor: None,
            }
        });
        let itens = itens.collect();
        self.pintar_lista_lateral(i, m, "Comentários", "O que for marcado, escrito ou desenhado neste documento aparece aqui.", itens);
    }

    pub fn pintar_lista_lateral(&mut self, i: usize, m: R, titulo: &str, vazio: &str, l: Vec<Item>) {
        let t = self.tela.tema;
        self.tela.cheio(r(m.x, m.y, 1.0, m.h), t.linha);
        self.tela.recortar(m);
        let comeco = if titulo.is_empty() { 4.0 } else { 48.0 };
        let max = (comeco + 4.0 + l.len() as f32 * 56.0 - m.h).max(0.0);
        let topo = m.y - self.abas[i].rolagem_lateral.min(max);
        self.tela.escrever(titulo, m.x + 16.0, topo + 28.0, FORTE, 14.0, t.texto, Lado::Esquerda);
        if l.is_empty() {
            self.tela.paragrafo(vazio, m.x + 16.0, m.y + 48.0, m.w - 32.0, NORMAL, 14.0, t.apagado, true);
        }
        for (n, x) in l.into_iter().enumerate() {
            let a = r(m.x + 8.0, topo + comeco + n as f32 * 56.0, m.w - 16.0, 52.0);
            if !a.cruza(&m) {
                continue;
            }
            if x.escolhido || self.passa(&a) {
                self.tela.redondo(a, RAIO, t.alto);
            }
            self.tela.icone(x.icone, a.x + 20.0, a.cy(), 20.0, x.cor.unwrap_or(t.primaria));
            self.tela.escrever(&x.valor, a.dir() - 10.0, a.cy(), FORTE, 14.0, t.texto, Lado::Direita);
            let cabe = a.w - 50.0 - if x.valor.is_empty() { 0.0 } else { self.tela.largura(&x.valor, FORTE, 14.0) + 14.0 };
            for (s, cy, tam, c) in [(x.nome, a.cy() - 9.0, 14.0, t.texto), (x.sub, a.cy() + 10.0, 12.0, t.apagado)] {
                self.tela.escrever(&self.tela.cabe(&s, NORMAL, tam, cabe), a.x + 40.0, cy, NORMAL, tam, c, Lado::Esquerda);
            }
            self.area(cortado(a, &m), x.acao, "");
        }
        fltk::draw::pop_clip();
    }

    /// O que está escrito na anotação tocada, e o que se pode fazer com ela.
    pub fn pintar_anotacao(&mut self, i: usize) {
        let (v, duas) = (self.vista(), self.pref.duas);
        let a = &self.abas[i];
        let Some((p, _, x)) = a.anotacao else { return };
        let Some((_, q)) = a.visiveis(&v, duas).into_iter().find(|q| q.0 == p) else { return };
        let x = a.na_tela(&q, x);
        let c = a.comentario_tocado().map(|c| (c.especie, c.texto.clone()));
        let t = self.tela.tema;
        // O que foi escrito na página já está à vista
        let texto = c.as_ref().filter(|c| c.0 != Especie::Texto).map(|c| c.1.clone()).unwrap_or_default();
        let escrever = c.filter(|c| c.0 != Especie::Texto).map(|_| if texto.is_empty() { "Comentar" } else { "Editar" });
        let botoes = self.largura_botao("Excluir", true) + escrever.map_or(0.0, |s| self.largura_botao(s, true) + 4.0) + 8.0;
        let w = if texto.is_empty() { botoes } else { botoes.max(280.0) };
        let alto = if texto.is_empty() { 0.0 } else { self.tela.paragrafo(&texto, 0.0, 0.0, w - 24.0, NORMAL, 14.0, t.texto, false).min(v.h * 0.5) + 16.0 };
        let h = alto + 40.0;
        let y = if x.y - h - 10.0 > v.y { x.y - h - 10.0 } else { (x.pe() + 10.0).min(v.pe() - h - 10.0) };
        let b = r((x.cx() - w / 2.0).clamp(v.x + 8.0, (v.dir() - w - 8.0).max(v.x + 8.0)), y, w, h);
        self.solta(b, crate::tela::RAIO_GRANDE);
        self.area(b, Acao::Nada, "");
        if !texto.is_empty() {
            self.tela.recortar(r(b.x, b.y, b.w, alto));
            self.tela.paragrafo(&texto, b.x + 12.0, b.y + 10.0, w - 24.0, NORMAL, 14.0, t.texto, true);
            fltk::draw::pop_clip();
        }
        let (mut x, y) = (b.x + 4.0, b.pe() - 36.0);
        if let Some(s) = escrever {
            x += self.botao(x, y, 32.0, s, Some(Icone::Editar), Estilo::Simples, Acao::Comentar(Comentar::Escrever), "") + 4.0;
        }
        self.botao(x, y, 32.0, "Excluir", Some(Icone::Lixo), Estilo::Simples, Acao::ApagarAnotacao, "Delete");
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn formas_com_shift() {
        assert_eq!(regular(Forma::Retangulo, (10.0, 10.0), (40.0, -90.0)), (40.0, -20.0));
        let q = regular(Forma::Seta, (0.0, 0.0), (50.0, 3.0));
        assert!((q.0 - 50.0).abs() < 0.01 && q.1.abs() < 0.01, "{q:?}");
        let l = contorno(Forma::Elipse, (0.0, 0.0), (10.0, 20.0), 1.0);
        assert!((l[0].0 - 10.0).abs() < 1e-3 && (l[12].1 - 20.0).abs() < 1e-3 && (l[0].1 - l[48].1).abs() < 1e-3);
    }
}
