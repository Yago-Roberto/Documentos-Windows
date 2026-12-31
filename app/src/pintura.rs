// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O desenho das telas. Cada coisa clicável anota a sua área e a sua ação.

use chrono::{DateTime, Local, TimeZone};
use fltk::draw;
use fltk::prelude::*;
use guardado::Escolha;
use guardado::aparencia::{do_zoom, mistura};
use guardado::icones::Icone;
use nucleo::arquivo::{nome, tamanho_legivel};
use nucleo::conv::formatos::extensao;

use crate::aba::{Aba, Fase, Ferramenta, LARGURA_MINI, PONTO};
use crate::bancada::Qual;
use crate::folhas::{Folha, em_volta_da_mini};
use crate::janela::{Acao, App, Area, BARRA, CORES, Grupo, Lugar, PAPEL, STATUS, Uso};
use crate::tela::{Cor, ESCURO, FORTE, Lado, NORMAL, R, RAIO, RAIO_GRANDE, Tela, r};
use crate::win::{self, Botao};

pub const REPOSITORIO: &str = "https://github.com/Yago-Roberto/Documentos-Windows";

#[derive(Clone, Copy, PartialEq)]
pub enum Estilo {
    /// Sem fundo, só com o mouse em cima.
    Simples,
    /// O botão comum, com borda.
    Comum,
    /// Um botão simples que está ligado.
    Ligado,
    /// A ferramenta ou a opção em uso.
    Escolhido,
    Primario,
    Desligado,
}

/// Onde começam as abas: na mesma linha da borda esquerda do documento.
const ABAS: f32 = 48.0;
/// O raio da curva no pé da aba da frente.
const PE: f32 = 6.0;

/// O ícone e a cor de cada tipo de arquivo.
pub fn icone_do_tipo(e: &str, escuro: bool) -> (Icone, Cor) {
    let (i, claro, noite) = match e {
        "pdf" => (Icone::Pdf, 0xB3261E, 0xFF99A4),
        "epub" | "mobi" | "fb2" | "xps" | "oxps" | "cbz" | "cbt" => (Icone::Livro, 0x6B3FA0, 0xC9A7F5),
        "csv" | "tsv" | "xlsx" | "xls" => (Icone::Tabela, 0x1B7346, 0x7FD6A4),
        "heic" | "heif" | "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "avif" | "svg" => (Icone::Imagem, 0x8A4B08, 0xF0B27A),
        "md" | "markdown" | "txt" | "log" | "html" | "htm" | "json" | "srt" | "vtt" | "docx" | "doc" => (Icone::Escrito, 0x4A5568, 0xB8C4D6),
        _ => (Icone::Papel, 0x4A5568, 0xB8C4D6),
    };
    (i, if escuro { noite } else { claro })
}

/// O ícone de um item de menu.
fn icone_do_item(a: &Acao) -> Option<Icone> {
    Some(match a {
        Acao::Folha(f) => return crate::folhas::icone(*f),
        Acao::Ajustar { inteira: false } => Icone::Largura,
        Acao::Ajustar { inteira: true } => Icone::Inteira,
        Acao::SalvarComo => Icone::Salvar,
        Acao::Imprimir => Icone::Imprimir,
        Acao::Levar(..) => Icone::Converter,
        Acao::AbrirPasta | Acao::PastaDe(_) => Icone::Pasta,
        _ => return None,
    })
}

/// O retângulo em volta de quatro cantos.
fn em_volta(f: &[f32; 8]) -> R {
    let (x0, x1) = (f[0].min(f[2]).min(f[4]).min(f[6]), f[0].max(f[2]).max(f[4]).max(f[6]));
    let (y0, y1) = (f[1].min(f[3]).min(f[5]).min(f[7]), f[1].max(f[3]).max(f[5]).max(f[7]));
    r(x0, y0, x1 - x0, y1 - y0)
}

/// O grupo e a hora de um recente.
fn dia(quando: i64) -> (&'static str, String) {
    let Some(t) = Local.timestamp_opt(quando, 0).single() else { return ("Antes", String::new()) };
    let agora: DateTime<Local> = Local::now();
    match (agora.date_naive() - t.date_naive()).num_days() {
        ..=0 => ("Hoje", t.format("%H:%M").to_string()),
        1 => ("Ontem", t.format("%H:%M").to_string()),
        2..=6 => ("Esta semana", t.format("%d/%m").to_string()),
        _ => ("Antes", t.format("%d/%m/%Y").to_string()),
    }
}

/// As duas últimas pastas do caminho bastam para reconhecer o lugar.
fn pasta(p: &std::path::Path) -> String {
    let l: Vec<String> = p.parent().into_iter().flat_map(|p| p.iter()).map(|x| x.to_string_lossy().into_owned()).collect();
    l[l.len().saturating_sub(2)..].join(std::path::MAIN_SEPARATOR_STR)
}

impl App {
    pub fn area(&mut self, r: R, acao: Acao, dica: &'static str) {
        // Dentro de uma lista rolada, só a parte que aparece recebe cliques
        let r = match &self.corte {
            Some(c) => {
                let (x, y) = (r.x.max(c.x), r.y.max(c.y));
                R { x, y, w: r.dir().min(c.dir()) - x, h: r.pe().min(c.pe()) - y }
            }
            None => r,
        };
        if r.w > 0.0 && r.h > 0.0 {
            self.areas.push(Area { r, acao, dica });
        }
    }

    pub fn passa(&self, a: &R) -> bool {
        let (x, y) = self.mouse;
        (self.em_cima || !self.coberto()) && a.tem(x, y) && self.corte.is_none_or(|c| c.tem(x, y))
    }

    /// Botão do tamanho do texto; devolve a largura. Sem texto, é só o ícone.
    #[allow(clippy::too_many_arguments)]
    pub fn botao(&mut self, x: f32, y: f32, h: f32, texto: &str, icone: Option<Icone>, e: Estilo, acao: Acao, dica: &'static str) -> f32 {
        let w = if texto.is_empty() { h } else { self.tela.largura(texto, NORMAL, 14.0) + 24.0 + if icone.is_some() { lado_do_icone(h) + 8.0 } else { 0.0 } };
        self.botao_em(r(x, y, w, h), texto, icone, e, acao, dica);
        w
    }

    pub fn largura_botao(&self, texto: &str, icone: bool) -> f32 {
        self.tela.largura(texto, NORMAL, 14.0) + if icone { 48.0 } else { 24.0 }
    }

    /// Botão que ocupa a área toda, com o texto no meio.
    pub fn botao_em(&mut self, a: R, texto: &str, icone: Option<Icone>, e: Estilo, acao: Acao, dica: &'static str) {
        let t = self.tela.tema;
        let passa = e != Estilo::Desligado && self.passa(&a);
        let c = match e {
            Estilo::Escolhido | Estilo::Primario => {
                self.tela.redondo(a, RAIO, if passa { mistura(t.primaria, t.cartao, 0.88) } else { t.primaria });
                t.na_primaria
            }
            Estilo::Comum => {
                self.tela.controle(a, if passa { t.alto } else { t.controle }, t.borda, t.borda_baixo, 1.0);
                t.texto
            }
            Estilo::Simples | Estilo::Ligado => {
                if passa || e == Estilo::Ligado {
                    self.tela.redondo(a, RAIO, t.alto);
                }
                t.texto
            }
            Estilo::Desligado => {
                if !texto.is_empty() {
                    self.tela.contornado(a, RAIO, t.alto, t.linha, 1.0);
                }
                t.desligado
            }
        };
        // Só o botão largo do pé das ferramentas tem a letra forte
        let f = if e == Estilo::Primario && a.h > 34.0 { FORTE } else { NORMAL };
        let k = icone.map_or(0.0, |_| lado_do_icone(a.h));
        let vao = if icone.is_some() && !texto.is_empty() { 8.0 } else { 0.0 };
        let texto = if texto.is_empty() { String::new() } else { self.tela.cabe(texto, f, 14.0, a.w - 16.0 - k - vao) };
        let lt = if texto.is_empty() { 0.0 } else { self.tela.largura(&texto, f, 14.0) };
        let x = a.cx() - (k + vao + lt) / 2.0;
        if let Some(i) = icone {
            self.tela.icone_de(i, x + k / 2.0, a.cy(), k, c, e == Estilo::Escolhido);
        }
        self.tela.escrever(&texto, x + k + vao, a.cy(), f, 14.0, c, Lado::Esquerda);
        if e != Estilo::Desligado {
            self.area(a, acao, dica);
        }
    }

    /// Campo de digitar, com o que está escrito nele ou a dica.
    pub fn caixa(&mut self, a: R, uso: Uso, valor: &str, dica: &str, errado: bool, lupa: bool) {
        let t = self.tela.tema;
        let aberto = self.uso.as_ref() == Some(&uso);
        let baixo = if errado { t.erro } else if aberto { t.primaria } else { t.apagado };
        self.tela.controle(a, t.controle, t.borda, baixo, if aberto || errado { 2.0 } else { 1.0 });
        let c = r(a.x + 7.0, a.y + 4.0, a.w - 14.0 - if lupa { 24.0 } else { 0.0 }, a.h - 8.0);
        if lupa {
            self.tela.icone(Icone::Buscar, a.dir() - 18.0, a.cy(), 16.0, t.apagado);
        }
        self.area(a, Acao::Digitar(uso), "");
        if aberto {
            self.campo_em = Some((c, 14.0));
        } else {
            let (s, k) = if valor.is_empty() { (dica, t.apagado) } else { (valor, t.texto) };
            let s = self.tela.cabe(s, NORMAL, 14.0, c.w - 6.0);
            self.tela.escrever(&s, c.x + 3.0, a.cy(), NORMAL, 14.0, k, Lado::Esquerda);
        }
    }

