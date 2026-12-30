// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O desenho das Ferramentas, do Conversor e de cada bancada: a lista ou as páginas à esquerda, as opções à direita.

use fltk::draw;
use fltk::prelude::*;
use nucleo::Imagem;
use nucleo::arquivo::{nome, tamanho_legivel};
use nucleo::conv::formatos::{de, extensao};

use crate::aba::Fase;
use crate::bancada::{Bancada, Bloco, Estado, Mudar, Qual};
use crate::icones::Icone;
use crate::janela::{Acao, App, Lugar, Uso};
use crate::pintura::{Estilo, cor_do_tipo};
use crate::tela::{FORTE, LEVE, Lado, NORMAL, R, para_tela, r};

/// Lugar de cada página em Dividir e Organizar, e o maior tamanho do desenho dela.
const CELULA: (f32, f32) = (152.0, 204.0);
const FOLHA: (f32, f32) = (124.0, 160.0);
/// Onde a lista e as opções começam, abaixo do título.
const ALTO: f32 = 156.0;

/// A escala em que a página cabe na célula, com o monitor a 100%.
pub fn escala_da_folha(t: (f32, f32)) -> f32 {
    (FOLHA.0 / t.0.max(1.0)).min(FOLHA.1 / t.1.max(1.0))
}

const GRUPOS: [(&str, bool, &[Qual]); 4] = [
    ("Organizar PDF", false, &[Qual::Juntar, Qual::Dividir, Qual::Organizar, Qual::Comprimir, Qual::Fotos, Qual::Ler]),
    ("Assinar e preencher", true, &[Qual::Assinar, Qual::Formulario]),
    ("Proteger", true, &[Qual::Senha, Qual::Tarjar]),
    ("Arquivos", true, &[Qual::Renomear]),
];

impl App {
    pub fn pintar_ferramentas(&mut self) {
        let t = self.tela.tema;
        let (w, _) = self.tamanho();
        let x = self.largura_menu() + 24.0;
        let duas = w - x > 720.0;
        let coluna = if duas { ((w - x - 52.0 - 24.0) / 2.0).min(560.0) } else { (w - x - 32.0).min(640.0) };
        let alto = 64.0 - self.rolagem;
        self.tela.escrever("Ferramentas", x - 2.0, alto + 26.0, LEVE, 44.0, t.texto, Lado::Esquerda);
        let sub = self.tela.cabe("Clique numa ferramenta ou solte o arquivo em cima dela", NORMAL, 15.0, w - x - 20.0);
        self.tela.escrever(&sub, x, alto + 66.0, NORMAL, 15.0, t.apagado, Lado::Esquerda);
        let mut y = [alto + 92.0; 2];
        for (titulo, direita, l) in GRUPOS {
            let c = usize::from(direita && duas);
            let gx = x + c as f32 * (coluna + 24.0);
            self.tela.escrever(titulo, gx + 16.0, y[c] + 16.0, NORMAL, 14.0, t.apagado, Lado::Esquerda);
            let a = r(gx, y[c] + 32.0, coluna, l.len() as f32 * 63.0 + 11.0);
            self.tela.redondo(a, 26.0, t.cartao);
            for (i, q) in l.iter().enumerate() {
                let b = r(gx, a.y + 5.5 + i as f32 * 63.0, coluna, 63.0);
                if self.passa(&b) {
                    self.tela.redondo(r(b.x + 6.0, b.y + 1.0, b.w - 12.0, b.h - 2.0), 22.0, t.alto);
                }
                self.tela.redondo(r(gx + 16.0, b.cy() - 20.0, 40.0, 40.0), 20.0, t.cont);
                self.tela.icone(q.icone(), gx + 36.0, b.cy(), 20.0, t.no_cont);
                self.tela.escrever(q.titulo(), gx + 72.0, b.cy() - 9.0, NORMAL, 15.0, t.texto, Lado::Esquerda);
                let s = self.tela.cabe(q.descricao(), NORMAL, 13.0, coluna - 92.0);
                self.tela.escrever(&s, gx + 72.0, b.cy() + 10.0, NORMAL, 13.0, t.apagado, Lado::Esquerda);
                if i + 1 < l.len() {
                    self.tela.linha(gx + 72.0, b.pe(), coluna - 92.0);
                }
                self.area(b, Acao::Ferramenta(*q), "");
            }
            y[c] = a.pe() + 12.0;
        }
        self.altura = y[0].max(y[1]) + self.rolagem + 30.0;
    }

