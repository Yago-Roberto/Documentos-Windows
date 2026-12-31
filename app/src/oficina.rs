// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O desenho das Ferramentas, do Conversor e de cada bancada: a lista ou as páginas à esquerda, as opções à direita.

use fltk::draw;
use fltk::prelude::*;
use nucleo::Imagem;
use nucleo::arquivo::{nome, tamanho_legivel};
use guardado::icones::Icone;
use nucleo::conv::formatos::extensao;

use crate::aba::Fase;
use crate::bancada::{Bancada, Bloco, Estado, Mudar, Qual};
use crate::janela::{Acao, App, BARRA, Lugar, Uso};
use crate::pintura::{Estilo, icone_do_tipo};
use crate::tela::{FORTE, Lado, NORMAL, R, RAIO, RAIO_GRANDE, para_tela, r};

/// Lugar de cada página em Dividir e Organizar, e o maior tamanho do desenho dela.
const CELULA: (f32, f32) = (152.0, 204.0);
const FOLHA: (f32, f32) = (124.0, 160.0);
/// Onde a lista e as opções começam, abaixo do título.
const ALTO: f32 = BARRA + 100.0;

/// A escala em que a página cabe na célula, com o monitor a 100%.
pub fn escala_da_folha(t: (f32, f32)) -> f32 {
    (FOLHA.0 / t.0.max(1.0)).min(FOLHA.1 / t.1.max(1.0))
}

const GRUPOS: [(&str, &[Qual]); 6] = [
    ("Criar PDF", &[Qual::EmBranco, Qual::Copiado, Qual::Fotos]),
    ("Páginas", &[Qual::Juntar, Qual::Dividir, Qual::Organizar, Qual::Inserir, Qual::Numerar, Qual::Cortar, Qual::Cabecalho, Qual::Marca]),
    ("Revisar", &[Qual::Comentar, Qual::Medir, Qual::Comparar, Qual::Ler]),
    ("Assinar e preencher", &[Qual::Assinar, Qual::Formulario]),
    ("Proteger", &[Qual::Senha, Qual::Tarjar, Qual::Ocultos]),
    ("Arquivos", &[Qual::Comprimir, Qual::Renomear]),
];

impl App {
    pub fn pintar_ferramentas(&mut self) {
        let t = self.tela.tema;
        let m = self.margem();
        let x = self.largura_menu() + m;
        let total = self.tamanho().0 - m - x;
        let colunas = ((total + 12.0) / 282.0).clamp(1.0, 3.0) as usize;
        let largura = (total - 12.0 * (colunas - 1) as f32) / colunas as f32;
        let na = |c: usize| x + c as f32 * (largura + 12.0);
        let mut y = BARRA - self.rolagem;
        self.titulo("Ferramentas", "Clique numa ferramenta ou solte o arquivo em cima dela", x, y, total);
        y += 108.0;
        // Todos os cartões têm a altura do que precisa de mais linhas, para ficarem alinhados em qualquer largura
        let todas: Vec<Qual> = GRUPOS.iter().flat_map(|g| g.1).copied().collect();
        let h = todas.into_iter().map(|q| self.cartao_da_ferramenta(q, r(0.0, 0.0, largura, 0.0), false)).fold(0.0, f32::max);
        for (titulo, l) in GRUPOS {
            self.tela.escrever(titulo, x, y + 10.0, FORTE, 14.0, t.texto, Lado::Esquerda);
            y += 28.0;
            for l in l.chunks(colunas) {
                for (c, q) in l.iter().enumerate() {
                    self.cartao_da_ferramenta(*q, r(na(c), y, largura, h), true);
                }
                y += h + 8.0;
            }
            y += 20.0;
        }
        self.altura = y + self.rolagem + 8.0;
    }