    /// Chave de ligar e desligar, com a ponta direita em [dir].
    pub fn chave(&mut self, dir: f32, cy: f32, ligada: bool, pode: bool) {
        let t = self.tela.tema;
        let a = r(dir - 40.0, cy - 10.0, 40.0, 20.0);
        let borda = if !pode { t.desligado } else if ligada { t.primaria } else { t.apagado };
        self.tela.contornado(a, 10.0, if ligada { borda } else { t.cartao }, borda, 1.0);
        let bola = if ligada { a.dir() - 16.0 } else { a.x + 4.0 };
        self.tela.redondo(r(bola, cy - 6.0, 12.0, 12.0), 6.0, if ligada { t.na_primaria } else { borda });
    }

    /// Tudo que fica embaixo dos campos do FLTK.
    pub fn pintar(&mut self) {
        self.areas.clear();
        self.em_cima = false;
        self.inteiro = true;
        (self.campo_em, self.texto_em, self.trilho) = (None, None, None);
        let (w, h) = self.tamanho();
        let t = self.tela.tema;
        self.tela.cheio(r(0.0, 0.0, w + 1.0, h + 1.0), t.fundo);
        let c = self.conteudo();
        if let Lugar::Documento(_) = self.lugar {
            self.tela.redondo(c, RAIO_GRANDE, t.camada);
        } else {
            self.tela.contornado(c, RAIO_GRANDE, t.camada, t.linha, 1.0);
        }
        let dentro = r(c.x + 1.0, c.y + 1.0, w - c.x - 1.0, h - c.y - 1.0);
        match self.lugar {
            Lugar::Recentes => self.pintar_recentes(),
            Lugar::Configuracoes => {
                self.cortar(dentro);
                self.pintar_configuracoes();
                self.soltar_corte();
            }
            Lugar::Ferramentas => {
                self.cortar(dentro);
                self.pintar_ferramentas();
                self.soltar_corte();
            }
            Lugar::Bancada(q) => self.pintar_bancada(q),
            Lugar::Documento(_) => self.pintar_documento(),
        }
        self.pintar_menu(h);
        self.pintar_abas(w);
        self.base = self.areas.len();
    }

    /// Uma superfície solta em cima da tela: menu, aviso ou dica.
    fn solta(&mut self, a: R, raio: f32) {
        let t = self.tela.tema;
        self.flutuam.push(a);
        self.tela.contornado(a, raio, t.menu, t.borda, 1.0);
    }

    /// O que fica por cima de tudo: listas, perguntas e avisos.
    pub fn pintar_por_cima(&mut self) {
        self.areas.truncate(self.base);
        self.flutuam.clear();
        self.em_cima = true;
        self.pintar_flutuantes();
        if self.lista.is_some() {
            self.pintar_lista();
        }
        if self.assina.is_some() {
            self.pintar_assinatura();
        }
        if self.dialogo.is_some() {
            self.pintar_dialogo();
        }
        let (w, h) = self.tamanho();
        if self.coberto() {
            // Uma pergunta aberta não prende a janela
            for (a, b) in self.botoes_da_janela(w) {
                self.area(a, Acao::Janela(b), "");
            }
        }
        let t = self.tela.tema;
        if let Some((m, _)) = self.aviso.clone() {
            // Nas ferramentas, o aviso não pode cobrir o botão principal
            let (x, dir) = (self.largura_menu(), if let Lugar::Bancada(_) = self.lugar { self.coluna_das_opcoes().0 } else { w });
            let m = self.tela.cabe(&m, NORMAL, 14.0, dir - x - 64.0);
            let lw = self.tela.largura(&m, NORMAL, 14.0) + 32.0;
            let a = r((x + dir - lw) / 2.0, h - 92.0, lw, 44.0);
            self.solta(a, RAIO_GRANDE);
            self.tela.escrever(&m, a.cx(), a.cy(), NORMAL, 14.0, t.texto, Lado::Centro);
        }
        if let Some(a) = self.foco.and_then(|f| self.focaveis().nth(f)).map(|a| a.r) {
            self.tela.moldura_redonda(a.dentro(-2.0), RAIO + 2.0, t.texto, 2.0);
        }
        if let Some((d, a)) = self.dica() {
            let lw = self.tela.largura(d, NORMAL, 12.0) + 18.0;
            let b = r((a.cx() - lw / 2.0).clamp(4.0, w - lw - 4.0), if a.pe() + 36.0 > h { a.y - 34.0 } else { a.pe() + 6.0 }, lw, 28.0);
            self.solta(b, RAIO);
            self.tela.escrever(d, b.cx(), b.cy(), NORMAL, 12.0, t.texto, Lado::Centro);
        }
        self.em_cima = false;
    }

    /// As partes da janela que o Mica não atravessa, em pontos reais.
    pub fn opacas(&self) -> Vec<[i32; 5]> {
        let raio = self.tela.p(RAIO_GRANDE);
        let c = self.conteudo();
        // A aba da frente e a barra de comandos são uma peça só: o Mica aparece nas duas, ou em nenhuma
        let conteudo = match self.lugar {
            Lugar::Documento(_) => (r(c.x, c.y + 48.0, c.w, c.h - 48.0), 0),
            _ => (c, raio),
        };
        let px = |(a, raio): (R, i32)| {
            let (x, y, w, h) = self.tela.px(a);
            [x, y, w, h, raio]
        };
        std::iter::once(conteudo).chain(self.flutuam.iter().map(|a| (*a, raio))).map(px).collect()
    }

    fn pintar_menu(&mut self, h: f32) {
        let w = self.largura_menu();
        let t = self.tela.tema;
        for (y, i, s, l) in [
            (BARRA + 8.0, Icone::Relogio, "Recentes", Lugar::Recentes),
            (BARRA + 48.0, Icone::Ferramentas, "Ferramentas", Lugar::Ferramentas),
            (BARRA + 88.0, Icone::Converter, "Conversor", Lugar::Bancada(Qual::Converter)),
            (h - 44.0, Icone::Configuracoes, "Configurações", Lugar::Configuracoes),
        ] {
            let a = r(4.0, y, w - 8.0, 36.0);
            let ativo = self.lugar == l || matches!((self.lugar, l), (Lugar::Bancada(q), Lugar::Ferramentas) if q != Qual::Converter);
            if ativo || self.passa(&a) {
                self.tela.redondo(a, RAIO, t.alto);
            }
            if ativo {
                self.tela.redondo(r(a.x, a.cy() - 8.0, 3.0, 16.0), 1.5, t.primaria);
            }
            self.tela.icone_de(i, 24.0, a.cy(), 20.0, t.texto, ativo);
            let curto = w < 100.0;
            if !curto {
                self.tela.escrever(s, 48.0, a.cy(), NORMAL, 14.0, t.texto, Lado::Esquerda);
            }
            self.area(a, Acao::Ir(l), if curto { s } else { "" });
        }
    }

    /// Minimizar, maximizar e fechar, quando a barra de título é do programa.
    fn botoes_da_janela(&self, w: f32) -> Vec<(R, Botao)> {
        let l = [Botao::Minimizar, Botao::Maximizar, Botao::Fechar];
        l.into_iter().enumerate().filter(|_| self.moldura).map(|(i, b)| (r(w - 46.0 * (3 - i) as f32, 0.0, 46.0, BARRA), b)).collect()
    }

    fn pintar_abas(&mut self, w: f32) {
        let t = self.tela.tema;
        self.tela.programa(24.0, 20.0, 16.0);
        let botoes = self.botoes_da_janela(w);
        let n = self.abas.len();
        // Ficam livres o botão de abrir, 40 para arrastar a janela e os botões dela
        let espaco = w - ABAS - 38.0 - 40.0 - 46.0 * botoes.len() as f32;
        let quantas = n.min((espaco / 38.0) as usize).max(1);
        let cada = (espaco / quantas as f32 - 2.0).min(246.0);
        // Se nem todas cabem, a aba da frente continua à vista
        let de = self.indice().map_or(0, |i| (i + 1).saturating_sub(quantas));
        let l: Vec<_> = self.abas.iter().skip(de).take(quantas).map(|a| (a.id, a.nome(), a.situacao.alterado)).collect();
        let mut x = ABAS;
        let mut livres = Vec::new();
        self.tela.recortar(r(0.0, 0.0, w, BARRA + 1.0));
        for (id, nome, mudado) in l {
            let ativa = self.lugar == Lugar::Documento(id);
            let a = r(x, 6.0, cada, BARRA - 6.0);
            let c = if ativa { t.texto } else { t.apagado };
            if ativa {
                self.pintar_aba_da_frente(a);
            } else if self.passa(&a) {
                self.tela.redondo(r(a.x, a.y, a.w, a.h - 3.0), RAIO, t.alto);
            }
            let (i, ci) = icone_do_tipo(&extensao(&nome), t.escuro);
            self.tela.icone(i, if cada < 60.0 { a.cx() } else { a.x + 18.0 }, a.cy(), 16.0, ci);
            self.area(a, Acao::Ir(Lugar::Documento(id)), "");
            livres.push(a);
            let fecha = cada >= 90.0;
            let cabe = cada - 34.0 - if fecha { 34.0 } else { 6.0 } - if mudado { 15.0 } else { 0.0 };
            let mut fim = a.x + 34.0;
            if cabe > 14.0 {
                let s = self.tela.cabe(&nome, NORMAL, 12.0, cabe);
                self.tela.escrever(&s, fim, a.cy(), NORMAL, 12.0, c, Lado::Esquerda);
                fim += self.tela.largura(&s, NORMAL, 12.0);
            }
            if mudado {
                // Numa aba muito estreita, o ponto fica no canto do ícone
                let p = if cada < 60.0 { r(a.cx() + 5.0, a.cy() - 10.0, 7.0, 7.0) } else { r(fim + 7.0, a.cy() - 3.0, 7.0, 7.0) };
                self.tela.redondo(p, 3.5, c);
            }
            if fecha {
                let b = r(a.dir() - 32.0, a.cy() - 12.0, 28.0, 24.0);
                if self.passa(&b) {
                    self.tela.redondo(b, RAIO, t.linha);
                }
                self.tela.icone(Icone::Fechar, b.cx(), b.cy(), 12.0, c);
                self.area(b, Acao::FecharAba(id), "Fechar (Ctrl+W)");
            }
            x += cada + 2.0;
        }
        draw::pop_clip();
        let b = r(x + 4.0, 7.0, 32.0, 28.0);
        self.botao_em(b, "", Some(Icone::Abrir), Estilo::Simples, Acao::Escolher, "Abrir arquivo (Ctrl+O)");
        livres.push(b);
        let maior = self.janela.maximize_active();
        let mut maximizar = [0; 4];
        for (a, b) in botoes {
            let (passa, i) = match b {
                Botao::Minimizar => (self.passa(&a), Icone::Menos),
                Botao::Maximizar => (self.no_maximizar, if maior { Icone::Restaurar } else { Icone::Maximizar }),
                Botao::Fechar => (self.passa(&a), Icone::Fechar),
            };
            let mut c = t.texto;
            if passa {
                let vermelho = b == Botao::Fechar;
                self.tela.cheio(a, if vermelho { 0xC42B1C } else { t.alto });
                c = if vermelho { 0xFFFFFF } else { c };
            }
            self.tela.icone(i, a.cx(), a.cy(), if b == Botao::Maximizar { 12.0 } else { 14.0 }, c);
            self.area(a, Acao::Janela(b), "");
            if b == Botao::Maximizar {
                let (x, y, w, h) = self.tela.px(a);
                maximizar = [x, y, w, h];
            } else {
                livres.push(a);
            }
        }
        if self.moldura {
            let l = livres.into_iter().map(|a| self.tela.px(a)).map(|(x, y, w, h)| [x, y, w, h]).collect();
            win::zonas(self.tela.p(BARRA), l, maximizar);
        }
    }