    /// Esquerda e largura da coluna das opções.
    pub fn coluna_das_opcoes(&self) -> (f32, f32) {
        let w = self.tamanho().0;
        let c = if w < 980.0 { 280.0 } else { 320.0 };
        (w - 32.0 - c, c)
    }

    pub fn pintar_bancada(&mut self, q: Qual) {
        // Sai do mapa enquanto é desenhada, para o resto da janela continuar livre
        let Some(mut b) = self.bancadas.remove(&q) else { return };
        let t = self.tela.tema;
        let h = self.tamanho().1;
        let mut x = self.largura_menu() + 24.0;
        let (cx, cw) = self.coluna_das_opcoes();
        let largura = cx + cw - x;
        let inicio = x;
        if q != Qual::Converter {
            self.botao(x - 10.0, 70.0, 40.0, "", Some(Icone::Voltar), Estilo::Simples, Acao::Ir(Lugar::Ferramentas), "Voltar às ferramentas (Esc)");
            x += 40.0;
        }
        self.tela.escrever(q.titulo(), x - 2.0, 90.0, LEVE, 44.0, t.texto, Lado::Esquerda);
        let sub = self.tela.cabe(q.descricao(), NORMAL, 15.0, largura);
        self.tela.escrever(&sub, inicio, 130.0, NORMAL, 15.0, t.apagado, Lado::Esquerda);

        let lista = r(inicio, ALTO, cx - 32.0 - inicio, h - ALTO);
        self.cortar(r(lista.x - 12.0, lista.y, lista.w + 24.0, lista.h));
        let alto = ALTO + 7.0 - b.rolagem;
        let fim = if q.paginas() { self.pintar_folhas(&mut b, lista, alto) } else { self.pintar_itens(&b, lista, alto) };
        self.soltar_corte();
        b.maximo.0 = (fim + b.rolagem + 24.0 - h).max(0.0);
        if b.rolagem > b.maximo.0 {
            (b.rolagem, self.sujo) = (b.maximo.0, true);
        }

        let pe = self.pintar_pe(&b, cx, cw, h);
        let meio = r(cx, ALTO, cw, (pe - 12.0 - ALTO).max(0.0));
        self.cortar(meio);
        let fim = self.pintar_opcoes(&mut b, meio);
        self.soltar_corte();
        b.maximo.1 = (fim + b.rolagem_opcoes - meio.pe()).max(0.0);
        if b.rolagem_opcoes > b.maximo.1 {
            (b.rolagem_opcoes, self.sujo) = (b.maximo.1, true);
        }
        if b.maximo.1 > 1.0 {
            // Só para mostrar que há mais opções embaixo
            let k = meio.h / (meio.h + b.maximo.1);
            let a = r(cx + cw + 8.0, meio.y + b.rolagem_opcoes / (meio.h + b.maximo.1) * meio.h, 4.0, (meio.h * k).max(24.0));
            self.tela.redondo(a, 2.0, t.linha);
        }
        self.bancadas.insert(q, b);
    }

    fn cortar(&mut self, a: R) {
        self.tela.recortar(a);
        self.corte = Some(a);
    }

    fn soltar_corte(&mut self) {
        draw::pop_clip();
        self.corte = None;
    }

    // ---------- A lista ----------