    /// Mede ou desenha o cartão de uma ferramenta; devolve a altura que o texto pede.
    fn cartao_da_ferramenta(&mut self, q: Qual, a: R, pintar: bool) -> f32 {
        let t = self.tela.tema;
        let largura = a.w - 72.0;
        let ht = self.tela.paragrafo(q.descricao(), 0.0, 0.0, largura, NORMAL, 12.0, t.apagado, false);
        if pintar {
            let passa = self.passa(&a);
            self.tela.contornado(a, RAIO, if passa { t.alto } else { t.cartao }, t.linha, 1.0);
            let y = a.cy() - (20.0 + ht) / 2.0;
            self.tela.icone(q.icone(), a.x + 28.0, a.cy(), 24.0, t.primaria);
            self.tela.escrever(q.no_cartao(), a.x + 56.0, y + 10.0, NORMAL, 14.0, t.texto, Lado::Esquerda);
            self.tela.paragrafo(q.descricao(), a.x + 56.0, y + 20.0, largura, NORMAL, 12.0, t.apagado, true);
            self.area(a, Acao::Ferramenta(q), "");
        }
        (ht + 52.0).max(78.0)
    }

    /// Esquerda e largura da coluna das opções.
    pub fn coluna_das_opcoes(&self) -> (f32, f32) {
        let w = self.tamanho().0;
        let c = if w < 980.0 { 280.0 } else { 320.0 };
        (w - self.margem() - c, c)
    }