    /// O fundo da aba da frente, que se abre no pé para encostar na barra de comandos.
    fn pintar_aba_da_frente(&mut self, a: R) {
        let t = self.tela.tema;
        self.tela.redondo(r(a.x, a.y, a.w, a.h + 20.0), RAIO_GRANDE, t.camada);
        let primeira = a.x <= ABAS;
        if primeira {
            // Na ponta esquerda, a aba desce reta: sem o pé e sem o canto redondo do conteúdo, que fariam um degrau
            draw::push_no_clip();
            self.tela.cheio(r(a.x, a.pe() - PE, RAIO_GRANDE, PE + RAIO_GRANDE), t.camada);
            draw::pop_clip();
        }
        for (x, bola) in [(a.x - PE, a.x - 2.0 * PE), (a.dir(), a.dir())].into_iter().skip(primeira.into()) {
            self.tela.recortar(r(x, a.pe() - PE, PE, PE));
            self.tela.cheio(r(x, a.pe() - PE, PE, PE), t.camada);
            self.tela.redondo(r(bola, a.pe() - 2.0 * PE, 2.0 * PE, 2.0 * PE), PE, t.fundo);
            draw::pop_clip();
        }
    }

    /// O título de uma tela e a linha embaixo dele.
    pub fn titulo(&mut self, s: &str, sub: &str, x: f32, y: f32, largura: f32) {
        let t = self.tela.tema;
        self.tela.escrever(s, x, y + 42.0, FORTE, 28.0, t.texto, Lado::Esquerda);
        let sub = self.tela.cabe(sub, NORMAL, 14.0, largura);
        self.tela.escrever(&sub, x, y + 74.0, NORMAL, 14.0, t.apagado, Lado::Esquerda);
    }

    // ---------- Recentes ----------

    fn pintar_recentes(&mut self) {
        let t = self.tela.tema;
        let (w, h) = self.tamanho();
        let m = self.margem();
        let (x, dir) = (self.largura_menu() + m, w - m);
        let total = self.recentes.len();
        self.titulo("Recentes", "", x, BARRA, 0.0);
        let lb = self.largura_botao("Abrir arquivo", true);
        self.botao(dir - lb, BARRA + 26.0, 32.0, "Abrir arquivo", Some(Icone::Pasta), Estilo::Primario, Acao::Escolher, "");
        let mut y = BARRA + 68.0;
        if total == 0 {
            self.tela.escrever("Os arquivos que você abrir aparecem aqui.", x, y + 16.0, NORMAL, 14.0, t.texto, Lado::Esquerda);
            let s = self.tela.cabe("Solte um arquivo na janela ou use Abrir arquivo: PDF, EPUB, XPS, Markdown, CSV, texto, imagens e mais.", NORMAL, 14.0, dir - x);
            self.tela.escrever(&s, x, y + 40.0, NORMAL, 14.0, t.apagado, Lado::Esquerda);
            self.altura = 0.0;
            return;
        }
        let lc = 280f32.min(dir - lb - 12.0 - x - 150.0);
        if lc > 90.0 {
            let valor = self.procurado.clone();
            self.caixa(r(dir - lb - 12.0 - lc, BARRA + 26.0, lc, 32.0), Uso::Recentes, &valor, "Pesquisar nos recentes", false, true);
        }

        // Filtros por tipo, só com os tipos que existem na lista
        let mut tipos: Vec<(usize, String)> = Vec::new();
        for e in self.recentes.iter().map(|r| extensao(&nome(&r.caminho))).filter(|e| !e.is_empty()) {
            match tipos.iter_mut().find(|t| t.1 == e) {
                Some(t) => t.0 += 1,
                None => tipos.push((1, e)),
            }
        }
        // Os mais comuns primeiro
        tipos.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        if tipos.len() > 1 {
            let mut cx = x - 12.0;
            let nomes: Vec<Option<String>> = std::iter::once(None).chain(tipos.into_iter().map(|t| Some(t.1))).collect();
            for f in nomes {
                let s = f.as_ref().map_or("Tudo".to_string(), |e| e.to_uppercase());
                let sim = self.filtro == f;
                let letra = if sim { FORTE } else { NORMAL };
                // A largura é a da letra forte, para nada andar quando a escolha muda
                let lw = self.tela.largura(&s, FORTE, 14.0) + 24.0;
                if cx + lw > dir + 12.0 {
                    cx = x - 12.0;
                    y += 36.0;
                }
                let a = r(cx, y, lw, 36.0);
                if self.passa(&a) {
                    self.tela.redondo(a, RAIO, t.alto);
                }
                self.tela.escrever(&s, a.cx(), a.cy(), letra, 14.0, if sim { t.texto } else { t.apagado }, Lado::Centro);
                if sim {
                    self.tela.redondo(r(a.cx() - 8.0, a.pe() - 5.0, 16.0, 3.0), 1.5, t.primaria);
                }
                self.area(a, Acao::Filtro(f), "");
                cx += lw + 2.0;
            }
            y += 36.0;
        }
        y += 12.0;

        let procurado = nucleo::selecao::simples(&self.procurado);
        let l: Vec<_> = self
            .recentes
            .iter()
            .filter(|r| {
                let n = nome(&r.caminho);
                self.filtro.as_ref().is_none_or(|f| *f == extensao(&n)) && nucleo::selecao::simples(&n).contains(&procurado)
            })
            .cloned()
            .collect();
        let mesa = r(x - 12.0, y, dir - x + 24.0, h - y);
        self.cortar(mesa);
        y -= self.rolagem;
        let coluna = |k: f32| mesa.x + mesa.w * k + 12.0;
        let mut grupo = "";
        for (k, i) in l.iter().enumerate() {
            let (g, hora) = dia(i.quando);
            if g != grupo {
                if k > 0 {
                    y += 16.0;
                }
                self.tela.escrever(g, x, y + 10.0, FORTE, 14.0, t.texto, Lado::Esquerda);
                y += 24.0;
                if k == 0 {
                    for (s, k) in [("Nome", 0.0), ("Pasta", 0.46), ("Aberto", 0.72)] {
                        self.tela.escrever(s, coluna(k), y + 16.0, NORMAL, 12.0, t.apagado, Lado::Esquerda);
                    }
                    self.tela.escrever("Tamanho", dir, y + 16.0, NORMAL, 12.0, t.apagado, Lado::Direita);
                    self.tela.linha(mesa.x, y + 31.0, mesa.w);
                    y += 32.0;
                }
                grupo = g;
            }
            let a = r(mesa.x, y, mesa.w, 40.0);
            y += 40.0;
            if a.pe() < mesa.y || a.y > h {
                continue;
            }
            if self.passa(&a) {
                self.tela.redondo(a, RAIO, t.alto);
            }
            let n = nome(&i.caminho);
            let (ic, c) = icone_do_tipo(&extensao(&n), t.escuro);
            self.tela.icone(ic, x + 10.0, a.cy(), 20.0, c);
            let s = self.tela.cabe(&n, NORMAL, 14.0, mesa.w * 0.46 - 56.0);
            self.tela.escrever(&s, x + 32.0, a.cy(), NORMAL, 14.0, t.texto, Lado::Esquerda);
            let s = self.tela.cabe(&pasta(&i.caminho), NORMAL, 14.0, mesa.w * 0.26 - 24.0);
            self.tela.escrever(&s, coluna(0.46), a.cy(), NORMAL, 14.0, t.apagado, Lado::Esquerda);
            let s = self.tela.cabe(&hora, NORMAL, 14.0, mesa.w * 0.14 - 8.0);
            self.tela.escrever(&s, coluna(0.72), a.cy(), NORMAL, 14.0, t.apagado, Lado::Esquerda);
            if let Some(b) = self.tamanhos.get(&i.caminho) {
                self.tela.escrever(&tamanho_legivel(*b), dir, a.cy(), NORMAL, 14.0, t.apagado, Lado::Direita);
            }
            self.area(a, Acao::Abrir(i.caminho.clone()), "");
        }
        if l.is_empty() {
            self.tela.escrever("Nenhum recente com esse nome.", x, y + 16.0, NORMAL, 14.0, t.texto, Lado::Esquerda);
        }
        self.soltar_corte();
        self.altura = y + self.rolagem + 24.0;
    }