    /// Desenha a lista a partir de [y] e devolve onde ela termina.
    fn pintar_itens(&mut self, b: &Bancada, l: R, mut y: f32) -> f32 {
        let t = self.tela.tema;
        let n = b.itens.len();
        let ordena = b.num_so() && n > 1;
        let parado = !self.ocupada();
        let botoes = if ordena { 108.0 } else { 40.0 };
        // Sem lugar, a coluna do tamanho some
        let com_tamanho = l.w > 460.0 && b.qual != Qual::Renomear;
        let virar = !b.num_so();
        let (k1, k2) = match (com_tamanho, virar) {
            (true, true) => (0.44, 0.58),
            (true, false) => (0.66, 1.0),
            (false, true) => (0.48, 0.48),
            _ => (1.0, 1.0),
        };
        let livre = l.w - botoes;
        if n > 0 {
            self.tela.escrever("Arquivo", l.x, y + 8.0, NORMAL, 13.0, t.apagado, Lado::Esquerda);
            if com_tamanho {
                self.tela.escrever("Tamanho", l.x + livre * k1, y + 8.0, NORMAL, 13.0, t.apagado, Lado::Esquerda);
            }
            if virar {
                let s = if b.qual == Qual::Renomear { "Nome novo" } else { "Vai virar" };
                self.tela.escrever(s, l.x + livre * k2, y + 8.0, NORMAL, 13.0, t.apagado, Lado::Esquerda);
            }
            self.tela.linha(l.x, y + 24.0, l.w);
            y += 25.0;
        }
        for (i, item) in b.itens.iter().enumerate() {
            let a = r(l.x, y, l.w, 63.0);
            y += 63.0;
            if a.pe() < l.y || a.y > l.pe() {
                continue;
            }
            let pronto = match &item.estado {
                Estado::Pronto(g, _) => g.first().cloned(),
                _ => None,
            };
            if let Some(p) = &pronto {
                if self.passa(&a) {
                    self.tela.redondo(r(a.x - 12.0, a.y + 1.0, a.w + 24.0, a.h - 1.0), 16.0, t.alto);
                }
                self.area(a, Acao::AbrirGerado(p.clone()), "Abrir o arquivo novo");
            }
            let arquivo = nome(&item.caminho);
            let e = extensao(&arquivo);
            let q = r(a.x, a.y + 10.5, 34.0, 42.0);
            self.tela.redondo(q, 9.0, cor_do_tipo(&e));
            let rotulo: String = e.to_uppercase().chars().take(4).collect();
            self.tela.escrever(&rotulo, q.cx(), q.cy(), FORTE, 10.0, 0xFFFFFF, Lado::Centro);
            let falha = if let Estado::Falhou(m) = &item.estado { Some(m.clone()) } else { None };
            let cabe = if falha.is_some() { livre - 56.0 } else { livre * k1 - 64.0 };
            let s = self.tela.cabe(&arquivo, NORMAL, 15.0, cabe);
            let cy = if falha.is_some() { a.cy() - 10.0 } else { a.cy() };
            self.tela.escrever(&s, a.x + 48.0, cy, NORMAL, 15.0, t.texto, Lado::Esquerda);
            if let Some(m) = falha {
                let s = self.tela.cabe(&m, NORMAL, 13.0, livre - 56.0);
                self.tela.escrever(&s, a.x + 48.0, a.cy() + 11.0, NORMAL, 13.0, t.erro, Lado::Esquerda);
            } else {
                if com_tamanho {
                    self.tela.escrever(&tamanho_legivel(item.tamanho), a.x + livre * k1, a.cy(), NORMAL, 13.0, t.apagado, Lado::Esquerda);
                }
                if virar {
                    let (s, c) = match (&item.estado, b.vai_virar(i)) {
                        (Estado::Andando, _) => ("Trabalhando…".into(), t.primaria),
                        (Estado::Pronto(g, m), _) => {
                            let s = match g.as_slice() {
                                [] => m.clone(),
                                [p] if m.is_empty() => nome(p),
                                [_] => m.clone(),
                                g => format!("{} arquivos", g.len()),
                            };
                            (s, t.texto)
                        }
                        (_, Err(p)) => (p, t.erro),
                        (_, Ok(s)) => {
                            let c = if b.qual == Qual::Renomear && s != arquivo { t.texto } else { t.apagado };
                            (s, c)
                        }
                    };
                    let mut x = a.x + livre * k2;
                    if pronto.is_some() {
                        self.tela.icone(Icone::Certo, x + 7.0, a.cy(), 14.0, t.primaria);
                        x += 20.0;
                    }
                    let s = self.tela.cabe(&s, NORMAL, 13.0, a.x + livre - x - 8.0);
                    self.tela.escrever(&s, x, a.cy(), NORMAL, 13.0, c, Lado::Esquerda);
                }
            }
            if parado {
                let mut x = a.dir() - 34.0;
                self.botao(x, a.cy() - 16.0, 32.0, "", Some(Icone::Fechar), Estilo::Simples, Acao::Mudar(Mudar::Tirar(i)), "Tirar da lista");
                if ordena {
                    let pode = |s: bool| if s { Estilo::Simples } else { Estilo::Desligado };
                    x -= 34.0;
                    self.botao(x, a.cy() - 16.0, 32.0, "", Some(Icone::Baixo), pode(i + 1 < n), Acao::Mudar(Mudar::Descer(i)), "Mover para baixo");
                    x -= 34.0;
                    self.botao(x, a.cy() - 16.0, 32.0, "", Some(Icone::Cima), pode(i > 0), Acao::Mudar(Mudar::Subir(i)), "Mover para cima");
                }
            }
            if i + 1 < n {
                self.tela.linha(a.x, a.pe(), a.w);
            }
        }
        if n > 0 {
            y += 17.0;
        }
        if parado {
            let texto = if n > 0 { "Solte mais arquivos aqui ou clique para escolher" } else { "Solte os arquivos aqui ou clique para escolher" };
            let texto = if l.w < 420.0 { "Solte aqui ou clique para escolher" } else { texto };
            y = self.pintar_soltar(l, y, if n > 0 { 112.0 } else { 220.0 }, texto) + 12.0;
            let mut x = l.x;
            if b.qual == Qual::Renomear {
                x += self.botao(x, y, 40.0, "Escolher uma pasta inteira", Some(Icone::Pasta), Estilo::Simples, Acao::PastaInteira, "") + 6.0;
            }
            if n > 1 {
                self.botao(x, y, 40.0, "Limpar a lista", None, Estilo::Simples, Acao::Mudar(Mudar::Limpar), "");
            }
            if n > 1 || b.qual == Qual::Renomear {
                y += 40.0;
            }
        }
        y
    }

