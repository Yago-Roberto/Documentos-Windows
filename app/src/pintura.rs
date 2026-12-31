// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O desenho das telas. Cada coisa clicável anota a sua área e a sua ação.

use chrono::{DateTime, Local, TimeZone};
use fltk::draw;
use fltk::prelude::*;
use nucleo::arquivo::{nome, tamanho_legivel};
use nucleo::conv::formatos::extensao;

use crate::aba::{Aba, Fase, Ferramenta, LARGURA_MINI, PONTO};
use crate::bancada::Qual;
use crate::icones::Icone;
use crate::janela::{Acao, App, Area, CORES, FERRAMENTAS, Lugar, PAPEL, Uso};
use crate::tela::{ESCURO, Cor, FORTE, LEVE, Lado, NORMAL, R, Tela, r};

pub const REPOSITORIO: &str = "https://github.com/Yago-Roberto/Documentos-Windows";

#[derive(Clone, Copy, PartialEq)]
pub enum Estilo {
    Simples,
    Escolhido,
    Primario,
    Desligado,
}

pub fn cor_do_tipo(e: &str) -> Cor {
    match e {
        "pdf" => 0x8A5F78,
        "epub" | "mobi" | "fb2" => 0x5B6F9C,
        "csv" | "tsv" => 0x4E7568,
        "xps" | "oxps" | "cbz" | "cbt" => 0x7A6A4C,
        "heic" | "heif" | "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "avif" | "svg" => 0x80604F,
        _ => 0x666C80,
    }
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

    /// Botão arredondado; devolve a largura. Sem texto, é só o ícone.
    #[allow(clippy::too_many_arguments)]
    pub fn botao(&mut self, x: f32, y: f32, h: f32, texto: &str, icone: Option<Icone>, e: Estilo, acao: Acao, dica: &'static str) -> f32 {
        let t = self.tela.tema;
        let f = if e == Estilo::Primario { FORTE } else { NORMAL };
        let letra = if texto.is_empty() { 0.0 } else { self.tela.largura(texto, f, 14.0) };
        let w = match (icone, texto.is_empty()) {
            (Some(_), true) => h,
            (Some(_), false) => letra + 52.0,
            _ => letra + 36.0,
        };
        let a = r(x, y, w, h);
        let passa = e != Estilo::Desligado && self.passa(&a);
        let (fundo, c) = match e {
            Estilo::Simples => (passa.then_some(t.alto), t.texto),
            Estilo::Escolhido => (Some(t.texto), if t.escuro { 0 } else { 0xFFFFFF }),
            Estilo::Primario => (Some(t.primaria), t.na_primaria),
            Estilo::Desligado => (None, if t.escuro { 0x5C5C5C } else { 0xABABAB }),
        };
        if let Some(c) = fundo {
            self.tela.redondo(a, h / 2.0, c);
        }
        if e == Estilo::Primario && passa {
            self.tela.moldura_redonda(a.dentro(-3.0), h / 2.0 + 3.0, t.primaria, 1.5);
        }
        let mut tx = x + 18.0;
        if let Some(i) = icone {
            self.tela.icone_de(i, if texto.is_empty() { a.cx() } else { x + 23.0 }, a.cy(), 18.0, c, acao == Acao::Refazer);
            tx = x + 38.0;
        }
        self.tela.escrever(texto, tx, a.cy(), f, 14.0, c, Lado::Esquerda);
        if e != Estilo::Desligado {
            self.area(a, acao, dica);
        }
        w
    }

    pub fn largura_botao(&self, texto: &str, icone: bool, forte: bool) -> f32 {
        self.tela.largura(texto, if forte { FORTE } else { NORMAL }, 14.0) + if icone { 52.0 } else { 36.0 }
    }

    /// Tudo que fica embaixo dos campos do FLTK.
    pub fn pintar(&mut self) {
        self.areas.clear();
        self.em_cima = false;
        (self.campo_em, self.texto_em) = (None, None);
        let (w, h) = self.tamanho();
        self.tela.cheio(r(0.0, 0.0, w + 1.0, h + 1.0), self.tela.tema.fundo);
        match self.lugar {
            Lugar::Recentes => self.pintar_recentes(),
            Lugar::Sobre => self.pintar_sobre(),
            Lugar::Ferramentas => self.pintar_ferramentas(),
            Lugar::Bancada(q) => self.pintar_bancada(q),
            Lugar::Documento(_) => self.pintar_documento(),
        }
        self.pintar_menu(h);
        self.pintar_abas(w);
        self.base = self.areas.len();
    }

    /// O que fica por cima de tudo: listas, perguntas e avisos.
    pub fn pintar_por_cima(&mut self) {
        self.areas.truncate(self.base);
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
        if let Some((m, _)) = self.aviso.clone() {
            // Nas ferramentas, o aviso não pode cobrir o botão principal
            let w = if let Lugar::Bancada(_) = self.lugar { self.coluna_das_opcoes().0 + 40.0 } else { w };
            let m = self.tela.cabe(&m, NORMAL, 14.0, w - 120.0);
            let lw = self.tela.largura(&m, NORMAL, 14.0) + 44.0;
            let t = self.tela.tema;
            let a = r((w - lw) / 2.0, h - 76.0, lw, 44.0);
            self.tela.redondo(a, 22.0, if t.escuro { 0xE6E6E6 } else { 0x262628 });
            self.tela.escrever(&m, a.cx(), a.cy(), NORMAL, 14.0, if t.escuro { 0 } else { 0xFFFFFF }, Lado::Centro);
        }
        if let Some(a) = self.foco.and_then(|f| self.vivas().iter().filter(|a| a.acao != Acao::Nada).nth(f)).map(|a| a.r) {
            let c = self.tela.tema.primaria;
            self.tela.moldura_redonda(a.dentro(-2.0), (a.h / 2.0 + 2.0).min(24.0), c, 2.0);
        }
        if let Some((d, a)) = self.dica() {
            let lw = self.tela.largura(d, NORMAL, 12.0) + 20.0;
            let b = r((a.cx() - lw / 2.0).clamp(4.0, w - lw - 4.0), if a.pe() + 34.0 > h { a.y - 32.0 } else { a.pe() + 6.0 }, lw, 26.0);
            self.tela.redondo(b, 8.0, if self.tela.tema.escuro { 0xE6E6E6 } else { 0x262628 });
            self.tela.escrever(d, b.cx(), b.cy(), NORMAL, 12.0, if self.tela.tema.escuro { 0 } else { 0xFFFFFF }, Lado::Centro);
        }
        self.em_cima = false;
    }

    fn pintar_menu(&mut self, h: f32) {
        let w = self.largura_menu() - 16.0;
        // As listas roladas não podem aparecer atrás do menu
        self.tela.cheio(r(0.0, 0.0, w + 16.0, h), self.tela.tema.fundo);
        for (y, i, t, l) in [
            (8.0, Icone::Relogio, "Recentes", Lugar::Recentes),
            (56.0, Icone::Ferramentas, "Ferramentas", Lugar::Ferramentas),
            (104.0, Icone::Converter, "Conversor", Lugar::Bancada(Qual::Converter)),
            (h - 56.0, Icone::Info, "Sobre", Lugar::Sobre),
        ] {
            let a = r(8.0, y, w, 44.0);
            let ativo = self.lugar == l || matches!((self.lugar, l), (Lugar::Bancada(q), Lugar::Ferramentas) if q != Qual::Converter);
            let t0 = self.tela.tema;
            if ativo || self.passa(&a) {
                self.tela.redondo(a, 22.0, t0.alto);
            }
            let curto = w < 60.0;
            self.tela.icone(i, if curto { a.cx() } else { 35.0 }, a.cy(), 20.0, t0.texto);
            if !curto {
                self.tela.escrever(t, 60.0, a.cy(), if ativo { FORTE } else { NORMAL }, 15.0, t0.texto, Lado::Esquerda);
            }
            self.area(a, Acao::Ir(l), if curto { t } else { "" });
        }
    }

    fn pintar_abas(&mut self, w: f32) {
        let t = self.tela.tema;
        let x0 = self.largura_menu();
        self.tela.cheio(r(x0, 0.0, w - x0, 42.0), t.fundo);
        let nomes: Vec<(u64, String, bool)> = self.abas.iter().map(|a| (a.id, a.nome(), a.situacao.alterado)).collect();
        let cada = ((w - x0 - 60.0) / nomes.len().max(1) as f32).clamp(56.0, 240.0);
        let mut x = x0;
        for (id, n, mudado) in nomes {
            let ativa = self.lugar == Lugar::Documento(id);
            let f = if ativa { FORTE } else { NORMAL };
            let n = if mudado { format!("• {n}") } else { n };
            let n = self.tela.cabe(&n, f, 13.0, cada - 52.0);
            let a = r(x, 4.0, self.tela.largura(&n, f, 13.0) + 52.0, 36.0);
            if ativa || self.passa(&a) {
                self.tela.redondo(a, 12.0, if ativa { t.cartao } else { t.alto });
            }
            self.tela.escrever(&n, a.x + 16.0, a.cy(), f, 13.0, if ativa { t.texto } else { t.apagado }, Lado::Esquerda);
            self.area(a, Acao::Ir(Lugar::Documento(id)), "");
            let b = r(a.dir() - 30.0, a.y + 6.0, 24.0, 24.0);
            if self.passa(&b) {
                self.tela.redondo(b, 12.0, t.linha);
            }
            self.tela.icone(Icone::Fechar, b.cx(), b.cy(), 14.0, if ativa { t.texto } else { t.apagado });
            self.area(b, Acao::FecharAba(id), "Fechar (Ctrl+W)");
            x = a.dir() + 4.0;
        }
        self.botao(x + 2.0, 4.0, 36.0, "", Some(Icone::Abrir), Estilo::Simples, Acao::Escolher, "Abrir arquivo (Ctrl+O)");
    }

    // ---------- Recentes ----------

    fn pintar_recentes(&mut self) {
        let t = self.tela.tema;
        let (w, h) = self.tamanho();
        let (x, dir) = (228.0, w - 52.0);
        let largura = dir - x;
        let mut y = 64.0 - self.rolagem;

        let total = self.recentes.len();
        self.tela.escrever("Recentes", x - 2.0, y + 26.0, LEVE, 44.0, t.texto, Lado::Esquerda);
        let sub = match total {
            0 => "Os arquivos que você abrir aparecem aqui".to_string(),
            1 => "1 arquivo recente".into(),
            n => format!("{n} arquivos recentes"),
        };
        self.tela.escrever(&sub, x, y + 66.0, NORMAL, 15.0, t.apagado, Lado::Esquerda);
        let lb = self.largura_botao("Abrir arquivo", true, true);
        self.botao(dir - lb, y + 31.0, 44.0, "Abrir arquivo", Some(Icone::Pasta), Estilo::Primario, Acao::Escolher, "");
        if total > 0 {
            let lc = 280f32.min(dir - lb - 16.0 - x - 210.0);
            if lc > 90.0 {
                let a = r(dir - lb - 16.0 - lc, y + 31.0, lc, 44.0);
                self.tela.contornado(a, 22.0, t.cartao, t.linha, 1.0);
                self.tela.icone(Icone::Buscar, a.x + 26.0, a.cy(), 18.0, t.apagado);
                let c = r(a.x + 44.0, a.y + 8.0, a.w - 62.0, 28.0);
                self.area(a, Acao::Digitar(Uso::Recentes), "");
                if self.uso == Some(Uso::Recentes) {
                    self.campo_em = Some((c, 14.0));
                } else {
                    let (s, k) = if self.procurado.is_empty() { ("Pesquisar nos recentes", t.apagado) } else { (self.procurado.as_str(), t.texto) };
                    let s = self.tela.cabe(s, NORMAL, 14.0, c.w);
                    self.tela.escrever(&s, c.x + 3.0, a.cy(), NORMAL, 14.0, k, Lado::Esquerda);
                }
            }
        }
        y += 99.0;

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
            let mut cx = x;
            let nomes: Vec<Option<String>> = std::iter::once(None).chain(tipos.into_iter().map(|t| Some(t.1))).collect();
            for f in nomes {
                let s = f.as_ref().map_or("Tudo".to_string(), |e| format!(".{e}"));
                let lw = self.tela.largura(&s, NORMAL, 13.0) + 32.0;
                if cx + lw > dir {
                    cx = x;
                    y += 44.0;
                }
                let a = r(cx, y, lw, 36.0);
                let sim = self.filtro == f;
                self.tela.redondo(a, 18.0, if sim { t.texto } else if self.passa(&a) { t.linha } else { t.alto });
                let c = if !sim { t.texto } else if t.escuro { 0 } else { 0xFFFFFF };
                self.tela.escrever(&s, a.cx(), a.cy(), NORMAL, 13.0, c, Lado::Centro);
                self.area(a, Acao::Filtro(f), "");
                cx += lw + 8.0;
            }
            y += 52.0;
        }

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
        let mut grupo = "";
        for (k, i) in l.iter().enumerate() {
            let (g, hora) = dia(i.quando);
            if g != grupo {
                if k > 0 {
                    y += 12.0;
                }
                self.tela.escrever(g, x, y + 14.0, FORTE, 14.0, t.texto, Lado::Esquerda);
                y += 32.0;
                grupo = g;
            }
            let a = r(x, y, largura, 61.0);
            y += 61.0;
            if a.pe() < 42.0 || a.y > h {
                continue;
            }
            if self.passa(&a) {
                self.tela.redondo(r(a.x - 12.0, a.y, a.w + 24.0, a.h), 16.0, t.alto);
            }
            let n = nome(&i.caminho);
            let e = extensao(&n);
            let b = r(x, a.y + 9.0, 34.0, 42.0);
            self.tela.redondo(b, 9.0, cor_do_tipo(&e));
            let rotulo: String = e.to_uppercase().chars().take(4).collect();
            self.tela.escrever(&rotulo, b.cx(), b.cy(), FORTE, 10.0, 0xFFFFFF, Lado::Centro);
            let s = self.tela.cabe(&n, NORMAL, 15.0, largura * 0.46 - 64.0);
            self.tela.escrever(&s, x + 48.0, a.cy(), NORMAL, 15.0, t.texto, Lado::Esquerda);
            let s = self.tela.cabe(&pasta(&i.caminho), NORMAL, 13.0, largura * 0.28 - 12.0);
            self.tela.escrever(&s, x + largura * 0.46, a.cy(), NORMAL, 13.0, t.apagado, Lado::Esquerda);
            self.tela.escrever(&hora, x + largura * 0.74, a.cy(), NORMAL, 13.0, t.apagado, Lado::Esquerda);
            if let Some(b) = self.tamanhos.get(&i.caminho) {
                self.tela.escrever(&tamanho_legivel(*b), dir, a.cy(), NORMAL, 13.0, t.apagado, Lado::Direita);
            }
            if l.get(k + 1).is_some_and(|p| dia(p.quando).0 == g) {
                self.tela.linha(x, a.pe(), largura);
            }
            self.area(a, Acao::Abrir(i.caminho.clone()), "");
        }
        if total == 0 {
            y += 40.0;
            self.tela.escrever("Solte um arquivo aqui ou use Abrir arquivo.", x, y, NORMAL, 15.0, t.texto, Lado::Esquerda);
            self.tela.escrever("PDF, EPUB, XPS, Markdown, CSV, texto, imagens e mais.", x, y + 26.0, NORMAL, 14.0, t.apagado, Lado::Esquerda);
        } else if l.is_empty() {
            self.tela.escrever("Nenhum recente com esse nome.", x, y + 20.0, NORMAL, 15.0, t.texto, Lado::Esquerda);
        }
        self.altura = y + self.rolagem + 40.0;
    }

    fn pintar_sobre(&mut self) {
        let t = self.tela.tema;
        let (w, _) = self.tamanho();
        let (x, largura) = (228.0, (w - 280.0).min(640.0));
        let mut y = 64.0 - self.rolagem;
        self.tela.escrever("Sobre", x - 2.0, y + 26.0, LEVE, 44.0, t.texto, Lado::Esquerda);
        self.tela.escrever(concat!("Documentos para Windows ", env!("CARGO_PKG_VERSION")), x, y + 66.0, NORMAL, 15.0, t.apagado, Lado::Esquerda);
        y += 104.0;
        for s in [
            "Lê e edita PDF e abre os arquivos que o Office e o AutoCAD não abrem. Funciona sem internet: nenhum arquivo sai do seu computador.",
            "Copyright (C) 2026 Yago Roberto Reis Costa. Programa livre sob a licença GNU GPL versão 3 ou posterior, sem nenhuma garantia. \
             Usa o MuPDF, da Artifex, e o decodificador heic, os dois sob a licença AGPL versão 3, e o FLTK.",
        ] {
            y += self.tela.paragrafo(s, x, y, largura, NORMAL, 15.0, t.texto, true) + 14.0;
        }
        let k = self.botao(x, y + 10.0, 40.0, "Código-fonte e licença", None, Estilo::Primario, Acao::Site(REPOSITORIO), "");
        if !self.recentes.is_empty() {
            self.botao(x + k + 8.0, y + 10.0, 40.0, "Limpar recentes", None, Estilo::Simples, Acao::LimparRecentes, "");
        }
        y += 66.0;
        if crate::janela::licencas().is_some() {
            self.botao(x - 18.0, y, 40.0, "Licenças dos componentes", None, Estilo::Simples, Acao::Licencas, "");
            y += 44.0;
        }
        if let Some((esta, daqui)) = crate::win::no_abrir_com() {
            y += 18.0;
            self.tela.escrever("Abrir com", x, y + 8.0, FORTE, 15.0, t.texto, Lado::Esquerda);
            let s = match (esta, daqui) {
                (false, _) => "Acrescenta o Documentos à lista do \"Abrir com\" do Windows. Os programas padrão não mudam.",
                (true, true) => "O Documentos está na lista do \"Abrir com\".",
                _ => "O \"Abrir com\" aponta para outra pasta. Acrescente de novo para usar esta cópia.",
            };
            y += 24.0;
            y += self.tela.paragrafo(s, x, y, largura, NORMAL, 14.0, t.apagado, true) + 10.0;
            let k = if daqui { 0.0 } else { self.botao(x, y, 40.0, "Acrescentar", None, Estilo::Primario, Acao::AbrirCom(true), "") + 8.0 };
            if esta {
                self.botao(x + k, y, 40.0, "Tirar", None, Estilo::Simples, Acao::AbrirCom(false), "");
            }
        }
        self.altura = y + self.rolagem + 80.0;
    }

    // ---------- Documento ----------

    fn pintar_documento(&mut self) {
        let Some(i) = self.indice() else { return };
        let (fase, pdf) = (self.abas[i].fase.clone(), self.abas[i].pdf);
        let t = self.tela.tema;
        let m = self.mesa();
        if matches!(fase, Fase::Pronta | Fase::Texto) {
            self.pintar_barra(i, &fase, pdf);
        }
        match fase {
            Fase::Pronta => self.pintar_paginas(i),
            Fase::Texto => {
                self.tela.redondo(m, 26.0, t.cartao);
                let alto = if self.abas[i].busca.aberta { 60.0 } else { 14.0 };
                self.texto_em = Some(r(m.x + 14.0, m.y + alto, m.w - 28.0, m.h - alto - 14.0));
            }
            _ => {
                let m = r(m.x, 44.0, m.w, m.pe() - 44.0);
                self.tela.redondo(m, 26.0, t.mesa);
                self.pintar_situacao(i, &fase, m);
            }
        }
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
            Fase::Abrindo => return self.tela.escrever("Abrindo…", m.cx(), m.cy(), NORMAL, 15.0, t.apagado, Lado::Centro),
            Fase::Senha { errada: false } => ("Este arquivo tem senha", format!("Digite a senha de {n}.")),
            Fase::Senha { errada: true } => ("A senha não serviu", "Confira maiúsculas e minúsculas e digite de novo.".into()),
            Fase::Externo => ("Este arquivo é de outro programa", format!("{n} abre melhor no programa dele, como o Office ou o AutoCAD.")),
            Fase::Erro(e) => ("Não foi possível abrir", e.clone()),
            _ => return,
        };
        let w = 440f32.min(m.w - 32.0);
        let ht = self.tela.paragrafo(&texto, 0.0, 0.0, w - 56.0, NORMAL, 14.0, t.apagado, false);
        let senha = matches!(fase, Fase::Senha { .. });
        let h = 62.0 + ht + if senha { 60.0 } else { 0.0 } + 78.0;
        let a = r(m.cx() - w / 2.0, (m.cy() - h / 2.0).max(m.y), w, h);
        self.tela.redondo(a, 26.0, t.cartao);
        self.tela.escrever(titulo, a.x + 28.0, a.y + 36.0, FORTE, 18.0, t.texto, Lado::Esquerda);
        self.tela.paragrafo(&texto, a.x + 28.0, a.y + 58.0, w - 56.0, NORMAL, 14.0, t.apagado, true);
        let y = a.pe() - 60.0;
        if senha {
            let c = r(a.x + 28.0, y - 58.0, w - 56.0, 42.0);
            self.tela.contornado(c, 12.0, t.cartao, t.primaria, 1.5);
            self.area(c, Acao::Digitar(Uso::Senha(id)), "");
            if self.uso == Some(Uso::Senha(id)) {
                self.campo_em = Some((c.dentro(8.0), 15.0));
            }
        }
        let (rotulo, acao) = if senha { ("Abrir", Acao::Confirmar) } else { ("Abrir no programa padrão", Acao::AbrirFora) };
        let lw = self.largura_botao(rotulo, false, true);
        self.botao(a.dir() - 28.0 - lw, y, 40.0, rotulo, None, Estilo::Primario, acao, "");
        let lf = self.largura_botao("Fechar", false, false);
        self.botao(a.dir() - 36.0 - lw - lf, y, 40.0, "Fechar", None, Estilo::Simples, Acao::FecharAba(id), "");
    }

    fn pintar_barra(&mut self, i: usize, fase: &Fase, pdf: bool) {
        let t = self.tela.tema;
        let (w, _) = self.tamanho();
        let b = r(60.0, 44.0, w - 72.0, 52.0);
        self.tela.redondo(b, 26.0, t.cartao);
        let y = b.y + 6.0;
        let s = self.abas[i].situacao;
        let curta = w < 1040.0;
        let mut x = b.x + 10.0;
        let pronta = *fase == Fase::Pronta;
        if pronta && pdf {
            for (ic, texto, acao) in FERRAMENTAS {
                let sim = match acao {
                    Acao::Usar(f) => self.abas[i].ferramenta == Some(f),
                    _ => self.abas[i].posta.is_some(),
                };
                let e = if sim { Estilo::Escolhido } else { Estilo::Simples };
                x += self.botao(x, y, 40.0, if curta { "" } else { texto }, Some(ic), e, acao, if curta { texto } else { "" }) + 2.0;
            }
            self.tela.cheio(r(x + 6.0, y + 8.0, 1.0, 24.0), t.linha);
            x += 14.0;
            for (ic, pode, acao, d) in [
                (Icone::Desfazer, s.pode_desfazer, Acao::Desfazer, "Desfazer (Ctrl+Z)"),
                (Icone::Desfazer, s.pode_refazer, Acao::Refazer, "Refazer (Ctrl+Y)"),
            ] {
                x += self.botao(x, y, 40.0, "", Some(ic), if pode { Estilo::Simples } else { Estilo::Desligado }, acao, d);
            }
        }
        let mut dir = b.dir() - 10.0;
        if pronta && pdf {
            dir -= self.largura_botao("Salvar", false, true);
            // Sem mudanças o botão fica apagado, mas Salvar como continua no menu
            let e = if s.alterado { Estilo::Primario } else { Estilo::Desligado };
            self.botao(dir, y, 40.0, "Salvar", None, e, Acao::Salvar, "Salvar por cima do arquivo (Ctrl+S)");
            dir -= 6.0;
        }
        if pronta || *fase == Fase::Texto {
            let zoom = if pronta { (self.abas[i].zoom * 100.0).round() as i32 } else { self.zoom_do_texto() };
            for (ic, acao, d) in
                [(Icone::Mais, Acao::Mais, "Mais opções"), (Icone::Buscar, Acao::Buscar, "Pesquisar (Ctrl+F)"), (Icone::Abrir, Acao::Zoom(1.25), "Aumentar (Ctrl++)")]
            {
                dir -= 40.0;
                self.botao(dir, y, 40.0, "", Some(ic), Estilo::Simples, acao, d);
            }
            let a = r(dir - 52.0, y, 52.0, 40.0);
            if self.passa(&a) {
                self.tela.redondo(a, 20.0, t.alto);
            }
            self.tela.escrever(&format!("{zoom}%"), a.cx(), a.cy(), NORMAL, 14.0, t.texto, Lado::Centro);
            self.area(a, Acao::Zoom(0.0), "Tamanho real (Ctrl+0)");
            self.botao(a.x - 40.0, y, 40.0, "", Some(Icone::Menos), Estilo::Simples, Acao::Zoom(0.8), "Diminuir (Ctrl+-)");
        }
    }

    fn pintar_paginas(&mut self, i: usize) {
        let (m, v, duas, noturno) = (self.mesa(), self.vista(), self.pref.duas, self.pref.noturno);
        // No modo noturno, o que fica em volta das páginas escurece junto, mesmo no tema claro
        let t = if noturno { ESCURO } else { self.tela.tema };
        let andamento = self.em_andamento();
        let (caneta, espessura, letra) = (CORES[self.cores[1]].1, self.espessura, self.letra);
        self.tela.redondo(m, 26.0, t.mesa);

        self.tela.recortar(v);
        let papel = if noturno { 0x181818 } else { 0xFFFFFF };
        let a = &mut self.abas[i];
        let k = a.zoom * PONTO;
        let visiveis = a.visiveis(&v, duas);
        let atual = a.atual(&v, duas);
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
                if *tarja {
                    let ((x0, y0), (x1, y1)) = (pontos[0], pontos[1]);
                    let x = a.na_tela(q, r(x0.min(x1), y0.min(y1), (x0 - x1).abs(), (y0 - y1).abs()));
                    self.tela.cheio(x, 0);
                    self.tela.moldura(x.dentro(-3.0), 2.0, t.primaria);
                } else {
                    let l: Vec<_> = pontos.iter().map(|p| (q.x + p.0 * k, q.y + p.1 * k)).collect();
                    self.tela.traco(&l, espessura * k, caneta);
                }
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
        draw::pop_clip();

        if let Some(b) = self.barra_de_rolagem() {
            let c = if self.mouse.0 > v.dir() - 16.0 { t.apagado } else { t.linha };
            self.tela.redondo(b, 4.0, if t.escuro { t.apagado } else if c == t.linha { 0xBDBDC0 } else { c });
        }
        if self.largura_painel() > 0.0 {
            self.tela.recortar(r(m.x, m.y, m.w - v.w, m.h));
            self.pintar_painel(i, m, atual);
            draw::pop_clip();
        }
        self.tela.aparar(m, 26.0, self.tela.tema.fundo);
    }

    fn pintar_painel(&mut self, i: usize, m: R, atual: usize) {
        let t = if self.pref.noturno { ESCURO } else { self.tela.tema };
        if self.pref.painel == 'm' {
            for p in self.abas[i].minis_visiveis(&m) {
                let a = &mut self.abas[i];
                let (y, h) = a.mini(p);
                let q = r(m.x + 22.0, m.y + y - a.rolagem_painel, LARGURA_MINI, h);
                let sim = p == atual;
                if sim {
                    self.tela.redondo(q.dentro(-3.0), 9.0, t.primaria);
                }
                self.tela.cheio(q, if self.pref.noturno { 0x181818 } else { 0xFFFFFF });
                if let Some(d) = a.minis.get_mut(&p) {
                    self.tela.imagem(&mut d.imagem, q);
                }
                self.tela.aparar(q, 6.0, if sim { t.primaria } else { t.mesa });
                let (f, c) = if sim { (FORTE, t.texto) } else { (NORMAL, t.apagado) };
                self.tela.escrever(&(p + 1).to_string(), q.cx(), q.pe() + 15.0, f, 12.0, c, Lado::Centro);
                self.area(cortado(q, &m), Acao::Pagina(p), "");
            }
            return;
        }
        let itens: Vec<_> = self.abas[i].sumario.iter().map(|s| (s.titulo.clone(), s.pagina, s.nivel)).collect();
        // O último item que começa antes da página atual é onde a leitura está
        let onde = itens.iter().rposition(|s| s.1.is_some_and(|p| p <= atual));
        for (n, (titulo, pagina, nivel)) in itens.into_iter().enumerate() {
            let a = r(m.x + 10.0, m.y + 16.0 + n as f32 * 32.0 - self.abas[i].rolagem_painel, 232.0, 32.0);
            if !a.cruza(&m) {
                continue;
            }
            if self.passa(&a) || onde == Some(n) {
                self.tela.redondo(a, 12.0, t.alto);
            }
            let dx = 12.0 + nivel.min(6) as f32 * 14.0;
            let f = if onde == Some(n) { FORTE } else { NORMAL };
            let s = self.tela.cabe(&titulo, f, 13.0, a.w - dx - 10.0);
            self.tela.escrever(&s, a.x + dx, a.cy(), f, 13.0, t.texto, Lado::Esquerda);
            if let Some(p) = pagina {
                self.area(cortado(a, &m), Acao::Pagina(p), "");
            }
        }
    }

    fn pintar_busca(&mut self, i: usize, m: R) {
        let t = self.tela.tema;
        let w = 440f32.min(m.w - 32.0);
        let a = r(m.dir() - w - 20.0, m.y + 10.0, w, 44.0);
        self.tela.contornado(a, 22.0, t.cartao, t.linha, 1.0);
        self.area(a, Acao::Nada, "");
        self.tela.icone(Icone::Buscar, a.x + 24.0, a.cy(), 18.0, t.apagado);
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
        let c = r(a.x + 42.0, a.y + 8.0, a.w - 42.0 - 120.0 - 84.0, 28.0);
        self.area(c, Acao::Digitar(Uso::Busca), "");
        if self.uso == Some(Uso::Busca) {
            self.campo_em = Some((c, 14.0));
        } else {
            let s = self.tela.cabe(&texto, NORMAL, 14.0, c.w);
            self.tela.escrever(&s, c.x + 3.0, a.cy(), NORMAL, 14.0, t.texto, Lado::Esquerda);
        }
        self.tela.escrever(&conta, a.dir() - 126.0, a.cy(), NORMAL, 13.0, t.apagado, Lado::Direita);
        let mut x = a.dir() - 120.0;
        for (ic, acao, d) in [
            (Icone::Cima, Acao::Proximo(-1), "Anterior (Shift+Enter)"),
            (Icone::Baixo, Acao::Proximo(1), "Próximo (Enter)"),
            (Icone::Fechar, Acao::FecharBusca, "Fechar a pesquisa (Esc)"),
        ] {
            x += self.botao(x, a.y + 4.0, 36.0, "", Some(ic), Estilo::Simples, acao, d) + 2.0;
        }
    }

    /// As barras soltas em cima das páginas: a da ferramenta, a da assinatura e o número da página.
    fn pintar_flutuantes(&mut self) {
        let Some(i) = self.indice().filter(|i| self.abas[*i].fase == Fase::Pronta) else { return };
        // Com uma pergunta aberta, estas barras não recebem cliques
        let coberto = self.coberto();
        let antes = self.areas.len();
        self.em_cima = !coberto;
        let t = self.tela.tema;
        let (v, duas) = (self.vista(), self.pref.duas);
        let a = &self.abas[i];
        let s = format!("Página {} de {}", a.atual(&v, duas) + 1, a.tamanhos.len());
        let w = self.tela.largura(&s, NORMAL, 13.0) + 28.0;
        let b = r(v.dir() - w - 18.0, v.pe() - 46.0, w, 30.0);
        self.tela.redondo(b, 15.0, if self.passa(&b) { t.alto } else { t.cartao });
        self.tela.escrever(&s, b.cx(), b.cy(), NORMAL, 13.0, t.texto, Lado::Centro);
        self.area(b, Acao::IrPara, "Ir para página (Ctrl+G)");

        if let Some((p, _, x)) = self.abas[i].anotacao {
            let a = &self.abas[i];
            if let Some((_, q)) = a.visiveis(&v, duas).into_iter().find(|q| q.0 == p) {
                let x = a.na_tela(&q, x);
                let w = self.largura_botao("Excluir", true, false) + 8.0;
                let y = if x.y - 54.0 > v.y { x.y - 54.0 } else { (x.pe() + 10.0).min(v.pe() - 60.0) };
                let b = r((x.cx() - w / 2.0).clamp(v.x + 8.0, v.dir() - w - 8.0), y, w, 44.0);
                self.tela.contornado(b, 22.0, t.cartao, t.linha, 1.0);
                self.area(b, Acao::Nada, "");
                self.botao(b.x + 4.0, b.y + 4.0, 36.0, "Excluir", Some(Icone::Lixo), Estilo::Simples, Acao::ApagarAnotacao, "Delete");
            }
        }

        let a = &self.abas[i];
        if a.busca.aberta {
        } else if a.posta.is_some() {
            self.pilula(v, "Arraste a assinatura até o lugar", None, None, Some(("Fixar", Acao::FixarAssinatura)));
        } else if let Some(f) = a.ferramenta {
            let n = a.tarjas.len();
            match f {
                Ferramenta::Marcar => self.pilula(v, "Arraste sobre o texto", Some(0), None, None),
                Ferramenta::Caneta => {
                    let e = format!("{:.1}", self.espessura).replace('.', ",");
                    self.pilula(v, "Desenhe na página", Some(1), Some((e, Acao::Espessura(-0.5), Acao::Espessura(0.5))), None);
                }
                Ferramenta::Texto => {
                    let e = format!("{}", self.letra);
                    self.pilula(v, "Clique onde escrever", Some(2), Some((e, Acao::Letra(-1.0), Acao::Letra(1.0))), None);
                }
                Ferramenta::Tarjar => {
                    let s = match n {
                        0 => "Arraste sobre o que esconder".to_string(),
                        1 => "1 trecho. O texto embaixo será apagado de vez.".into(),
                        n => format!("{n} trechos. O texto embaixo será apagado de vez."),
                    };
                    self.pilula(v, &s, None, None, (n > 0).then_some(("Criar PDF tarjado", Acao::Tarjar)));
                }
            }
        }
        if coberto {
            self.areas.truncate(antes);
        }
        self.em_cima = true;
    }

    /// Barra em cima da página: aviso, cores, tamanho e botão principal.
    fn pilula(&mut self, v: R, texto: &str, cores: Option<usize>, tamanho: Option<(String, Acao, Acao)>, botao: Option<(&str, Acao)>) {
        let t = self.tela.tema;
        let lb = botao.as_ref().map_or(0.0, |b| self.largura_botao(b.0, false, true) + 6.0);
        let extras = 6.0 + if cores.is_some() { 40.0 * 6.0 + 6.0 } else { 0.0 } + if tamanho.is_some() { 112.0 } else { 0.0 } + lb;
        let espaco = v.w - 24.0 - extras - 34.0;
        let texto = if espaco > 60.0 { self.tela.cabe(texto, NORMAL, 14.0, espaco) } else { String::new() };
        let lt = self.tela.largura(&texto, NORMAL, 14.0);
        let w = 20.0 + lt + 14.0 + extras;
        let a = r(v.cx() - w / 2.0, v.y + 10.0, w, 46.0);
        self.tela.contornado(a, 23.0, t.cartao, t.linha, 1.0);
        self.area(a, Acao::Nada, "");
        self.tela.escrever(&texto, a.x + 20.0, a.cy(), NORMAL, 14.0, t.texto, Lado::Esquerda);
        let mut x = a.x + 20.0 + lt + 14.0;
        if let Some(k) = cores {
            for (n, (nome, c)) in CORES.iter().enumerate() {
                let b = r(x + 4.0, a.cy() - 14.0, 28.0, 28.0);
                if self.cores[k] == n {
                    self.tela.redondo(b.dentro(-4.0), 18.0, t.texto);
                    self.tela.redondo(b.dentro(-2.0), 16.0, t.cartao);
                }
                self.tela.redondo(b, 14.0, *c);
                self.area(b.dentro(-4.0), Acao::PorCor(n), nome);
                x += 40.0;
            }
            x += 6.0;
        }
        if let Some((valor, menos, mais)) = tamanho {
            self.botao(x, a.y + 5.0, 36.0, "", Some(Icone::Menos), Estilo::Simples, menos, "Diminuir");
            self.tela.escrever(&valor, x + 53.0, a.cy(), NORMAL, 14.0, t.texto, Lado::Centro);
            self.botao(x + 70.0, a.y + 5.0, 36.0, "", Some(Icone::Abrir), Estilo::Simples, mais, "Aumentar");
        }
        if let Some((s, acao)) = botao {
            self.botao(a.dir() - lb, a.y + 5.0, 36.0, s, None, Estilo::Primario, acao, "");
        }
    }

    // ---------- Por cima ----------

    fn pintar_lista(&mut self) {
        let t = self.tela.tema;
        let (jw, jh) = self.tamanho();
        let Some(l) = &mut self.lista else { return };
        let alto = |s: &str| if s.is_empty() { 11.0 } else { 38.0 };
        let total: f32 = l.itens.iter().map(|i| alto(&i.0)).sum();
        let h = (total + 16.0).min(jh - 16.0);
        l.rolagem = l.rolagem.clamp(0.0, total + 16.0 - h);
        let a = r(l.x.min(jw - 292.0), l.y.min(jh - h - 8.0).max(8.0), 284.0, h);
        let (itens, mut y) = (l.itens.clone(), a.y + 8.0 - l.rolagem);
        self.tela.contornado(a, 18.0, t.cartao, t.linha, 1.0);
        self.area(a, Acao::Nada, "");
        self.tela.recortar(a.dentro(1.0));
        for (s, marcado, acao) in itens {
            let h = alto(&s);
            if s.is_empty() {
                self.tela.linha(a.x + 16.0, y + 5.0, a.w - 32.0);
            } else {
                let b = r(a.x + 8.0, y, a.w - 16.0, h);
                if b.cruza(&a) {
                    if self.passa(&b) {
                        self.tela.redondo(b, 12.0, t.alto);
                    }
                    let (texto, atalho) = s.split_once('\t').unwrap_or((&s, ""));
                    let la = self.tela.largura(atalho, NORMAL, 12.0);
                    let texto = self.tela.cabe(texto, NORMAL, 14.0, b.w - 48.0 - la);
                    self.tela.escrever(&texto, b.x + 12.0, b.cy(), NORMAL, 14.0, t.texto, Lado::Esquerda);
                    self.tela.escrever(atalho, b.dir() - 12.0, b.cy(), NORMAL, 12.0, t.apagado, Lado::Direita);
                    if marcado {
                        self.tela.icone(Icone::Certo, b.dir() - 20.0, b.cy(), 16.0, t.primaria);
                    }
                    self.area(cortado(b, &a), acao, "");
                }
            }
            y += h;
        }
        draw::pop_clip();
    }

    fn pintar_dialogo(&mut self) {
        let t = self.tela.tema;
        let (jw, jh) = self.tamanho();
        self.tela.veu(r(0.0, 0.0, jw, jh), 0, 90);
        let Some(d) = &self.dialogo else { return };
        let (titulo, texto, botoes, campo) = (d.titulo.clone(), d.texto.clone(), d.botoes.clone(), d.campo.clone());
        let w = 480f32.min(jw - 32.0);
        let ht = self.tela.paragrafo(&texto, 0.0, 0.0, w - 56.0, NORMAL, 14.0, t.apagado, false);
        let h = 62.0 + ht + if campo.is_some() { 58.0 } else { 0.0 } + 80.0;
        let a = r((jw - w) / 2.0, (jh - h) / 2.0, w, h);
        self.tela.redondo(a, 26.0, t.cartao);
        self.area(a, Acao::Nada, "");
        self.tela.escrever(&titulo, a.x + 28.0, a.y + 36.0, FORTE, 18.0, t.texto, Lado::Esquerda);
        self.tela.paragrafo(&texto, a.x + 28.0, a.y + 58.0, w - 56.0, NORMAL, 14.0, t.apagado, true);
        if campo.is_some() {
            let c = r(a.x + 28.0, a.pe() - 122.0, w - 56.0, 42.0);
            self.tela.contornado(c, 12.0, t.cartao, t.primaria, 1.5);
            self.campo_em = Some((c.dentro(8.0), 15.0));
        }
        let mut x = a.dir() - 28.0;
        for (n, (s, acao)) in botoes.iter().enumerate().rev() {
            let ultimo = n + 1 == botoes.len();
            x -= self.largura_botao(s, false, ultimo);
            self.botao(x, a.pe() - 62.0, 40.0, s, None, if ultimo { Estilo::Primario } else { Estilo::Simples }, acao.clone(), "");
            x -= 6.0;
        }
    }

    fn pintar_assinatura(&mut self) {
        let t = self.tela.tema;
        let (jw, jh) = self.tamanho();
        self.tela.veu(r(0.0, 0.0, jw, jh), 0, 90);
        let (tem, desenhou) = self.assina.as_ref().map_or((false, false), |a| (a.guardada.is_some(), !a.tracos.is_empty()));
        let (w, h) = (PAPEL.0 + 56.0, 62.0 + PAPEL.1 + 84.0 + if tem { 84.0 } else { 0.0 });
        let a = r((jw - w) / 2.0, (jh - h) / 2.0, w, h);
        self.tela.redondo(a, 26.0, t.cartao);
        self.area(a, Acao::Nada, "");
        self.tela.escrever("Assinar", a.x + 28.0, a.y + 36.0, FORTE, 18.0, t.texto, Lado::Esquerda);
        let mut y = a.y + 62.0;
        if tem {
            let q = r(a.x + 28.0, y, 180.0, 68.0);
            self.tela.contornado(q, 12.0, 0xFFFFFF, t.linha, 1.0);
            if let Some(i) = self.assina.as_mut().and_then(|a| a.guardada.as_mut()) {
                let k = ((q.w - 20.0) / i.data_w() as f32).min((q.h - 14.0) / i.data_h() as f32);
                let (iw, ih) = (i.data_w() as f32 * k, i.data_h() as f32 * k);
                self.tela.imagem(i, r(q.cx() - iw / 2.0, q.cy() - ih / 2.0, iw, ih));
            }
            let k = self.botao(q.dir() + 12.0, q.cy() - 20.0, 40.0, "Usar esta", None, Estilo::Primario, Acao::AssinaturaGuardada, "");
            self.botao(q.dir() + 18.0 + k, q.cy() - 20.0, 40.0, "Esquecer", None, Estilo::Simples, Acao::AssinaturaEsquecer, "");
            y += 84.0;
        }
        let p = r(a.x + 28.0, y, PAPEL.0, PAPEL.1);
        self.tela.contornado(p, 12.0, 0xFFFFFF, t.linha, 1.0);
        self.area(p, Acao::Nada, "papel");
        if !desenhou {
            self.tela.escrever("Desenhe a assinatura aqui", p.cx(), p.cy(), NORMAL, 14.0, 0x6B717B, Lado::Centro);
        }
        for l in self.assina.iter().flat_map(|a| &a.tracos) {
            let l: Vec<_> = l.iter().map(|q| (p.x + q.0, p.y + q.1)).collect();
            self.tela.traco(&l, 2.7, 0x1B1D22);
        }
        let y = a.pe() - 62.0;
        let k = self.botao(a.x + 20.0, y, 40.0, "Usar imagem…", Some(Icone::Imagem), Estilo::Simples, Acao::AssinaturaImagem, "");
        if desenhou {
            self.botao(a.x + 24.0 + k, y, 40.0, "Limpar", None, Estilo::Simples, Acao::AssinaturaLimpar, "");
        }
        let lu = self.largura_botao("Usar", false, true);
        let e = if desenhou { Estilo::Primario } else { Estilo::Desligado };
        self.botao(a.dir() - 28.0 - lu, y, 40.0, "Usar", None, e, Acao::AssinaturaDesenhada, "");
        let lc = self.largura_botao("Cancelar", false, false);
        self.botao(a.dir() - 34.0 - lu - lc, y, 40.0, "Cancelar", None, Estilo::Simples, Acao::Voltar, "");
    }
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