    // ---------- Configurações ----------

    /// Cartão de uma configuração, com lugar para um controle de largura [k] na direita.
    fn cartao(&mut self, a: (f32, f32, f32), icone: Option<Icone>, titulo: &str, sub: &str, k: f32) -> R {
        let t = self.tela.tema;
        let (x, y, w) = a;
        let tx = if icone.is_some() { 52.0 } else { 72.0 };
        let largura = w - tx - 16.0 - if k > 0.0 { k + 16.0 } else { 0.0 };
        let ht = self.tela.paragrafo(sub, 0.0, 0.0, largura, NORMAL, 12.0, t.apagado, false);
        let c = r(x, y, w, (ht + 44.0).max(68.0));
        self.tela.contornado(c, RAIO, t.cartao, t.linha, 1.0);
        match icone {
            Some(i) => self.tela.icone(i, x + 26.0, c.cy(), 20.0, t.texto),
            None => self.tela.programa(x + 36.0, c.cy(), 40.0),
        }
        let ty = c.cy() - (20.0 + ht) / 2.0;
        self.tela.escrever(titulo, x + tx, ty + 10.0, NORMAL, 14.0, t.texto, Lado::Esquerda);
        self.tela.paragrafo(sub, x + tx, ty + 20.0, largura, NORMAL, 12.0, t.apagado, true);
        c
    }

    /// Cartão com uma chave. Sem [acao], ela não pode ser mudada.
    fn cartao_de_chave(&mut self, a: (f32, f32, f32), icone: Icone, textos: (&str, &str), ligada: bool, acao: Option<Acao>) -> f32 {
        let c = self.cartao(a, Some(icone), textos.0, textos.1, 130.0);
        let t = self.tela.tema;
        self.chave(c.dir() - 16.0, c.cy(), ligada, acao.is_some());
        self.tela.escrever(if ligada { "Ativado" } else { "Desativado" }, c.dir() - 68.0, c.cy(), NORMAL, 14.0, if acao.is_some() { t.texto } else { t.apagado }, Lado::Direita);
        if let Some(acao) = acao {
            self.area(r(c.dir() - 146.0, c.cy() - 16.0, 134.0, 32.0), acao, "");
        }
        c.pe() + 4.0
    }

    /// Cartão com um botão à direita.
    fn cartao_de_botao(&mut self, a: (f32, f32, f32), icone: Icone, textos: (&str, &str), botao: Option<(&str, bool, Acao)>) -> f32 {
        let k = botao.as_ref().map_or(0.0, |b| self.largura_botao(b.0, false));
        let c = self.cartao(a, Some(icone), textos.0, textos.1, k);
        if let Some((s, pode, acao)) = botao {
            self.botao(c.dir() - 16.0 - k, c.cy() - 16.0, 32.0, s, None, if pode { Estilo::Comum } else { Estilo::Desligado }, acao, "");
        }
        c.pe() + 4.0
    }

    fn pintar_configuracoes(&mut self) {
        let t = self.tela.tema;
        let m = self.margem();
        let x = self.largura_menu() + m;
        let largura = (self.tamanho().0 - m - x).min(860.0);
        let mut y = BARRA - self.rolagem;
        self.titulo("Configurações", "", x, y, 0.0);
        y += 60.0;
        let grupo = |s: &mut App, nome: &str, y: f32| {
            s.tela.escrever(nome, x, y + 34.0, FORTE, 14.0, t.texto, Lado::Esquerda);
            y + 52.0
        };

        y = grupo(self, "Aparência", y);
        let c = self.cartao((x, y, largura), Some(Icone::Lua), "Tema", "Vale para o programa todo. O modo noturno das páginas é à parte.", 180.0);
        let b = r(c.dir() - 196.0, c.cy() - 16.0, 180.0, 32.0);
        let passa = self.passa(&b);
        self.tela.controle(b, if passa { t.alto } else { t.controle }, t.borda, t.borda_baixo, 1.0);
        self.tela.escrever(nome_do_tema(self.pref.tema), b.x + 11.0, b.cy(), NORMAL, 14.0, t.texto, Lado::Esquerda);
        self.tela.icone(Icone::Baixo, b.dir() - 18.0, b.cy(), 12.0, t.apagado);
        self.area(b, Acao::EscolherTema, "");
        y = c.pe() + 4.0;
        let textos = ("Fundo Mica", if self.mica_pode { "O fundo da janela deixa passar a cor do papel de parede." } else { "Só no Windows 11." });
        y = self.cartao_de_chave((x, y, largura), Icone::Camadas, textos, self.mica_pode && self.quer_mica(), self.mica_pode.then_some(Acao::Mica));
        if self.tons.is_some() {
            let textos = ("Cor de destaque do Windows", "Desativada, o programa usa a framboesa do ícone.");
            y = self.cartao_de_chave((x, y, largura), Icone::Cores, textos, self.pref.destaque, Some(Acao::Destaque));
        }

        y = grupo(self, "Arquivos", y - 4.0);
        if let Some((esta, daqui)) = win::no_abrir_com() {
            let s = match (esta, daqui) {
                (false, _) => "Acrescenta o Documentos à lista do \"Abrir com\" do Windows. Os programas padrão não mudam.",
                (true, true) => "O Documentos está na lista do \"Abrir com\".",
                _ => "O \"Abrir com\" aponta para outra pasta. Acrescente de novo para usar esta cópia.",
            };
            let botao = if daqui { ("Tirar", true, Acao::AbrirCom(false)) } else { ("Acrescentar", true, Acao::AbrirCom(true)) };
            y = self.cartao_de_botao((x, y, largura), Icone::Fora, ("Abrir com", s), Some(botao));
        }
        let textos = ("Lista de recentes", "Tira todos os arquivos da lista. Os arquivos continuam no computador.");
        y = self.cartao_de_botao((x, y, largura), Icone::Relogio, textos, Some(("Limpar recentes", !self.recentes.is_empty(), Acao::LimparRecentes)));

        y = grupo(self, "Sobre", y - 4.0);
        let s = "Lê e edita PDF e abre os arquivos que o Office e o AutoCAD não abrem. Funciona sem internet: nenhum arquivo sai do seu computador.";
        y = self.cartao((x, y, largura), None, concat!("Documentos para Windows ", env!("CARGO_PKG_VERSION")), s, 0.0).pe() + 4.0;
        let textos = ("Código-fonte e licença", "Programa livre sob a GNU GPL versão 3 ou posterior, sem nenhuma garantia.");
        y = self.cartao_de_botao((x, y, largura), Icone::Codigo, textos, Some(("Abrir no navegador", true, Acao::Site(REPOSITORIO))));
        let textos = ("Licenças dos componentes", "MuPDF, da Artifex, e o decodificador heic, sob a AGPL versão 3, o FLTK e os ícones Fluent, da Microsoft.");
        y = self.cartao_de_botao((x, y, largura), Icone::Licenca, textos, crate::janela::licencas().map(|_| ("Ver licenças", true, Acao::Licencas)));
        self.tela.escrever("Copyright (C) 2026 Yago Roberto Reis Costa", x, y + 20.0, NORMAL, 12.0, t.apagado, Lado::Esquerda);
        self.altura = y + self.rolagem + 52.0;
    }

    // ---------- Documento ----------

    fn pintar_documento(&mut self) {
        let Some(i) = self.indice() else { return };
        let (fase, pdf) = (self.abas[i].fase.clone(), self.abas[i].pdf);
        let t = self.tela.tema;
        let m = self.mesa();
        match fase {
            Fase::Pronta => {
                self.pintar_paginas(i);
                if self.tem_opcoes() {
                    self.pintar_grupo(i, r(m.x, m.y - 44.0, m.w, 44.0));
                }
            }
            Fase::Texto => {
                self.tela.cheio(m, t.cartao);
                let alto = if self.abas[i].busca.aberta { 60.0 } else { 8.0 };
                self.texto_em = Some(r(m.x + 8.0, m.y + alto, m.w - 8.0, m.h - alto));
            }
            _ => {
                let m = r(m.x, BARRA + 1.0, m.w, m.pe() + STATUS - BARRA - 1.0);
                return self.pintar_situacao(i, &fase, m);
            }
        }
        self.pintar_barra(i, &fase, pdf);
        self.pintar_status(i, &fase);
        if self.abas[i].busca.aberta {
            self.pintar_busca(i, m);
        }
    }