    /// O lugar de soltar arquivos. Devolve onde ele termina.
    fn pintar_soltar(&mut self, l: R, y: f32, h: f32, texto: &str) -> f32 {
        let t = self.tela.tema;
        let a = r(l.x + 1.0, y, l.w - 2.0, h);
        if self.passa(&a) {
            self.tela.redondo(a, 26.0, t.alto);
        }
        self.tela.tracejado(a, 26.0, t.apagado);
        self.tela.icone(Icone::Abrir, a.cx(), a.cy() - 14.0, 20.0, t.texto);
        let s = self.tela.cabe(texto, NORMAL, 15.0, a.w - 24.0);
        self.tela.escrever(&s, a.cx(), a.cy() + 16.0, NORMAL, 15.0, t.texto, Lado::Centro);
        self.area(a, Acao::Acrescentar, "");
        a.pe()
    }

    // ---------- As páginas ----------

    fn pintar_folhas(&mut self, b: &mut Bancada, l: R, y: f32) -> f32 {
        let t = self.tela.tema;
        let no_ar = self.folha_no_ar(&b.celulas);
        b.celulas.clear();
        let Some(item) = b.itens.first() else { return self.pintar_soltar(l, y, 220.0, "Solte o PDF aqui ou clique para escolher") };
        let n = nome(&item.caminho);
        let k = self.largura_botao("Trocar", false, false);
        let s = self.tela.cabe(&n, FORTE, 15.0, l.w - k - 12.0);
        self.tela.escrever(&s, l.x, y + 18.0, FORTE, 15.0, t.texto, Lado::Esquerda);
        if !self.ocupada() {
            self.botao(l.dir() - k, y, 36.0, "Trocar", None, Estilo::Simples, Acao::Acrescentar, "Escolher outro arquivo");
        }
        let mut y = y + 48.0;
        if let Estado::Falhou(m) = &item.estado {
            y += self.tela.paragrafo(m, l.x, y, l.w, NORMAL, 14.0, t.erro, true) + 12.0;
        }
        let Some(a) = &mut b.folhas else { return y };
        match &a.fase {
            Fase::Pronta => {}
            Fase::Erro(e) => return y + self.tela.paragrafo(e, l.x, y, l.w, NORMAL, 15.0, t.erro, true),
            _ => {
                self.tela.escrever("Abrindo…", l.x, y + 12.0, NORMAL, 15.0, t.apagado, Lado::Esquerda);
                return y + 30.0;
            }
        }
        let colunas = (l.w / CELULA.0).floor().max(1.0) as usize;
        let largura = l.w / colunas as f32;
        let pedidas = if b.qual == Qual::Dividir { b.pedidas().unwrap_or_default() } else { Vec::new() };
        let a = b.folhas.as_mut().expect("as páginas estão abertas");
        for (i, (p, giro)) in b.ordem.iter().enumerate() {
            let c = r(l.x + (i % colunas) as f32 * largura, y + (i / colunas) as f32 * CELULA.1, largura, CELULA.1);
            b.celulas.push(c);
            if c.pe() < l.y || c.y > l.pe() {
                continue;
            }
            let escolhida = pedidas.contains(p) || b.tocada == Some(i);
            let fundo = r(c.cx() - 72.0, c.y + 2.0, 144.0, CELULA.1 - 8.0);
            if escolhida {
                self.tela.redondo(fundo, 16.0, t.cont);
            } else if self.passa(&fundo) {
                self.tela.redondo(fundo, 16.0, t.alto);
            }
            let e = escala_da_folha(a.tamanhos[*p]);
            let (pw, ph) = (a.tamanhos[*p].0 * e, a.tamanhos[*p].1 * e);
            let (pw, ph) = if giro % 2 == 1 {
                let k = (FOLHA.0 / ph).min(1.0);
                (ph * k, pw * k)
            } else {
                (pw, ph)
            };
            let q = r(c.cx() - pw / 2.0, c.y + 8.0 + (FOLHA.1 - ph) / 2.0, pw, ph);
            self.tela.cheio(q, 0xFFFFFF);
            if let Some(d) = a.minis.get_mut(p) {
                if *giro == 0 {
                    self.tela.imagem(&mut d.imagem, q);
                } else {
                    let i = b.giradas.entry((*p, *giro)).or_insert_with(|| {
                        let (w, h) = (d.imagem.data_w() as usize, d.imagem.data_h() as usize);
                        let m = Imagem { w, h, rgb: d.imagem.to_rgb_data() }.girada(*giro);
                        para_tela(&m).unwrap_or(d.imagem.clone())
                    });
                    self.tela.imagem(i, q);
                }
            }
            self.tela.moldura(q, 1.0, if escolhida { t.primaria } else { t.linha });
            let mudou = b.qual == Qual::Organizar && *p != i;
            let s = if mudou { format!("{} (era {})", i + 1, p + 1) } else { (p + 1).to_string() };
            self.tela.escrever(&s, c.cx(), c.y + 182.0, if escolhida { FORTE } else { NORMAL }, 13.0, if escolhida { t.no_cont } else { t.apagado }, Lado::Centro);
            self.area(fundo, Acao::Mudar(Mudar::Tocar(i)), "");
            if no_ar.is_some_and(|x| x.0 == i) {
                self.tela.veu(fundo, t.fundo, 150);
            }
        }
        // Onde a página arrastada vai entrar
        if let Some((_, k)) = no_ar {
            let c = b.celulas.get(k).map(|c| c.x).zip(b.celulas.get(k)).or(b.celulas.last().map(|c| (c.dir(), c)));
            if let Some((x, c)) = c {
                self.tela.redondo(r(x - 2.0, c.y + 4.0, 4.0, CELULA.1 - 12.0), 2.0, t.primaria);
            }
        }
        y + b.ordem.len().div_ceil(colunas) as f32 * CELULA.1
    }