    pub fn pintar_bancada(&mut self, q: Qual) {
        // Sai do mapa enquanto é desenhada, para o resto da janela continuar livre
        let Some(mut b) = self.bancadas.remove(&q) else { return };
        let t = self.tela.tema;
        let h = self.tamanho().1;
        let inicio = self.largura_menu() + self.margem();
        let (cx, cw) = self.coluna_das_opcoes();
        let mut x = inicio;
        if q != Qual::Converter {
            self.botao(x - 8.0, BARRA + 26.0, 32.0, "", Some(Icone::Esquerda), Estilo::Simples, Acao::Ir(Lugar::Ferramentas), "Voltar às ferramentas (Esc)");
            x += 32.0;
        }
        self.titulo(q.titulo(), "", x, BARRA, 0.0);
        let sub = self.tela.cabe(q.descricao(), NORMAL, 14.0, cx + cw - inicio);
        self.tela.escrever(&sub, inicio, BARRA + 74.0, NORMAL, 14.0, self.tela.tema.apagado, Lado::Esquerda);

        let lista = r(inicio, ALTO, cx - 24.0 - inicio, h - ALTO);
        self.cortar(r(lista.x - 12.0, lista.y, lista.w + 12.0, lista.h));
        let alto = ALTO - b.rolagem;
        let fim = match q {
            Qual::EmBranco => self.pintar_em_branco(&b, lista, alto),
            _ if q.paginas() => self.pintar_folhas(&mut b, lista, alto),
            _ => {
                let y = self.pintar_itens(&b, lista, alto);
                if q.escreve() && !b.itens.is_empty() { self.pintar_previa(&mut b.previa, lista, y) } else { y }
            }
        };
        self.soltar_corte();
        b.maximo.0 = (fim + b.rolagem + 24.0 - h).max(0.0);
        if b.rolagem > b.maximo.0 {
            (b.rolagem, self.sujo) = (b.maximo.0, true);
        }

        let pe = self.pintar_pe(&b, cx, cw, h);
        let meio = r(cx, ALTO, cw, (pe - 8.0 - ALTO).max(0.0));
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
            self.tela.redondo(a, 2.0, t.borda_baixo);
        }
        self.bancadas.insert(q, b);
    }

    pub fn cortar(&mut self, a: R) {
        self.tela.recortar(a);
        self.corte = Some(a);
    }

    pub fn soltar_corte(&mut self) {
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
        // A linha passa 12 de cada lado do texto, só até a lista terminar
        let l = r(l.x - 12.0, l.y, l.w + 12.0, l.h);
        let botoes = if ordena { 100.0 } else { 40.0 };
        // Sem lugar, a coluna do tamanho some
        let com_tamanho = l.w > 460.0 && b.qual != Qual::Renomear;
        let virar = !b.num_so() || b.qual == Qual::Comparar;
        let (k1, k2) = match (com_tamanho, virar) {
            (true, true) => (0.43, 0.58),
            (true, false) => (0.72, 1.0),
            (false, true) => (0.48, 0.48),
            _ => (1.0, 1.0),
        };
        let livre = l.w - botoes;
        let coluna = |k: f32| l.x + livre * k + 12.0;
        if n > 0 {
            let virar = virar.then_some((k2, match b.qual {
                Qual::Renomear => "Nome novo",
                Qual::Comparar => "Versão",
                _ => "Vai virar",
            }));
            for (k, s) in [Some((0.0, "Arquivo")), com_tamanho.then_some((k1, "Tamanho")), virar].into_iter().flatten() {
                self.tela.escrever(s, coluna(k), y + 16.0, NORMAL, 12.0, t.apagado, Lado::Esquerda);
            }
            self.tela.linha(l.x, y + 31.0, l.w);
            y += 32.0;
        }
        for (i, item) in b.itens.iter().enumerate() {
            let a = r(l.x, y, l.w, 48.0);
            y += 48.0;
            if a.pe() < l.y || a.y > l.pe() {
                continue;
            }
            let pronto = match &item.estado {
                Estado::Pronto(g, _) => g.first().cloned(),
                _ => None,
            };
            if let Some(p) = &pronto {
                if self.passa(&a) {
                    self.tela.redondo(a, RAIO, t.alto);
                }
                self.area(a, Acao::AbrirGerado(p.clone()), "Abrir o arquivo novo");
            }
            let arquivo = nome(&item.caminho);
            let (ic, c) = icone_do_tipo(&extensao(&arquivo), t.escuro);
            self.tela.icone(ic, a.x + 22.0, a.cy(), 20.0, c);
            let falha = if let Estado::Falhou(m) = &item.estado { Some(m.clone()) } else { None };
            let cabe = if falha.is_some() { livre - 56.0 } else { livre * k1 - 56.0 };
            let s = self.tela.cabe(&arquivo, NORMAL, 14.0, cabe);
            let cy = if falha.is_some() { a.cy() - 9.0 } else { a.cy() };
            self.tela.escrever(&s, a.x + 44.0, cy, NORMAL, 14.0, t.texto, Lado::Esquerda);
            if let Some(m) = falha {
                let s = self.tela.cabe(&m, NORMAL, 12.0, livre - 56.0);
                self.tela.escrever(&s, a.x + 44.0, a.cy() + 10.0, NORMAL, 12.0, t.erro, Lado::Esquerda);
            } else {
                if com_tamanho {
                    self.tela.escrever(&tamanho_legivel(item.tamanho), coluna(k1), a.cy(), NORMAL, 14.0, t.apagado, Lado::Esquerda);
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
                    let mut x = coluna(k2);
                    if pronto.is_some() {
                        self.tela.icone(Icone::Certo, x + 7.0, a.cy(), 14.0, t.primaria);
                        x += 20.0;
                    }
                    let s = self.tela.cabe(&s, NORMAL, 14.0, a.x + livre - x - 4.0);
                    self.tela.escrever(&s, x, a.cy(), NORMAL, 14.0, c, Lado::Esquerda);
                }
            }
            if parado {
                let mut x = a.dir() - 36.0;
                self.botao(x, a.cy() - 16.0, 32.0, "", Some(Icone::Fechar), Estilo::Simples, Acao::Mudar(Mudar::Tirar(i)), "Tirar da lista");
                if ordena {
                    let pode = |s: bool| if s { Estilo::Simples } else { Estilo::Desligado };
                    x -= 32.0;
                    self.botao(x, a.cy() - 16.0, 32.0, "", Some(Icone::Baixo), pode(i + 1 < n), Acao::Mudar(Mudar::Descer(i)), "Mover para baixo");
                    x -= 32.0;
                    self.botao(x, a.cy() - 16.0, 32.0, "", Some(Icone::Cima), pode(i > 0), Acao::Mudar(Mudar::Subir(i)), "Mover para cima");
                }
            }
        }
        if n > 0 {
            y += 16.0;
        }
        let l = r(l.x + 12.0, l.y, l.w - 12.0, l.h);
        if parado {
            let texto = if n > 0 { "Solte mais arquivos aqui ou clique para escolher" } else { "Solte os arquivos aqui ou clique para escolher" };
            let texto = if l.w < 420.0 { "Solte aqui ou clique para escolher" } else { texto };
            // Com um arquivo, o lugar é da prévia: um botão basta, e soltar continua valendo na janela toda
            let previa = b.qual.escreve() && n > 0;
            if !previa && (b.qual != Qual::Comparar || n < 2) {
                y = self.pintar_soltar(l, y, if n > 0 { 120.0 } else { 200.0 }, texto) + 16.0;
            }
            let mut x = l.x;
            if previa {
                x += self.botao(x, y, 32.0, "Acrescentar arquivos", Some(Icone::Abrir), Estilo::Comum, Acao::Acrescentar, "") + 8.0;
            }
            if b.qual == Qual::Renomear {
                x += self.botao(x, y, 32.0, "Escolher uma pasta inteira", Some(Icone::Pasta), Estilo::Comum, Acao::PastaInteira, "") + 8.0;
            }
            if n > 1 {
                self.botao(x, y, 32.0, "Limpar a lista", None, Estilo::Comum, Acao::Mudar(Mudar::Limpar), "");
            }
            if n > 1 || previa || b.qual == Qual::Renomear {
                y += 32.0;
            }
        }
        y
    }

    /// O lugar de soltar arquivos. Devolve onde ele termina.
    fn pintar_soltar(&mut self, l: R, y: f32, h: f32, texto: &str) -> f32 {
        let t = self.tela.tema;
        let a = r(l.x + 1.0, y, l.w - 2.0, h);
        if self.passa(&a) {
            self.tela.redondo(a, RAIO_GRANDE, t.alto);
        }
        self.tela.tracejado(a, RAIO_GRANDE, t.apagado);
        self.tela.icone(Icone::Juntos, a.cx(), a.cy() - 14.0, 24.0, t.primaria);
        let s = self.tela.cabe(texto, NORMAL, 14.0, a.w - 24.0);
        self.tela.escrever(&s, a.cx(), a.cy() + 18.0, NORMAL, 14.0, t.texto, Lado::Centro);
        self.area(a, Acao::Acrescentar, "");
        a.pe()
    }

    /// A página com o que vai ser escrito nela.
    fn pintar_previa(&mut self, p: &mut crate::bancada::Previa, l: R, y: f32) -> f32 {
        let t = self.tela.tema;
        let y = y + 16.0;
        if let Some(e) = &p.erro {
            return y + self.tela.paragrafo(e, l.x, y, l.w, NORMAL, 14.0, t.erro, true);
        }
        let Some(i) = &mut p.imagem else { return y };
        let (w, h) = (i.data_w() as f32, i.data_h() as f32);
        let k = ((l.pe() - y - 24.0).max(320.0) / h).min(l.w / w);
        let a = r(l.x + (l.w - w * k) / 2.0, y, w * k, h * k);
        self.tela.imagem(i, a);
        self.tela.moldura(a, 1.0, t.linha);
        a.pe()
    }

    /// Como vai ficar o PDF em branco.
    fn pintar_em_branco(&mut self, b: &Bancada, l: R, y: f32) -> f32 {
        let t = self.tela.tema;
        let ((w, h), n) = b.folhas_em_branco();
        // O maior papel ocupa a altura toda, e os outros ficam menores do que ele
        let k = ((l.h - 100.0) / 1191.0).min((l.w - 24.0) / 1191.0).max(0.05);
        let (w, h) = (w * k, h * k);
        let meio = r(l.x, y, l.w, (l.h - 24.0).max(h + 60.0));
        let a = r(meio.cx() - w / 2.0, meio.cy() - h / 2.0 - 14.0, w, h);
        // Uma segunda folha atrás diz que são várias
        if n.is_some_and(|n| n > 1) {
            let atras = r(a.x + 6.0, a.y + 6.0, a.w, a.h);
            self.tela.cheio(atras, 0xF1F1F1);
            self.tela.moldura(atras, 1.0, t.linha);
        }
        self.tela.cheio(a, 0xFFFFFF);
        self.tela.moldura(a, 1.0, t.linha);
        let s = match n {
            Some(1) => "1 página".to_string(),
            Some(n) => format!("{n} páginas"),
            None => String::new(),
        };
        let medida = crate::folhas::medida(b.folhas_em_branco().0);
        let s = if s.is_empty() { medida } else { format!("{s} de {medida}") };
        self.tela.escrever(&s, meio.cx(), a.pe() + 28.0, NORMAL, 14.0, t.apagado, Lado::Centro);
        y + meio.h
    }

    // ---------- As páginas ----------

    fn pintar_folhas(&mut self, b: &mut Bancada, l: R, y: f32) -> f32 {
        let t = self.tela.tema;
        let no_ar = self.folha_no_ar(&b.celulas);
        b.celulas.clear();
        let Some(item) = b.itens.first() else { return self.pintar_soltar(l, y, 200.0, "Solte o PDF aqui ou clique para escolher") };
        let n = nome(&item.caminho);
        let (ic, c) = icone_do_tipo(&extensao(&n), t.escuro);
        self.tela.icone(ic, l.x + 10.0, y + 16.0, 20.0, c);
        let k = self.largura_botao("Trocar", false);
        let s = self.tela.cabe(&n, FORTE, 14.0, l.w - k - 44.0);
        self.tela.escrever(&s, l.x + 32.0, y + 16.0, FORTE, 14.0, t.texto, Lado::Esquerda);
        if !self.ocupada() {
            self.botao(l.dir() - k, y, 32.0, "Trocar", None, Estilo::Comum, Acao::Acrescentar, "Escolher outro arquivo");
        }
        let mut y = y + 44.0;
        if let Estado::Falhou(m) = &item.estado {
            y += self.tela.paragrafo(m, l.x, y, l.w, NORMAL, 14.0, t.erro, true) + 12.0;
        }
        let Some(a) = &mut b.folhas else { return y };
        match &a.fase {
            Fase::Pronta => {}
            Fase::Erro(e) => return y + self.tela.paragrafo(e, l.x, y, l.w, NORMAL, 14.0, t.erro, true),
            _ => {
                self.tela.escrever("Abrindo…", l.x, y + 12.0, NORMAL, 14.0, t.apagado, Lado::Esquerda);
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
                self.tela.contornado(fundo, RAIO, t.cont, t.primaria, 2.0);
            } else if self.passa(&fundo) {
                self.tela.redondo(fundo, RAIO, t.alto);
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
            self.tela.moldura(q, 1.0, t.borda);
            let mudou = b.qual == Qual::Organizar && *p != i;
            let s = if mudou { format!("{} (era {})", i + 1, p + 1) } else { (p + 1).to_string() };
            self.tela.escrever(&s, c.cx(), c.y + 182.0, if escolhida { FORTE } else { NORMAL }, 12.0, if escolhida { t.texto } else { t.apagado }, Lado::Centro);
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
        let mut y = meio.y - b.rolagem_opcoes;
        let blocos = b.opcoes();
        for cartao in &blocos {
            let h = self.pintar_blocos(b, cartao, x, y, w, false);
            self.tela.contornado(r(x, y, w, h), RAIO, t.cartao, t.linha, 1.0);
            self.pintar_blocos(b, cartao, x, y, w, true);
            y += h + 8.0;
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

    /// Mede ou desenha um cartão de opções; devolve a altura.
    fn pintar_blocos(&mut self, b: &Bancada, l: &[Bloco], x: f32, y0: f32, w: f32, pintar: bool) -> f32 {
        let t = self.tela.tema;
        let (x, w) = (x + 16.0, w - 32.0);
        let mut y = y0 + 16.0;
        for (n, bloco) in l.iter().enumerate() {
            if n > 0 {
                y += 12.0;
            }
            match bloco {
                Bloco::Titulo(s) => {
                    if pintar {
                        self.tela.escrever(s, x, y + 10.0, FORTE, 14.0, t.texto, Lado::Esquerda);
                    }
                    y += 20.0;
                }
                Bloco::Texto(s) => y += self.tela.paragrafo(s, x, y, w, NORMAL, 12.0, t.apagado, pintar),
                Bloco::Escolhas(l) => {
                    // Colunas iguais: três se o maior texto cabe, senão duas ou uma
                    let maior = l.iter().map(|e| self.tela.largura(&e.0, NORMAL, 14.0)).fold(0.0, f32::max) + 14.0;
                    let colunas = (1..=l.len().min(3)).rev().find(|n| (w - 8.0 * (n - 1) as f32) / *n as f32 >= maior).unwrap_or(1);
                    let lw = (w - 8.0 * (colunas - 1) as f32) / colunas as f32;
                    if pintar {
                        for (i, (s, sim, acao)) in l.iter().enumerate() {
                            let a = r(x + (i % colunas) as f32 * (lw + 8.0), y + (i / colunas) as f32 * 40.0, lw, 32.0);
                            self.botao_em(a, s, None, if *sim { Estilo::Escolhido } else { Estilo::Comum }, acao.clone(), "");
                        }
                    }
                    y += l.len().div_ceil(colunas) as f32 * 40.0 - 8.0;
                }
                Bloco::Chave { titulo, sub, ligada, acao } => {
                    let ht = if sub.is_empty() { 0.0 } else { self.tela.paragrafo(sub, 0.0, 0.0, w - 56.0, NORMAL, 12.0, t.apagado, false) };
                    let h = 20.0 + ht;
                    if pintar {
                        self.tela.escrever(titulo, x, y + 10.0, NORMAL, 14.0, t.texto, Lado::Esquerda);
                        self.tela.paragrafo(sub, x, y + 20.0, w - 56.0, NORMAL, 12.0, t.apagado, true);
                        let a = r(x, y, w, h);
                        self.chave(a.dir(), a.cy(), *ligada, true);
                        self.area(a, acao.clone(), "");
                    }
                    y += h;
                }
                Bloco::Campo { rotulo, ficha, dica, erro } => {
                    if pintar {
                        self.tela.escrever(rotulo, x, y + 9.0, NORMAL, 14.0, t.texto, Lado::Esquerda);
                    }
                    y += 24.0;
                    if pintar {
                        let v = b.valor(*ficha);
                        let v = if ficha.secreta() { "•".repeat(v.chars().count()) } else { v.to_string() };
                        self.caixa(r(x, y, w, 32.0), Uso::Ficha(*ficha), &v, dica, erro.is_some(), false);
                    }
                    y += 32.0;
                    if let Some(e) = erro {
                        y += 4.0 + self.tela.paragrafo(e, x, y + 4.0, w, NORMAL, 12.0, t.erro, pintar);
                    }
                }
                Bloco::Botoes(l) => {
                    if pintar {
                        let mut bx = x;
                        for (i, dica, acao) in l {
                            bx += self.botao(bx, y, 32.0, "", Some(*i), Estilo::Comum, acao.clone(), dica) + 8.0;
                        }
                    }
                    y += 32.0;
                }
                Bloco::Linha { titulo, sub, botao, acao } => {
                    if pintar {
                        let k = self.largura_botao(botao, false);
                        self.tela.escrever(titulo, x, y + 9.0, NORMAL, 14.0, t.texto, Lado::Esquerda);
                        let s = self.tela.cabe(sub, NORMAL, 12.0, w - k - 12.0);
                        self.tela.escrever(&s, x, y + 28.0, NORMAL, 12.0, t.apagado, Lado::Esquerda);
                        self.botao_em(r(x + w - k, y + 2.0, k, 32.0), botao, None, Estilo::Comum, acao.clone(), "");
                    }
                    y += 36.0;
                }
            }
        }
        y + 16.0 - y0
    }

    // ---------- O botão principal, o andamento e o resultado ----------

    /// Fica preso no pé da coluna. Devolve onde começa.
    fn pintar_pe(&mut self, b: &Bancada, x: f32, w: f32, h: f32) -> f32 {
        let t = self.tela.tema;
        let a = r(x, h - 24.0 - 36.0, w, 36.0);
        if let Some((texto, feito, total)) = self.tarefa.as_ref().filter(|k| k.qual == b.qual).map(|k| (k.texto.clone(), k.feito, k.total)) {
            let c = r(x, a.y - 48.0, w, 36.0);
            let s = if total > 1 { format!("{texto} ({} de {total})", (feito + 1).min(total)) } else { texto };
            let s = self.tela.cabe(&s, NORMAL, 14.0, w);
            self.tela.escrever(&s, x, c.y + 10.0, NORMAL, 14.0, t.texto, Lado::Esquerda);
            // O trilho é uma linha fina, e o que já foi feito é mais grosso
            self.tela.cheio(r(x, c.y + 29.0, w, 1.0), t.borda_baixo);
            let k = if total > 0 { feito as f32 / total as f32 } else { 0.0 };
            self.tela.redondo(r(x, c.y + 28.0, (w * k.clamp(0.0, 1.0)).max(4.0), 3.0), 1.5, t.primaria);
            self.botao_em(a, "Cancelar", None, Estilo::Comum, Acao::Parar, "");
            return c.y;
        }
        let e = if b.pronta() { Estilo::Primario } else { Estilo::Desligado };
        self.botao_em(a, &b.rotulo(), Some(b.qual.icone()), e, Acao::Comecar, "");
        let Some((texto, ruim)) = b.resumo() else { return a.y };
        let gerados = b.gerados();
        let botoes = !gerados.is_empty() || b.desfazer.is_some();
        let ht = self.tela.paragrafo(&texto, 0.0, 0.0, w - 60.0, NORMAL, 14.0, t.texto, false);
        let alto = ht + 28.0 + if botoes { 40.0 } else { 0.0 };
        let c = r(x, a.y - 12.0 - alto, w, alto);
        self.tela.contornado(c, RAIO, t.cartao, t.linha, 1.0);
        let (ic, k) = if ruim { (Icone::Fechar, t.erro) } else { (Icone::Certo, t.primaria) };
        self.tela.icone(ic, x + 22.0, c.y + 24.0, 16.0, k);
        self.tela.paragrafo(&texto, x + 44.0, c.y + 14.0, w - 60.0, NORMAL, 14.0, t.texto, true);
        let (mut bx, by) = (x + 12.0, c.pe() - 44.0);
        if b.desfazer.is_some() {
            bx += self.botao(bx, by, 32.0, "Desfazer", Some(Icone::Desfazer), Estilo::Comum, Acao::DesfazerNomes, "") + 8.0;
        }
        if let [p] = gerados.as_slice() {
            bx += self.botao(bx, by, 32.0, "Abrir", None, Estilo::Comum, Acao::AbrirGerado(p.clone()), "") + 8.0;
        }
        if let Some(p) = gerados.first() {
            self.botao(bx, by, 32.0, "Abrir a pasta", None, Estilo::Comum, Acao::PastaDe(p.clone()), "");
        }
        c.y
    }
}