    /// Abrindo, senha, erro e arquivo de outro programa.
    fn pintar_situacao(&mut self, i: usize, fase: &Fase, m: R) {
        let t = self.tela.tema;
        let id = self.abas[i].id;
        let n = self.abas[i].nome();
        let (titulo, texto) = match fase {
            Fase::Abrindo => return self.tela.escrever("Abrindo…", m.cx(), m.cy(), NORMAL, 14.0, t.apagado, Lado::Centro),
            Fase::Senha { errada: false } => ("Este arquivo tem senha", format!("Digite a senha de {n}.")),
            Fase::Senha { errada: true } => ("A senha não serviu", "Confira maiúsculas e minúsculas e digite de novo.".into()),
            Fase::Externo => ("Este arquivo é de outro programa", format!("{n} abre melhor no programa dele, como o Office ou o AutoCAD.")),
            Fase::Erro(e) => ("Não foi possível abrir", e.clone()),
            _ => return,
        };
        let w = 448f32.min(m.w - 32.0);
        let ht = self.tela.paragrafo(&texto, 0.0, 0.0, w - 48.0, NORMAL, 14.0, t.texto, false);
        let senha = matches!(fase, Fase::Senha { .. });
        let h = 64.0 + ht + if senha { 44.0 } else { 0.0 } + 80.0;
        let a = r(m.cx() - w / 2.0, (m.cy() - h / 2.0).max(m.y), w, h);
        self.tela.contornado(a, RAIO_GRANDE, t.cartao, t.linha, 1.0);
        self.tela.escrever(titulo, a.x + 24.0, a.y + 38.0, FORTE, 20.0, t.texto, Lado::Esquerda);
        self.tela.paragrafo(&texto, a.x + 24.0, a.y + 64.0, w - 48.0, NORMAL, 14.0, t.texto, true);
        let y = a.pe() - 56.0;
        if senha {
            self.caixa(r(a.x + 24.0, y - 56.0, w - 48.0, 32.0), Uso::Senha(id), "", "Senha", matches!(fase, Fase::Senha { errada: true }), false);
        }
        let (rotulo, acao) = if senha { ("Abrir", Acao::Confirmar) } else { ("Abrir no programa padrão", Acao::AbrirFora) };
        let metade = (w - 56.0) / 2.0;
        self.botao_em(r(a.x + 24.0, y, metade, 32.0), rotulo, None, Estilo::Primario, acao, "");
        self.botao_em(r(a.x + 32.0 + metade, y, metade, 32.0), "Fechar", None, Estilo::Comum, Acao::FecharAba(id), "");
    }

    /// Um traço em pé entre dois grupos de botões. Devolve onde o próximo começa.
    pub fn divisa(&mut self, x: f32, cy: f32) -> f32 {
        self.tela.cheio(r(x + 6.0, cy - 10.0, 1.0, 20.0), self.tela.tema.borda);
        x + 13.0
    }

    /// A barra de comandos do documento.
    fn pintar_barra(&mut self, i: usize, fase: &Fase, pdf: bool) {
        let w = self.tamanho().0;
        let y = BARRA + 6.0;
        let cy = y + 18.0;
        let s = self.abas[i].situacao;
        let pronta = *fase == Fase::Pronta;
        let mut x = self.largura_menu() + 12.0;
        if pronta {
            let e = if self.pref.painel == 'm' { Estilo::Ligado } else { Estilo::Simples };
            x += self.botao(x, y, 36.0, "", Some(Icone::Painel), e, Acao::Painel('m'), "Miniaturas") + 4.0;
        }
        if pronta && pdf {
            x = self.divisa(x - 4.0, cy);
            let t = self.tela.tema;
            for (g, texto) in Grupo::TODOS {
                let sim = self.grupo == Some(g);
                // A largura é a da letra forte, para os vizinhos não andarem quando o grupo muda
                let a = r(x, y, self.tela.largura(texto, FORTE, 14.0) + 20.0, 36.0);
                if self.passa(&a) {
                    self.tela.redondo(a, RAIO, t.alto);
                }
                self.tela.escrever(texto, a.cx(), a.cy(), if sim { FORTE } else { NORMAL }, 14.0, if sim { t.texto } else { t.apagado }, Lado::Centro);
                if sim {
                    self.tela.redondo(r(a.x + 10.0, a.pe() - 3.0, a.w - 20.0, 3.0), 1.5, t.primaria);
                }
                self.area(a, Acao::Grupo(g), if sim { "Esconder os comandos" } else { "" });
                x += a.w + 2.0;
            }
        }
        let mut dir = w - 12.0;
        if pronta && pdf {
            dir -= self.largura_botao("Salvar", true);
            // Sem mudanças o botão fica apagado, mas Salvar como continua no menu
            let e = if s.alterado { Estilo::Primario } else { Estilo::Desligado };
            self.botao(dir, y + 2.0, 32.0, "Salvar", Some(Icone::Salvar), e, Acao::Salvar, "Salvar por cima do arquivo (Ctrl+S)");
            dir -= 6.0;
        }
        let mais = if self.lista.as_ref().is_some_and(|l| l.itens.iter().any(|i| i.2 == Acao::Imprimir)) { Estilo::Ligado } else { Estilo::Simples };
        for (ic, e, acao, d) in [
            (Icone::Mais, mais, Acao::Mais, "Mais opções"),
            (Icone::Imprimir, Estilo::Simples, Acao::Imprimir, "Imprimir (Ctrl+P)"),
            (Icone::Buscar, Estilo::Simples, Acao::Buscar, "Pesquisar (Ctrl+F)"),
        ] {
            dir -= 36.0;
            self.botao(dir, y, 36.0, "", Some(ic), e, acao, d);
            dir -= 4.0;
        }
        if pronta && pdf {
            self.divisa(dir - 9.0, cy);
            dir -= 9.0;
            for (ic, pode, acao, d) in
                [(Icone::Refazer, s.pode_refazer, Acao::Refazer, "Refazer (Ctrl+Y)"), (Icone::Desfazer, s.pode_desfazer, Acao::Desfazer, "Desfazer (Ctrl+Z)")]
            {
                dir -= 36.0;
                self.botao(dir, y, 36.0, "", Some(ic), if pode { Estilo::Simples } else { Estilo::Desligado }, acao, d);
                dir -= 4.0;
            }
        }
        let x = self.largura_menu();
        self.tela.linha(x + 1.0, BARRA + 47.0, w - x);
    }

    /// A linha com os comandos do grupo aberto e as opções da ferramenta ligada.
    fn pintar_grupo(&mut self, i: usize, a: R) {
        let t = self.tela.tema;
        self.tela.cheio(a, t.camada);
        self.tela.linha(a.x, a.pe() - 1.0, a.w);
        let a = r(a.x + 7.0, a.y, a.w - 15.0, 38.0);
        self.tela.contornado(a, RAIO, t.cartao, t.linha, 1.0);
        let comandos: &[(Icone, &str, Acao)] = match self.grupo {
            Some(Grupo::Paginas) => return self.pintar_grupo_das_folhas(i, a),
            Some(Grupo::Comentar) => &[
                (Icone::Marcar, "Marcar", Acao::Usar(Ferramenta::Marcar)),
                (Icone::Caneta, "Caneta", Acao::Usar(Ferramenta::Caneta)),
                (Icone::Texto, "Texto", Acao::Usar(Ferramenta::Texto)),
            ],
            Some(Grupo::Assinar) => &[(Icone::Assinar, "Pôr assinatura", Acao::Assinar)],
            Some(Grupo::Proteger) => &[(Icone::Tarjar, "Tarjar trechos", Acao::Usar(Ferramenta::Tarjar)), (Icone::Senha, "Pôr senha", Acao::Levar(Qual::Senha, self.abas[i].caminho.clone()))],
            None => return,
        };
        let mut x = a.x + 6.0;
        for (ic, texto, acao) in comandos {
            let sim = matches!(acao, Acao::Usar(f) if self.abas[i].ferramenta == Some(*f));
            x += self.botao(x, a.cy() - 16.0, 32.0, texto, Some(*ic), if sim { Estilo::Escolhido } else { Estilo::Simples }, acao.clone(), "") + 2.0;
        }
        if self.abas[i].ferramenta.is_none() && self.abas[i].posta.is_none() {
            return;
        }
        x = self.divisa(x, a.cy()) + 4.0;
        let n = self.abas[i].tarjas.len();
        let (texto, cores, tamanho, botao) = match self.abas[i].ferramenta {
            Some(Ferramenta::Marcar) => ("Arraste sobre o texto".to_string(), Some(0), None, None),
            Some(Ferramenta::Caneta) => {
                let e = format!("{:.1}", self.espessura).replace('.', ",");
                ("Desenhe na página".into(), Some(1), Some(("Espessura", e, Acao::Espessura(-0.5), Acao::Espessura(0.5))), None)
            }
            Some(Ferramenta::Texto) => {
                let e = format!("{}", self.letra);
                ("Clique onde escrever".into(), Some(2), Some(("Tamanho", e, Acao::Letra(-1.0), Acao::Letra(1.0))), None)
            }
            Some(Ferramenta::Tarjar) => {
                let s = match n {
                    0 => "Arraste sobre o que esconder".to_string(),
                    1 => "1 trecho. O texto embaixo será apagado de vez.".into(),
                    n => format!("{n} trechos. O texto embaixo será apagado de vez."),
                };
                (s, None, None, (n > 0).then_some(("Criar PDF tarjado", Acao::Tarjar)))
            }
            _ => ("Arraste a assinatura até o lugar".into(), None, None, Some(("Fixar", Acao::FixarAssinatura))),
        };
        if let Some(k) = cores {
            for (n, (nome, c)) in CORES.iter().enumerate() {
                let b = r(x, a.cy() - 16.0, 32.0, 32.0);
                let sim = self.cores[k] == n;
                if sim || self.passa(&b) {
                    self.tela.redondo(b, RAIO, t.alto);
                }
                let q = b.dentro(6.0);
                if sim {
                    self.tela.redondo(q.dentro(-4.0), 14.0, t.texto);
                    self.tela.redondo(q.dentro(-2.0), 12.0, t.cartao);
                    self.tela.redondo(q, 10.0, *c);
                } else {
                    self.tela.contornado(q, 10.0, *c, 0x8A8A8A, 1.0);
                }
                self.area(b, Acao::PorCor(n), nome);
                x += 36.0;
            }
            x += 8.0;
        }
        if let Some((nome, valor, menos, mais)) = tamanho {
            // Numa janela estreita, os botões de mais e menos bastam
            if a.w > 720.0 {
                self.tela.escrever(nome, x, a.cy(), NORMAL, 14.0, t.texto, Lado::Esquerda);
                x += self.tela.largura(nome, NORMAL, 14.0) + 8.0;
            }
            self.botao(x, a.cy() - 16.0, 32.0, "", Some(Icone::Menos), Estilo::Simples, menos, "Diminuir");
            self.tela.escrever(&valor, x + 50.0, a.cy(), NORMAL, 14.0, t.texto, Lado::Centro);
            self.botao(x + 68.0, a.cy() - 16.0, 32.0, "", Some(Icone::Abrir), Estilo::Simples, mais, "Aumentar");
            x += 112.0;
        }
        let mut dir = a.dir() - 6.0;
        if let Some((s, acao)) = botao {
            dir -= self.largura_botao(s, false);
            self.botao(dir, a.cy() - 16.0, 32.0, s, None, Estilo::Primario, acao, "");
            dir -= 12.0;
        }
        if dir - x > 40.0 {
            let s = self.tela.cabe(&texto, NORMAL, 14.0, dir - x);
            self.tela.escrever(&s, x, a.cy(), NORMAL, 14.0, t.apagado, Lado::Esquerda);
        }
    }