    // ---------- As opções ----------

    fn pintar_opcoes(&mut self, b: &mut Bancada, meio: R) -> f32 {
        let t = self.tela.tema;
        let (x, w) = (meio.x, meio.w);
        let mut y = meio.y + 7.0 - b.rolagem_opcoes;
        if b.qual == Qual::Converter {
            y = self.pintar_cartaz(b, x, y, w) + 12.0;
        }
        let blocos = b.opcoes();
        for cartao in &blocos {
            let h = self.pintar_blocos(b, cartao, x, y, w, false);
            self.tela.redondo(r(x, y, w, h), 26.0, t.cartao);
            self.pintar_blocos(b, cartao, x, y, w, true);
            y += h + 12.0;
        }
        // Um campo aberto que ficou cortado puxa a rolagem até aparecer inteiro
        if let (Some(Uso::Ficha(_)), Some((c, _))) = (&self.uso, self.campo_em) {
            let d = if c.pe() + 12.0 > meio.pe() { c.pe() + 12.0 - meio.pe() } else { (c.y - 34.0 - meio.y).min(0.0) };
            if d.abs() > 0.5 && meio.h > 90.0 {
                b.rolagem_opcoes = (b.rolagem_opcoes + d).max(0.0);
                self.sujo = true;
            }
        }
        y
    }

    /// O cartaz do formato escolhido, com a primeira página do primeiro arquivo.
    fn pintar_cartaz(&mut self, b: &mut Bancada, x: f32, y: f32, w: f32) -> f32 {
        let t = self.tela.tema;
        let a = r(x, y, w, 208.0);
        let Some(f) = b.alvo.and_then(de) else {
            self.tela.redondo(a, 26.0, t.alto);
            self.tela.icone(Icone::Converter, a.cx(), a.cy(), 40.0, t.apagado);
            return a.pe();
        };
        self.tela.redondo(a, 26.0, f.cor);
        let s = self.tela.cabe(f.nome, FORTE, 40.0, w - 44.0);
        self.tela.escrever(&s, x + 22.0, y + 40.0, FORTE, 40.0, 0xFFFFFF, Lado::Esquerda);
        let q = r(a.cx() - 72.0, y + 84.0, 144.0, 124.0);
        self.tela.cheio(q, 0xFFFFFF);
        if let Some((_, Some(i))) = &mut b.previa {
            let k = q.w / i.data_w().max(1) as f32;
            let h = i.data_h() as f32 * k;
            // O resto da página fica escondido embaixo do cartaz
            self.tela.recortar(q);
            self.tela.imagem(i, r(q.x, q.y, q.w, h));
            draw::pop_clip();
        }
        a.pe()
    }