    /// Página, página inteira e zoom, no pé da janela.
    fn pintar_status(&mut self, i: usize, fase: &Fase) {
        let t = self.tela.tema;
        let (w, h) = self.tamanho();
        let x = self.largura_menu();
        let a = r(x + 1.0, h - STATUS, w - x - 1.0, STATUS);
        self.tela.cheio(a, t.camada);
        self.tela.linha(a.x, a.y, a.w);
        let cy = a.cy();
        let pronta = *fase == Fase::Pronta;
        let zoom = if pronta { (self.abas[i].zoom * 100.0).round() as i32 } else { self.zoom_do_texto() };
        // Um botão só com texto, na letra pequena da barra
        let escrito = |s: &mut App, a: R, texto: &str, acao: Acao, dica: &'static str| {
            if s.passa(&a) {
                s.tela.redondo(a, RAIO, t.alto);
            }
            s.tela.escrever(texto, a.cx(), a.cy(), NORMAL, 12.0, t.apagado, Lado::Centro);
            s.area(a, acao, dica);
        };
        let mini = |s: &mut App, x: f32, i: Icone, acao: Acao, dica: &'static str| {
            let b = r(x, cy - 12.0, 28.0, 24.0);
            if s.passa(&b) {
                s.tela.redondo(b, RAIO, t.alto);
            }
            s.tela.icone(i, b.cx(), b.cy(), 16.0, t.apagado);
            s.area(b, acao, dica);
        };
        let b = r(w - 60.0, cy - 12.0, 52.0, 24.0);
        escrito(self, b, &format!("{zoom}%"), Acao::Zoom(0.0), "Tamanho real (Ctrl+0)");
        mini(self, b.x - 32.0, Icone::Abrir, Acao::Zoom(1.25), "Aumentar (Ctrl++)");
        if !pronta {
            return mini(self, b.x - 64.0, Icone::Menos, Acao::Zoom(0.8), "Diminuir (Ctrl+-)");
        }
        let trilho = r(b.x - 36.0 - 120.0, cy - 2.0, 120.0, 4.0);
        let px = trilho.x + trilho.w * do_zoom(self.abas[i].zoom);
        self.tela.redondo(trilho, 2.0, if t.escuro { 0x8A8A8A } else { 0x9A9A9A });
        self.tela.redondo(r(trilho.x, trilho.y, (px - trilho.x).max(4.0), 4.0), 2.0, t.primaria);
        self.tela.contornado(r(px - 8.0, cy - 8.0, 16.0, 16.0), 8.0, t.cartao, t.borda_baixo, 1.0);
        let k = if self.passa(&r(px - 8.0, cy - 8.0, 16.0, 16.0)) { 5.0 } else { 4.0 };
        self.tela.redondo(r(px - k, cy - k, 2.0 * k, 2.0 * k), k, t.primaria);
        self.trilho = Some(trilho);
        self.area(r(trilho.x - 8.0, cy - 12.0, trilho.w + 16.0, 24.0), Acao::Nada, "Zoom");
        mini(self, trilho.x - 40.0, Icone::Menos, Acao::Zoom(0.8), "Diminuir (Ctrl+-)");
        mini(self, trilho.x - 72.0, Icone::Inteira, Acao::Ajustar { inteira: true }, "Página inteira");

        let (v, duas) = (self.vista(), self.pref.duas);
        let q = &self.abas[i];
        let s = match q.escolhidas.len() {
            0 | 1 => format!("Página {} de {}", q.atual(&v, duas) + 1, q.tamanhos.len()),
            n => format!("{n} páginas escolhidas de {}", q.tamanhos.len()),
        };
        let lw = self.tela.largura(&s, NORMAL, 12.0) + 16.0;
        escrito(self, r(a.x + 4.0, cy - 12.0, lw, 24.0), &s, Acao::IrPara, "Ir para página (Ctrl+G)");
    }

    fn pintar_paginas(&mut self, i: usize) {
        let (m, v, duas, noturno) = (self.mesa(), self.vista(), self.pref.duas, self.pref.noturno);
        // No modo noturno, o que fica em volta das páginas escurece junto, mesmo no tema claro
        let t = if noturno { crate::tela::Tema { primaria: self.tela.tema.primaria, ..ESCURO } } else { self.tela.tema };
        let andamento = self.em_andamento();
        let (caneta, espessura, letra) = (CORES[self.cores[1]].1, self.espessura, self.letra);
        self.tela.cheio(v, t.mesa);

        self.tela.recortar(v);
        let papel = if noturno { 0x181818 } else { 0xFFFFFF };
        let a = &mut self.abas[i];
        let k = a.zoom * PONTO;
        let visiveis = a.visiveis(&v, duas);
        let atual = a.atual(&v, duas);
        let mut cortes = Vec::new();
        for (p, q) in &visiveis {
            self.tela.cheio(q.dentro(-1.0), t.linha);
            self.tela.cheio(*q, papel);
            if let Some(d) = a.folhas.get_mut(p) {
                self.tela.imagem(&mut d.imagem, *q);
            }
            if let Some((dp, area, d)) = &mut a.detalhe
                && dp == p
                && (d.escala - k * self.tela.esc).abs() < 1e-3
            {
                let (x, y) = (self.tela.p(q.x) + area[0], self.tela.p(q.y) + area[1]);
                d.imagem.draw(x, y, d.imagem.w(), d.imagem.h());
            }
            if let Some(c) = a.conteudos.get(p) {
                for f in &c.campos {
                    self.tela.veu(a.na_tela(q, r(f[0], f[1], f[2] - f[0], f[3] - f[1])), 0x2F6FE0, 26);
                }
                if let Some((sp, s)) = &a.selecao
                    && sp == p
                {
                    for f in c.texto.faixas(s.clone()) {
                        self.tela.veu(a.na_tela(q, em_volta(&f)), 0x2F6FE0, 84);
                    }
                }
            }
            if a.busca.aberta {
                for (n, x) in a.busca.acertos.iter().enumerate().filter(|(_, x)| x.pagina == *p) {
                    for f in &x.faixas {
                        let (c, alfa) = if n == a.busca.atual { (0xFF8A00, 105) } else { (0xFFC400, 95) };
                        self.tela.veu(a.na_tela(q, em_volta(f)), c, alfa);
                    }
                }
            }
            for (_, x) in a.tarjas.iter().filter(|x| x.0 == *p) {
                let x = a.na_tela(q, *x);
                self.tela.moldura(x.dentro(-3.0), 2.0, t.primaria);
                self.tela.cheio(x, 0);
            }
            if let Some((_, pontos, tarja)) = andamento.as_ref().filter(|x| x.0 == *p) {
                if *tarja && a.ferramenta == Some(Ferramenta::Cortar) {
                    let ((x0, y0), (x1, y1)) = (pontos[0], pontos[1]);
                    cortes.push((*q, a.na_tela(q, r(x0.min(x1), y0.min(y1), (x0 - x1).abs(), (y0 - y1).abs()))));
                } else if *tarja {
                    let ((x0, y0), (x1, y1)) = (pontos[0], pontos[1]);
                    let x = a.na_tela(q, r(x0.min(x1), y0.min(y1), (x0 - x1).abs(), (y0 - y1).abs()));
                    self.tela.cheio(x, 0);
                    self.tela.moldura(x.dentro(-3.0), 2.0, t.primaria);
                } else {
                    let l: Vec<_> = pontos.iter().map(|p| (q.x + p.0 * k, q.y + p.1 * k)).collect();
                    self.tela.traco(&l, espessura * k, caneta);
                }
            }
            if let Some((_, x)) = a.corte.filter(|x| x.0 == *p) {
                cortes.push((*q, a.na_tela(q, x)));
            }
            if let Some((ap, _, x)) = &a.anotacao
                && ap == p
            {
                self.tela.moldura(a.na_tela(q, *x).dentro(-4.0), 2.0, t.primaria);
            }
            let posta = a.posta.as_ref().filter(|x| x.pagina == *p).map(|x| a.na_tela(q, x.area));
            if let (Some(x), Some(s)) = (posta, &mut a.posta) {
                self.tela.imagem(&mut s.imagem, x);
                self.tela.moldura(x, 1.5, t.primaria);
                self.tela.redondo(r(x.dir() - 7.0, x.pe() - 7.0, 14.0, 14.0), 7.0, t.primaria);
            }
        }
        // O campo de escrever fica em cima do lugar tocado, no tamanho que a letra terá
        match &self.uso {
            Some(Uso::Escrever { pagina, x, y }) => {
                if let Some((q, _)) = lugar(&visiveis, a, *pagina) {
                    let o = a.na_tela(&q, r(*x, *y, 0.0, 0.0));
                    let linhas = self.campo.value().lines().count().max(1) as f32 + 1.0;
                    let w = (q.dir() - o.x).clamp(80.0, 460.0);
                    let c = r(o.x, o.y, w, linhas * letra * k * 1.3 + 8.0);
                    self.tela.moldura(c.dentro(-2.0), 1.5, t.primaria);
                    self.campo_em = Some((c, letra * k));
                }
            }
            Some(Uso::Preencher { pagina, x, y, varias }) => {
                if let Some((q, c)) = lugar(&visiveis, a, *pagina) {
                    let f = c.and_then(|c| c.campos.iter().find(|f| *x >= f[0] && *x <= f[2] && *y >= f[1] && *y <= f[3]));
                    let f = f.map_or(r(*x, *y, 180.0, 20.0), |f| r(f[0], f[1], f[2] - f[0], f[3] - f[1]));
                    let o = a.na_tela(&q, f);
                    self.campo_em = Some((o, if *varias { 12.0 * k } else { (o.h * 0.62).clamp(9.0, 40.0) }));
                }
            }
            _ => {}
        }
        for (q, c) in cortes {
            self.pintar_corte(&q, c);
        }
        if self.abas[i].ferramenta == Some(Ferramenta::Numerar) {
            for (p, q) in &visiveis {
                self.pintar_numero(i, *p, q);
            }
        }
        draw::pop_clip();

        if let Some(b) = self.barra_de_rolagem() {
            // Fina, até o mouse chegar perto
            let perto = self.mouse.0 > v.dir() - 16.0 && v.tem(self.mouse.0, self.mouse.1);
            let b = if perto { b } else { r(b.x + 4.0, b.y, 3.0, b.h) };
            self.tela.redondo(b, b.w / 2.0, if t.escuro { 0x9A9A9A } else { 0x858585 });
        }
        if self.largura_painel() > 0.0 {
            let p = r(m.x, m.y, v.x - m.x, m.h);
            self.tela.recortar(p);
            self.pintar_painel(i, p, atual);
            draw::pop_clip();
            self.tela.cheio(r(p.dir() - 1.0, p.y, 1.0, p.h), self.tela.tema.linha);
        }
    }

    fn pintar_painel(&mut self, i: usize, m: R, atual: usize) {
        let t = self.tela.tema;
        if self.pref.painel == 'm' {
            let pdf = self.abas[i].pdf;
            let recortadas = self.recortadas(self.abas[i].id, self.abas[i].situacao.versao).to_vec();
            for p in self.abas[i].minis_visiveis(&m) {
                let a = &mut self.abas[i];
                // O fundo mostra em que páginas os comandos vão mexer
                let escolhida = if a.escolhidas.is_empty() { p == atual } else { a.escolhidas.contains(&p) };
                let (y, h) = a.mini(p);
                let q = r(m.x + (m.w - LARGURA_MINI) / 2.0, m.y + y - a.rolagem_painel, LARGURA_MINI, h);
                let sim = p == atual || escolhida;
                if escolhida && pdf {
                    self.tela.redondo(em_volta_da_mini(&q), RAIO, mistura(t.primaria, t.camada, 0.22));
                }
                self.tela.redondo(q.dentro(if sim { -2.0 } else { -1.0 }), 3.0, if sim { t.primaria } else { t.borda });
                self.tela.cheio(q, if self.pref.noturno { 0x181818 } else { 0xFFFFFF });
                if let Some(d) = a.minis.get_mut(&p) {
                    self.tela.imagem(&mut d.imagem, q);
                }
                if recortadas.contains(&p) {
                    self.tela.veu(q, t.camada, 150);
                }
                let (f, c) = if sim { (FORTE, t.texto) } else { (NORMAL, t.apagado) };
                self.tela.escrever(&(p + 1).to_string(), q.cx(), q.pe() + 14.0, f, 12.0, c, Lado::Centro);
                self.area(cortado(if pdf { em_volta_da_mini(&q) } else { q }, &m), if pdf { Acao::Folha(Folha::Escolher(p)) } else { Acao::Pagina(p) }, "");
            }
            return;
        }
        let itens: Vec<_> = self.abas[i].sumario.iter().map(|s| (s.titulo.clone(), s.pagina, s.nivel)).collect();
        // O último item que começa antes da página atual é onde a leitura está
        let onde = itens.iter().rposition(|s| s.1.is_some_and(|p| p <= atual));
        for (n, (titulo, pagina, nivel)) in itens.into_iter().enumerate() {
            let a = r(m.x + 4.0, m.y + 8.0 + n as f32 * 32.0 - self.abas[i].rolagem_painel, m.w - 9.0, 30.0);
            if !a.cruza(&m) {
                continue;
            }
            if self.passa(&a) || onde == Some(n) {
                self.tela.redondo(a, RAIO, t.alto);
            }
            if onde == Some(n) {
                self.tela.redondo(r(a.x, a.cy() - 8.0, 3.0, 16.0), 1.5, t.primaria);
            }
            let dx = 12.0 + nivel.min(6) as f32 * 14.0;
            let s = self.tela.cabe(&titulo, NORMAL, 14.0, a.w - dx - 8.0);
            self.tela.escrever(&s, a.x + dx, a.cy(), NORMAL, 14.0, t.texto, Lado::Esquerda);
            if let Some(p) = pagina {
                self.area(cortado(a, &m), Acao::Pagina(p), "");
            }
        }
    }

    fn pintar_busca(&mut self, i: usize, m: R) {
        let t = self.tela.tema;
        let w = 440f32.min(m.w - 32.0);
        let a = r(m.dir() - w - 20.0, m.y + 8.0, w, 48.0);
        self.tela.contornado(a, RAIO_GRANDE, t.menu, t.borda, 1.0);
        self.area(a, Acao::Nada, "");
        let b = &self.abas[i].busca;
        let conta = if b.texto.trim().is_empty() {
            String::new()
        } else if self.abas[i].fase == Fase::Texto {
            if b.atual == 0 { "Nada".into() } else { String::new() }
        } else if !b.acertos.is_empty() {
            format!("{} de {}{}", b.atual + 1, b.acertos.len(), if b.andando { "…" } else { "" })
        } else if b.andando {
            "Pesquisando…".into()
        } else {
            "Nada".into()
        };
        let texto = b.texto.clone();
        self.caixa(r(a.x + 8.0, a.y + 8.0, a.w - 16.0 - 108.0 - 88.0, 32.0), Uso::Busca, &texto, "Pesquisar no documento", false, true);
        self.tela.escrever(&conta, a.dir() - 120.0, a.cy(), NORMAL, 12.0, t.apagado, Lado::Direita);
        let mut x = a.dir() - 112.0;
        for (ic, acao, d) in [
            (Icone::Cima, Acao::Proximo(-1), "Anterior (Shift+Enter)"),
            (Icone::Baixo, Acao::Proximo(1), "Próximo (Enter)"),
            (Icone::Fechar, Acao::FecharBusca, "Fechar a pesquisa (Esc)"),
        ] {
            x += self.botao(x, a.y + 8.0, 32.0, "", Some(ic), Estilo::Simples, acao, d) + 4.0;
        }
    }

    /// O botão que aparece junto de uma anotação tocada.
    fn pintar_flutuantes(&mut self) {
        let Some(i) = self.indice().filter(|i| self.abas[*i].fase == Fase::Pronta) else { return };
        // Com uma pergunta aberta, ele não recebe cliques
        if self.coberto() {
            return;
        }
        let (v, duas) = (self.vista(), self.pref.duas);
        let a = &self.abas[i];
        if let Some((p, _, x)) = a.anotacao
            && let Some((_, q)) = a.visiveis(&v, duas).into_iter().find(|q| q.0 == p)
        {
            let x = a.na_tela(&q, x);
            let w = self.largura_botao("Excluir", true) + 8.0;
            let y = if x.y - 50.0 > v.y { x.y - 50.0 } else { (x.pe() + 10.0).min(v.pe() - 50.0) };
            let b = r((x.cx() - w / 2.0).clamp(v.x + 8.0, v.dir() - w - 8.0), y, w, 40.0);
            self.solta(b, RAIO_GRANDE);
            self.area(b, Acao::Nada, "");
            self.botao(b.x + 4.0, b.y + 4.0, 32.0, "Excluir", Some(Icone::Lixo), Estilo::Simples, Acao::ApagarAnotacao, "Delete");
        }
    }

    // ---------- Por cima ----------

    fn pintar_lista(&mut self) {
        let t = self.tela.tema;
        let (jw, jh) = self.tamanho();
        let Some((itens, lx, ly, direita)) = self.lista.as_ref().map(|l| (l.itens.clone(), l.x, l.y, l.direita)) else { return };
        let partes = |s: &str| s.split_once('\t').map_or((s.to_string(), String::new()), |(a, b)| (a.into(), b.into()));
        let com_icone = itens.iter().any(|i| i.1 || icone_do_item(&i.2).is_some());
        let recuo = if com_icone { 38.0 } else { 10.0 };
        let mais_largo = itens.iter().map(|i| partes(&i.0)).map(|(s, k)| {
            self.tela.largura(&s, NORMAL, 14.0) + if k.is_empty() { 0.0 } else { self.tela.largura(&k, NORMAL, 12.0) + 32.0 }
        });
        let w = (mais_largo.fold(0.0, f32::max) + recuo + 24.0).clamp(180.0, 420.0);
        let alto = |s: &str| if s.is_empty() { 9.0 } else { 32.0 };
        let total: f32 = itens.iter().map(|i| alto(&i.0)).sum();
        let h = (total + 10.0).min(jh - BARRA - 12.0);
        let x = if direita { lx - w } else { lx };
        let a = r(x.min(jw - w - 8.0).max(4.0), ly.min(jh - h - 8.0).max(BARRA + 4.0), w, h);
        let mut y = a.y + 5.0;
        if let Some(l) = &mut self.lista {
            l.rolagem = l.rolagem.clamp(0.0, total + 10.0 - h);
            y -= l.rolagem;
        }
        self.solta(a, RAIO_GRANDE);
        self.area(a, Acao::Nada, "");
        self.tela.recortar(a.dentro(1.0));
        for (s, marcado, acao) in itens {
            let h = alto(&s);
            if s.is_empty() {
                self.tela.linha(a.x + 1.0, y + 4.0, a.w - 2.0);
            } else {
                let b = r(a.x + 5.0, y, a.w - 10.0, h);
                if b.cruza(&a) {
                    if self.passa(&b) {
                        self.tela.redondo(b, RAIO, t.alto);
                    }
                    let (texto, atalho) = partes(&s);
                    let la = self.tela.largura(&atalho, NORMAL, 12.0);
                    let texto = self.tela.cabe(&texto, NORMAL, 14.0, b.w - recuo - 10.0 - la);
                    self.tela.escrever(&texto, b.x + recuo, b.cy(), NORMAL, 14.0, t.texto, Lado::Esquerda);
                    self.tela.escrever(&atalho, b.dir() - 10.0, b.cy(), NORMAL, 12.0, t.apagado, Lado::Direita);
                    if let Some(i) = if marcado { Some(Icone::Certo) } else { icone_do_item(&acao) } {
                        self.tela.icone(i, b.x + 18.0, b.cy(), 16.0, t.texto);
                    }
                    self.area(cortado(b, &a), acao, "");
                }
            }
            y += h;
        }
        draw::pop_clip();
    }

    /// Escurece a janela e desenha uma pergunta, com a faixa dos botões no pé.
    fn folha_da_pergunta(&mut self, w: f32, h: f32, pe: f32, titulo: &str) -> R {
        let t = self.tela.tema;
        let (jw, jh) = self.tamanho();
        self.tela.veu(r(0.0, 0.0, jw, jh), 0, 77);
        let a = r((jw - w) / 2.0, ((jh - h) / 2.0).max(BARRA + 2.0), w, h);
        self.flutuam.push(a);
        self.tela.contornado(a, RAIO_GRANDE, t.fundo, t.borda_baixo, 1.0);
        let c = r(a.x + 1.0, a.y + 1.0, w - 2.0, h - pe - 1.0);
        self.tela.redondo(c, RAIO_GRANDE - 1.0, t.cartao);
        self.tela.cheio(r(c.x, c.pe() - 10.0, c.w, 10.0), t.cartao);
        self.tela.linha(c.x, c.pe(), c.w);
        self.area(a, Acao::Nada, "");
        self.tela.escrever(titulo, a.x + 24.0, a.y + 38.0, FORTE, 20.0, t.texto, Lado::Esquerda);
        a
    }

    fn pintar_dialogo(&mut self) {
        let t = self.tela.tema;
        let Some(d) = &self.dialogo else { return };
        let (titulo, texto, botoes, campo) = (d.titulo.clone(), d.texto.clone(), d.botoes.clone(), d.campo.clone());
        let w = 448f32.min(self.tamanho().0 - 32.0);
        let ht = self.tela.paragrafo(&texto, 0.0, 0.0, w - 48.0, NORMAL, 14.0, t.texto, false);
        let h = 64.0 + ht + if campo.is_some() { 44.0 } else { 0.0 } + 24.0 + 80.0;
        let a = self.folha_da_pergunta(w, h, 80.0, &titulo);
        self.tela.paragrafo(&texto, a.x + 24.0, a.y + 64.0, w - 48.0, NORMAL, 14.0, t.texto, true);
        if let Some(u) = campo {
            self.caixa(r(a.x + 24.0, a.pe() - 136.0, w - 48.0, 32.0), u, "", "", false, false);
        }
        // Todos com a mesma largura, e o principal primeiro. Um botão sozinho fica na metade da direita.
        let n = botoes.len().max(2) as f32;
        let lw = (w - 48.0 - 8.0 * (n - 1.0)) / n;
        let mut x = if botoes.len() == 1 { a.x + 32.0 + lw } else { a.x + 24.0 };
        for (i, (s, acao)) in botoes.into_iter().rev().enumerate() {
            self.botao_em(r(x, a.pe() - 56.0, lw, 32.0), &s, None, if i == 0 { Estilo::Primario } else { Estilo::Comum }, acao, "");
            x += lw + 8.0;
        }
    }

    fn pintar_assinatura(&mut self) {
        let t = self.tela.tema;
        let (tem, desenhou) = self.assina.as_ref().map_or((false, false), |a| (a.guardada.is_some(), !a.tracos.is_empty()));
        let (w, h) = (PAPEL.0 + 48.0, 64.0 + PAPEL.1 + 88.0 + if tem { 80.0 } else { 0.0 });
        let a = self.folha_da_pergunta(w, h, 72.0, "Assinar");
        let mut y = a.y + 64.0;
        if tem {
            let q = r(a.x + 24.0, y, 180.0, 68.0);
            self.tela.contornado(q, RAIO, 0xFFFFFF, t.borda, 1.0);
            if let Some(i) = self.assina.as_mut().and_then(|a| a.guardada.as_mut()) {
                let k = ((q.w - 20.0) / i.data_w() as f32).min((q.h - 14.0) / i.data_h() as f32);
                let (iw, ih) = (i.data_w() as f32 * k, i.data_h() as f32 * k);
                self.tela.imagem(i, r(q.cx() - iw / 2.0, q.cy() - ih / 2.0, iw, ih));
            }
            let k = self.botao(q.dir() + 12.0, q.cy() - 16.0, 32.0, "Usar esta", None, Estilo::Comum, Acao::AssinaturaGuardada, "");
            self.botao(q.dir() + 20.0 + k, q.cy() - 16.0, 32.0, "Esquecer", None, Estilo::Simples, Acao::AssinaturaEsquecer, "");
            y += 80.0;
        }
        let p = r(a.x + 24.0, y, PAPEL.0, PAPEL.1);
        self.tela.contornado(p, RAIO, 0xFFFFFF, t.borda, 1.0);
        self.area(p, Acao::Nada, "papel");
        if !desenhou {
            self.tela.escrever("Desenhe a assinatura aqui", p.cx(), p.cy(), NORMAL, 14.0, 0x5C5C5C, Lado::Centro);
        }
        for l in self.assina.iter().flat_map(|a| &a.tracos) {
            let l: Vec<_> = l.iter().map(|q| (p.x + q.0, p.y + q.1)).collect();
            self.tela.traco(&l, 2.7, 0x1B1D22);
        }
        let y = a.pe() - 52.0;
        let k = self.botao(a.x + 24.0, y, 32.0, "Usar imagem…", Some(Icone::Imagem), Estilo::Comum, Acao::AssinaturaImagem, "");
        if desenhou {
            self.botao(a.x + 32.0 + k, y, 32.0, "Limpar", None, Estilo::Comum, Acao::AssinaturaLimpar, "");
        }
        let e = if desenhou { Estilo::Primario } else { Estilo::Desligado };
        self.botao_em(r(a.dir() - 24.0 - 208.0, y, 100.0, 32.0), "Usar", None, e, Acao::AssinaturaDesenhada, "");
        self.botao_em(r(a.dir() - 24.0 - 100.0, y, 100.0, 32.0), "Cancelar", None, Estilo::Comum, Acao::Voltar, "");
    }
}