    /// Mede ou desenha um cartão de opções; devolve a altura.
    fn pintar_blocos(&mut self, b: &Bancada, l: &[Bloco], x: f32, y0: f32, w: f32, pintar: bool) -> f32 {
        let t = self.tela.tema;
        let (x, w) = (x + 20.0, w - 40.0);
        let mut y = y0 + 16.0;
        for (n, bloco) in l.iter().enumerate() {
            if n > 0 {
                y += 10.0;
            }
            match bloco {
                Bloco::Titulo(s) => {
                    if pintar {
                        self.tela.escrever(s, x, y + 10.0, NORMAL, 15.0, t.texto, Lado::Esquerda);
                    }
                    y += 20.0;
                }
                Bloco::Texto(s) => y += self.tela.paragrafo(s, x, y, w, NORMAL, 13.0, t.apagado, pintar),
                Bloco::Escolhas(l) => {
                    let mut cx = x;
                    for (s, sim, acao) in l {
                        let lw = self.tela.largura(s, NORMAL, 13.0) + 28.0;
                        if cx > x && cx + lw > x + w {
                            cx = x;
                            y += 42.0;
                        }
                        if pintar {
                            let a = r(cx, y, lw, 36.0);
                            self.tela.redondo(a, 18.0, if *sim { t.texto } else if self.passa(&a) { t.linha } else { t.alto });
                            let c = if !sim { t.texto } else if t.escuro { 0 } else { 0xFFFFFF };
                            self.tela.escrever(s, a.cx(), a.cy(), NORMAL, 13.0, c, Lado::Centro);
                            self.area(a, acao.clone(), "");
                        }
                        cx += lw + 6.0;
                    }
                    y += 36.0;
                }
                Bloco::Chave { titulo, sub, ligada, acao } => {
                    let h = if sub.is_empty() { 28.0 } else { 40.0 };
                    if pintar {
                        let a = r(x, y, w, h);
                        let cy = if sub.is_empty() { a.cy() } else { a.y + 10.0 };
                        self.tela.escrever(titulo, x, cy, NORMAL, 15.0, t.texto, Lado::Esquerda);
                        let s = self.tela.cabe(sub, NORMAL, 13.0, w - 52.0);
                        self.tela.escrever(&s, x, a.y + 29.0, NORMAL, 13.0, t.apagado, Lado::Esquerda);
                        let c = r(a.dir() - 42.0, a.cy() - 12.0, 42.0, 24.0);
                        self.tela.redondo(c, 12.0, if *ligada { t.primaria } else { 0x8A8A8A });
                        let bola = if *ligada { c.dir() - 21.0 } else { c.x + 3.0 };
                        self.tela.redondo(r(bola, c.y + 3.0, 18.0, 18.0), 9.0, if *ligada { t.na_primaria } else { 0xFFFFFF });
                        self.area(a, acao.clone(), "");
                    }
                    y += h;
                }
                Bloco::Campo { rotulo, ficha, dica, erro } => {
                    if pintar {
                        self.tela.escrever(rotulo, x, y + 8.0, NORMAL, 13.0, t.apagado, Lado::Esquerda);
                    }
                    y += 20.0;
                    let c = r(x, y, w, 40.0);
                    if pintar {
                        let aberto = self.uso == Some(Uso::Ficha(*ficha));
                        let borda = if erro.is_some() { t.erro } else if aberto { t.primaria } else { t.linha };
                        self.tela.contornado(c, 12.0, t.cartao, borda, if aberto { 1.5 } else { 1.0 });
                        self.area(c, Acao::Digitar(Uso::Ficha(*ficha)), "");
                        if aberto {
                            self.campo_em = Some((c.dentro(7.0), 14.0));
                        } else {
                            let v = b.valor(*ficha);
                            let v = if ficha.secreta() { "•".repeat(v.chars().count()) } else { v.to_string() };
                            let (s, k) = if v.is_empty() { (dica.clone(), t.apagado) } else { (v, t.texto) };
                            let s = self.tela.cabe(&s, NORMAL, 14.0, w - 24.0);
                            self.tela.escrever(&s, x + 10.0, c.cy(), NORMAL, 14.0, k, Lado::Esquerda);
                        }
                    }
                    y += 40.0;
                    if let Some(e) = erro {
                        y += 4.0 + self.tela.paragrafo(e, x, y + 4.0, w, NORMAL, 13.0, t.erro, pintar);
                    }
                }
                Bloco::Botoes(l) => {
                    if pintar {
                        let mut bx = x - 8.0;
                        for (i, dica, acao) in l {
                            bx += self.botao(bx, y, 40.0, "", Some(*i), Estilo::Simples, acao.clone(), dica) + 6.0;
                        }
                    }
                    y += 40.0;
                }
                Bloco::Linha { titulo, sub, botao, acao } => {
                    if pintar {
                        let k = self.tela.largura(botao, NORMAL, 14.0) + 32.0;
                        self.tela.escrever(titulo, x, y + 10.0, NORMAL, 15.0, t.texto, Lado::Esquerda);
                        let s = self.tela.cabe(sub, NORMAL, 13.0, w - k - 10.0);
                        self.tela.escrever(&s, x, y + 29.0, NORMAL, 13.0, t.apagado, Lado::Esquerda);
                        let a = r(x + w - k, y + 2.0, k, 36.0);
                        self.tela.redondo(a, 18.0, if self.passa(&a) { t.linha } else { t.alto });
                        self.tela.escrever(botao, a.cx(), a.cy(), NORMAL, 14.0, t.texto, Lado::Centro);
                        self.area(a, acao.clone(), "");
                    }
                    y += 40.0;
                }
            }
        }
        y + 16.0 - y0
    }

    // ---------- O botão principal, o andamento e o resultado ----------

    /// Fica preso no pé da coluna. Devolve onde começa.
    fn pintar_pe(&mut self, b: &Bancada, x: f32, w: f32, h: f32) -> f32 {
        let t = self.tela.tema;
        let a = r(x, h - 24.0 - 52.0, w, 52.0);
        if let Some((texto, feito, total)) = self.tarefa.as_ref().filter(|k| k.qual == b.qual).map(|k| (k.texto.clone(), k.feito, k.total)) {
            let c = r(x, a.y - 66.0, w, 54.0);
            let s = if total > 1 { format!("{texto} ({} de {total})", (feito + 1).min(total)) } else { texto };
            let s = self.tela.cabe(&s, NORMAL, 13.0, w - 8.0);
            self.tela.escrever(&s, x + 4.0, c.y + 14.0, NORMAL, 13.0, t.texto, Lado::Esquerda);
            let trilho = r(x, c.y + 34.0, w, 8.0);
            self.tela.redondo(trilho, 4.0, t.linha);
            let k = if total > 0 { feito as f32 / total as f32 } else { 0.0 };
            self.tela.redondo(r(x, trilho.y, (w * k.clamp(0.0, 1.0)).max(8.0), 8.0), 4.0, t.primaria);
            self.tela.redondo(a, 26.0, if self.passa(&a) { t.linha } else { t.alto });
            self.tela.escrever("Cancelar", a.cx(), a.cy(), FORTE, 15.0, t.texto, Lado::Centro);
            self.area(a, Acao::Parar, "");
            return c.y;
        }
        let pronta = b.pronta();
        self.tela.redondo(a, 26.0, if pronta { t.primaria } else { t.alto });
        if pronta && self.passa(&a) {
            self.tela.moldura_redonda(a.dentro(-3.0), 29.0, t.primaria, 1.5);
        }
        let c = if pronta { t.na_primaria } else { t.apagado };
        let s = self.tela.cabe(&b.rotulo(), FORTE, 15.0, w - 32.0);
        self.tela.escrever(&s, a.cx(), a.cy(), FORTE, 15.0, c, Lado::Centro);
        if pronta {
            self.area(a, Acao::Comecar, "");
        }
        let Some((texto, ruim)) = b.resumo() else { return a.y };
        let gerados = b.gerados();
        let botoes = !gerados.is_empty() || b.desfazer.is_some();
        let ht = self.tela.paragrafo(&texto, 0.0, 0.0, w - 40.0, NORMAL, 14.0, t.texto, false);
        let alto = ht + 28.0 + if botoes { 44.0 } else { 0.0 };
        let c = r(x, a.y - 12.0 - alto, w, alto);
        self.tela.redondo(c, 26.0, t.cont);
        self.tela.paragrafo(&texto, x + 20.0, c.y + 14.0, w - 40.0, NORMAL, 14.0, if ruim { t.erro } else { t.no_cont }, true);
        let (mut bx, by) = (x + 8.0, c.pe() - 50.0);
        if b.desfazer.is_some() {
            bx += self.botao(bx, by, 40.0, "Desfazer", Some(Icone::Desfazer), Estilo::Simples, Acao::DesfazerNomes, "") + 2.0;
        }
        if let [p] = gerados.as_slice() {
            bx += self.botao(bx, by, 40.0, "Abrir", None, Estilo::Simples, Acao::AbrirGerado(p.clone()), "") + 2.0;
        }
        if let Some(p) = gerados.first() {
            self.botao(bx, by, 40.0, "Abrir a pasta", None, Estilo::Simples, Acao::PastaDe(p.clone()), "");
        }
        c.y
    }
}