pub fn nome_do_tema(e: Escolha) -> &'static str {
    match e {
        Escolha::Claro => "Claro",
        Escolha::Escuro => "Escuro",
        Escolha::Windows => "Usar o do Windows",
    }
}

/// Nos botões altos da barra de comandos o ícone é maior.
fn lado_do_icone(h: f32) -> f32 {
    if h > 34.0 { 20.0 } else { 16.0 }
}

/// Onde a página está na tela, com o que se sabe dela.
fn lugar<'a>(visiveis: &[(usize, R)], a: &'a Aba, p: usize) -> Option<(R, Option<&'a crate::motor::Conteudo>)> {
    visiveis.iter().find(|q| q.0 == p).map(|q| (q.1, a.conteudos.get(&p)))
}

/// Só a parte da área que aparece.
fn cortado(a: R, m: &R) -> R {
    let (x, y) = (a.x.max(m.x), a.y.max(m.y));
    r(x, y, a.dir().min(m.dir()) - x, a.pe().min(m.pe()) - y)
}

impl Tela {
    /// Contorno redondo por fora de um botão, para foco e destaque.
    pub fn moldura_redonda(&self, a: R, raio: f32, c: Cor, grossura: f32) {
        let (x, y, w, h) = self.px(a);
        let q = self.p(raio).min(w / 2).min(h / 2).max(1);
        draw::set_draw_color(crate::tela::cor(c));
        draw::set_line_style(draw::LineStyle::Solid, self.p(grossura).max(1));
        for (cx, cy, de) in [(x + w - 2 * q, y, 0.0), (x, y, 90.0), (x, y + h - 2 * q, 180.0), (x + w - 2 * q, y + h - 2 * q, 270.0)] {
            draw::draw_arc(cx, cy, 2 * q, 2 * q, de, de + 90.0);
        }
        draw::draw_line(x + q, y, x + w - q, y);
        draw::draw_line(x + q, y + h, x + w - q, y + h);
        draw::draw_line(x, y + q, x, y + h - q);
        draw::draw_line(x + w, y + q, x + w, y + h - q);
        draw::set_line_style(draw::LineStyle::Solid, 0);
    }
}
