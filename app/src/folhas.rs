// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O grupo Páginas: escolher nas miniaturas, girar, excluir, copiar, inserir, numerar e cortar.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use guardado::icones::Icone;
use nucleo::arquivo::{livre, nome, sem_extensao};
use nucleo::folhas::{Canto, Formato, Numeracao};

use crate::aba::{Aba, Ferramenta, LARGURA_MINI, PONTO};
use crate::janela::{Acao, App, Lista, Lugar};
use crate::motor::{Mudanca, Pedido};
use crate::pintura::Estilo;
use crate::tela::{FORTE, Lado, NORMAL, R, r};

/// O que se pode pedir das páginas. Sem dizer quais, vale para as escolhidas, ou para a que está sendo lida.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Folha {
    /// Vai para a página e escolhe só ela.
    Escolher(usize),
    /// Com Ctrl: põe ou tira da escolha.
    Somar(usize),
    /// Com Shift: da última escolhida até esta.
    Ate(usize),
    Todas,
    Girar(i32),
    Excluir,
    Duplicar,
    EmBranco,
    Inserir,
    Substituir,
    Extrair,
    Inverter,
    Recortar,
    Copiar,
    Colar,
    Propriedades,
    EscolherCanto,
    PorCanto(Canto),
    EscolherFormato,
    PorFormato(Formato),
    Comeco(i32),
    Numerar,
    Cortar { todas: bool },
}

/// As páginas copiadas ou recortadas. Uma recortada só sai do lugar quando é colada.
pub struct Copiadas {
    pub folhas: Arc<Vec<u8>>,
    /// O documento, a versão dele e as páginas recortadas.
    pub corte: Option<(u64, u64, Vec<usize>)>,
}

const CANTOS: [(&str, Canto); 6] = [
    ("Em cima, à esquerda", Canto { em_cima: true, lado: 0 }),
    ("Em cima, no meio", Canto { em_cima: true, lado: 1 }),
    ("Em cima, à direita", Canto { em_cima: true, lado: 2 }),
    ("Embaixo, à esquerda", Canto { em_cima: false, lado: 0 }),
    ("Embaixo, no meio", Canto { em_cima: false, lado: 1 }),
    ("Embaixo, à direita", Canto { em_cima: false, lado: 2 }),
];
const FORMATOS: [Formato; 3] = [Formato::So, Formato::De, Formato::Pagina];

/// Os comandos do grupo, separados por divisões. O último dado é a dica.
type Comando = (Icone, &'static str, Folha, &'static str);
const COMANDOS: [&[Comando]; 3] = [
    &[
        (Icone::GirarAntes, "", Folha::Girar(-90), "Girar à esquerda"),
        (Icone::Girar, "", Folha::Girar(90), "Girar à direita"),
        (Icone::Lixo, "Excluir", Folha::Excluir, "Excluir (Delete)"),
        (Icone::Duplicar, "Duplicar", Folha::Duplicar, "Duplicar (Ctrl+D)"),
    ],
    &[
        (Icone::EmBranco, "Em branco", Folha::EmBranco, "Inserir uma página em branco depois"),
        (Icone::DeArquivo, "De outro arquivo", Folha::Inserir, "Inserir as páginas de outro arquivo depois"),
        (Icone::Extrair, "Extrair", Folha::Extrair, "Salvar as páginas num arquivo novo"),
    ],
    &[(Icone::Inverter, "Inverter ordem", Folha::Inverter, "Inverter a ordem das páginas")],
];

pub fn icone(f: Folha) -> Option<Icone> {
    Some(match f {
        Folha::Girar(g) if g < 0 => Icone::GirarAntes,
        Folha::Girar(_) => Icone::Girar,
        Folha::Excluir => Icone::Lixo,
        Folha::Duplicar => Icone::Duplicar,
        Folha::EmBranco => Icone::EmBranco,
        Folha::Inserir => Icone::DeArquivo,
        Folha::Substituir => Icone::Inverter,
        Folha::Extrair => Icone::Extrair,
        Folha::Recortar => Icone::Recortar,
        Folha::Copiar => Icone::Copiar,
        Folha::Colar => Icone::Colar,
        Folha::Propriedades => Icone::Sobre,
        _ => return None,
    })
}

fn quantas(n: usize) -> String {
    if n == 1 { "1 página".into() } else { format!("{n} páginas") }
}

/// "2-4, 7", como se escreve num intervalo.
fn intervalos(l: &[usize]) -> String {
    let mut r: Vec<Range<usize>> = Vec::new();
    for p in l {
        match r.last_mut() {
            Some(x) if x.end == *p => x.end += 1,
            _ => r.push(*p..*p + 1),
        }
    }
    let t: Vec<String> = r.iter().map(|x| if x.len() == 1 { (x.start + 1).to_string() } else { format!("{}-{}", x.start + 1, x.end) }).collect();
    t.join(", ")
}

/// "210 x 297 mm (A4)" de um tamanho em pontos.
pub fn medida((w, h): (f32, f32)) -> String {
    let mm = |v: f32| (v * 25.4 / 72.0).round() as i32;
    let (a, b) = (mm(w), mm(h));
    let conhecidos = [("A0", 841, 1189), ("A1", 594, 841), ("A2", 420, 594), ("A3", 297, 420), ("A4", 210, 297), ("A5", 148, 210), ("Carta", 216, 279), ("Ofício", 216, 356)];
    let nome = conhecidos.iter().find(|x| (a.min(b) - x.1).abs() <= 1 && (a.max(b) - x.2).abs() <= 1);
    format!("{a} x {b} mm{}", nome.map_or(String::new(), |x| format!(" ({}{})", x.0, if a > b { ", deitada" } else { "" })))
}

impl Aba {
    /// Deixa escolhidas só as páginas de [l], a partir de onde o Shift conta.
    fn escolher(&mut self, l: impl IntoIterator<Item = usize>) {
        self.escolhidas = l.into_iter().collect();
        self.ancora = self.escolhidas.first().copied().unwrap_or(0);
    }

    /// A leitura foi para outro lugar: uma página só, escolhida com um clique, deixa de ser o alvo.
    pub fn leu(&mut self) {
        if self.escolhidas.len() == 1 {
            self.escolhidas.clear();
        }
    }

    /// As páginas em que os comandos mexem.
    pub fn alvos(&self, vista: &R, duas: bool) -> Vec<usize> {
        if self.escolhidas.is_empty() { vec![self.atual(vista, duas)] } else { self.escolhidas.iter().copied().collect() }
    }

    /// As páginas numeradas: todas, ou as escolhidas quando são mais de uma.
    pub fn a_numerar(&self) -> Vec<usize> {
        if self.escolhidas.len() > 1 { self.escolhidas.iter().copied().collect() } else { (0..self.tamanhos.len()).collect() }
    }

    /// Rola o painel até a miniatura da página aparecer.
    pub fn mostrar_mini(&mut self, p: usize, mesa: &R) {
        if p < self.tamanhos.len() {
            let (y, h) = self.mini(p);
            self.rolagem_painel = self.rolagem_painel.clamp((y + h + 40.0 - mesa.h).max(0.0), (y - 20.0).max(0.0).max((y + h + 40.0 - mesa.h).max(0.0)));
        }
    }

    /// As páginas mudaram de número, ordem ou tamanho: nada do que foi guardado por página serve mais. Diz se havia tarjas marcadas.
    pub fn folhas_novas(&mut self, tamanhos: Vec<(f32, f32)>) -> bool {
        self.tamanhos = tamanhos;
        self.esquecer_desenhos();
        self.esquecer_conteudos();
        (self.selecao, self.anotacao, self.posta, self.corte) = (None, None, None, None);
        let n = self.tamanhos.len();
        self.escolhidas.retain(|p| *p < n);
        !std::mem::take(&mut self.tarjas).is_empty()
    }
}

impl App {
    fn alvos(&mut self) -> Vec<usize> {
        let (v, duas) = (self.vista(), self.pref.duas);
        self.aba().map(|a| a.alvos(&v, duas)).unwrap_or_default()
    }

    fn mudar_folhas(&mut self, m: Mudanca) {
        self.largar_campo(true);
        if let Some(a) = self.aba() {
            a.pedir(Pedido::Folhas(m));
        }
    }

    pub fn inserir_arquivo(&mut self, arquivo: PathBuf) {
        let onde = self.alvos().last().map_or(0, |p| p + 1);
        self.mudar_folhas(Mudanca::Inserir { arquivo, onde });
    }

    pub fn substituir_por(&mut self, arquivo: PathBuf) {
        let paginas = self.alvos();
        self.mudar_folhas(Mudanca::Substituir { paginas, arquivo });
    }

    pub fn extrair_para(&mut self, destino: &Path) {
        let (paginas, destino) = (self.alvos(), livre(destino));
        if let Some(a) = self.aba() {
            a.pedir(Pedido::Extrair { paginas, destino });
        }
    }

    /// O nome sugerido para as páginas extraídas.
    pub fn nome_do_extraido(&mut self) -> Option<PathBuf> {
        let l = self.alvos();
        let c = self.aba()?.caminho.clone();
        let nome = format!("{} - {} {}.pdf", sem_extensao(&nome(&c)), if l.len() == 1 { "página" } else { "páginas" }, intervalos(&l));
        Some(c.with_file_name(nome))
    }

    /// Guarda as páginas que o documento [id] copiou.
    pub fn copiou(&mut self, id: u64, folhas: Vec<u8>, paginas: Vec<usize>, cortar: bool) {
        let n = paginas.len();
        let versao = self.abas.iter().find(|a| a.id == id).map_or(0, |a| a.situacao.versao);
        self.copiadas = Some(Copiadas { folhas: Arc::new(folhas), corte: cortar.then_some((id, versao, paginas)) });
        let s = if n == 1 { "" } else { "s" };
        self.avisar(format!("{} {}{s}. Ctrl+V põe depois da página escolhida.", quantas(n), if cortar { "recortada" } else { "copiada" }));
    }

    /// As páginas recortadas do documento [id] que ainda esperam para ser coladas.
    pub fn recortadas(&self, id: u64, versao: u64) -> &[usize] {
        match self.copiadas.as_ref().and_then(|c| c.corte.as_ref()) {
            Some((d, v, l)) if *d == id && *v == versao => l,
            _ => &[],
        }
    }

    fn colar(&mut self) {
        let onde = self.alvos().last().map_or(0, |p| p + 1);
        let Some(aqui) = self.aba().map(|a| (a.id, a.situacao.versao)) else { return };
        let Some(c) = &mut self.copiadas else { return };
        let folhas = c.folhas.clone();
        // Uma mudança no documento depois de recortar deixa valendo só a cópia
        let corte = c.corte.take().filter(|(d, v, _)| self.abas.iter().any(|a| a.id == *d && a.situacao.versao == *v));
        match corte {
            Some((d, _, l)) if d == aqui.0 => {
                // No mesmo documento a página muda de lugar inteira, com anotações e campos
                let n = self.aba().map_or(0, |a| a.tamanhos.len());
                let mut ordem: Vec<usize> = (0..onde.min(n)).filter(|p| !l.contains(p)).collect();
                let de = ordem.len();
                ordem.extend(&l);
                ordem.extend((onde..n).filter(|p| !l.contains(p)));
                self.mudar_folhas(Mudanca::Ordenar { ordem, escolher: Some(de..de + l.len()) });
            }
            Some((d, _, l)) => {
                self.mudar_folhas(Mudanca::Colar { folhas, onde });
                if let Some(a) = self.abas.iter().find(|a| a.id == d) {
                    a.pedir(Pedido::Folhas(Mudanca::Excluir(l)));
                }
            }
            None => self.mudar_folhas(Mudanca::Colar { folhas, onde }),
        }
    }

    pub fn agir_nas_folhas(&mut self, f: Folha) {
        let (v, duas, mesa) = (self.vista(), self.pref.duas, self.mesa());
        let alvos = self.alvos();
        if self.aba().is_none_or(|a| a.tamanhos.is_empty()) {
            return;
        }
        match f {
            Folha::Escolher(p) => {
                self.ir_para(p);
                if let Some(a) = self.aba() {
                    a.escolher([p]);
                }
            }
            Folha::Somar(p) => {
                if let Some(a) = self.aba() {
                    if a.escolhidas.is_empty() {
                        a.escolhidas.insert(a.atual(&v, duas));
                    }
                    if !a.escolhidas.remove(&p) {
                        a.escolhidas.insert(p);
                    }
                    a.ancora = p;
                }
            }
            Folha::Ate(p) => {
                if let Some(a) = self.aba() {
                    let de = if a.escolhidas.is_empty() { a.atual(&v, duas) } else { a.ancora };
                    a.escolhidas = (de.min(p)..=de.max(p)).collect();
                    a.ancora = de;
                }
            }
            Folha::Todas => {
                if let Some(a) = self.aba() {
                    a.escolher(0..a.tamanhos.len());
                }
            }
            Folha::Girar(g) => self.mudar_folhas(Mudanca::Girar(alvos, g)),
            Folha::Excluir => {
                let n = alvos.len();
                let total = self.aba().map_or(0, |a| a.tamanhos.len());
                self.mudar_folhas(Mudanca::Excluir(alvos));
                if n < total {
                    self.avisar(format!("{} excluída{}. Ctrl+Z desfaz.", quantas(n), if n == 1 { "" } else { "s" }));
                }
            }
            Folha::Duplicar => self.mudar_folhas(Mudanca::Duplicar(alvos)),
            Folha::EmBranco => self.mudar_folhas(Mudanca::EmBranco(alvos.last().map_or(0, |p| p + 1))),
            Folha::Inverter => {
                let n = self.aba().map_or(0, |a| a.tamanhos.len());
                let l = if alvos.len() > 1 { alvos } else { (0..n).collect() };
                let mut ordem: Vec<usize> = (0..n).collect();
                for (de, para) in l.iter().zip(l.iter().rev()) {
                    ordem[*de] = *para;
                }
                self.mudar_folhas(Mudanca::Ordenar { ordem, escolher: None });
            }
            Folha::Recortar | Folha::Copiar => {
                if let Some(a) = self.aba() {
                    a.pedir(Pedido::CopiarFolhas { paginas: alvos, cortar: f == Folha::Recortar });
                }
            }
            Folha::Colar => self.colar(),
            Folha::Propriedades => {
                let Some(a) = self.aba() else { return };
                let mut l: Vec<String> = Vec::new();
                for p in &alvos {
                    let m = medida(a.tamanhos[*p]);
                    if !l.contains(&m) {
                        l.push(m);
                    }
                }
                let n = a.tamanhos.len();
                let titulo = if alvos.len() == 1 { format!("Página {}", alvos[0] + 1) } else { format!("Páginas {}", intervalos(&alvos)) };
                let texto = format!("De {n} do documento.\n{}: {}", if l.len() == 1 { "Tamanho" } else { "Tamanhos" }, l.join("; "));
                self.dizer(&titulo, texto, vec![("Fechar", Acao::Voltar)]);
            }
            Folha::EscolherCanto => {
                let itens = CANTOS.iter().map(|(s, c)| (s.to_string(), *c == self.numera.canto, Acao::Folha(Folha::PorCanto(*c)))).collect();
                self.abrir_lista(&Acao::Folha(f), itens);
            }
            Folha::PorCanto(c) => self.numera.canto = c,
            Folha::EscolherFormato => {
                let itens = FORMATOS.iter().map(|x| (self.exemplo(*x), *x == self.numera.formato, Acao::Folha(Folha::PorFormato(*x)))).collect();
                self.abrir_lista(&Acao::Folha(f), itens);
            }
            Folha::PorFormato(x) => self.numera.formato = x,
            Folha::Comeco(d) => self.numera.comeco = (self.numera.comeco as i32 + d).clamp(1, 9999) as u32,
            Folha::Numerar => {
                let como = self.numera;
                let Some(a) = self.aba() else { return };
                a.ferramenta = None;
                let l = a.a_numerar();
                let n = l.len();
                self.mudar_folhas(Mudanca::Numerar(l, como));
                self.avisar(format!("{} numerada{}. Ctrl+Z desfaz.", quantas(n), if n == 1 { "" } else { "s" }));
            }
            Folha::Cortar { todas } => {
                let Some(a) = self.aba() else { return };
                let Some((p, c)) = a.corte.take() else { return };
                a.ferramenta = None;
                let (w, h) = a.tamanhos[p];
                let faixas = [c.x, c.y, w - c.dir(), h - c.pe()];
                let l = if todas { (0..a.tamanhos.len()).collect() } else if a.escolhidas.len() > 1 { alvos } else { vec![p] };
                self.mudar_folhas(Mudanca::Cortar(l, faixas));
            }
            // Estes abrem antes um diálogo do Windows
            Folha::Inserir | Folha::Substituir | Folha::Extrair => {}
        }
        if let (Folha::Escolher(p), Some(a)) = (f, self.aba()) {
            a.mostrar_mini(p, &mesa);
        }
    }

    /// O menu do botão direito numa miniatura.
    pub fn menu_das_folhas(&mut self, p: usize, x: f32, y: f32) {
        let Some(a) = self.aba() else { return };
        if !a.escolhidas.contains(&p) {
            a.escolher([p]);
        }
        let item = |s: &str, f: Folha| (s.to_string(), false, Acao::Folha(f));
        let divisa = || (String::new(), false, Acao::Nada);
        let mut itens = vec![item("Recortar\tCtrl+X", Folha::Recortar), item("Copiar\tCtrl+C", Folha::Copiar)];
        if self.copiadas.is_some() {
            itens.push(item("Colar depois\tCtrl+V", Folha::Colar));
        }
        itens.extend([
            item("Duplicar\tCtrl+D", Folha::Duplicar),
            divisa(),
            item("Girar à direita", Folha::Girar(90)),
            item("Girar à esquerda", Folha::Girar(-90)),
            divisa(),
            item("Inserir página em branco", Folha::EmBranco),
            item("Inserir de outro arquivo…", Folha::Inserir),
            item("Substituir…", Folha::Substituir),
            item("Extrair…", Folha::Extrair),
            divisa(),
            item("Propriedades", Folha::Propriedades),
            item("Excluir\tDelete", Folha::Excluir),
        ]);
        self.lista = Some(Lista { x, y, direita: false, itens, rolagem: 0.0 });
    }

    fn exemplo(&self, f: Formato) -> String {
        let n = match self.lugar {
            Lugar::Documento(_) => self.indice().map_or(1, |i| self.abas[i].a_numerar().len()),
            _ => 1,
        };
        Numeracao { formato: f, ..self.numera }.texto(0, n)
    }

    // ---------- Desenho ----------

    /// Uma caixa que abre uma lista. Devolve a largura.
    pub fn opcao(&mut self, x: f32, cy: f32, texto: &str, acao: Acao, dica: &'static str) -> f32 {
        let t = self.tela.tema;
        let a = r(x, cy - 16.0, self.tela.largura(texto, NORMAL, 14.0) + 44.0, 32.0);
        let fundo = if self.passa(&a) { t.alto } else { t.controle };
        self.tela.controle(a, fundo, t.borda, t.borda_baixo, 1.0);
        self.tela.escrever(texto, a.x + 11.0, cy, NORMAL, 14.0, t.texto, Lado::Esquerda);
        self.tela.icone(Icone::Baixo, a.dir() - 16.0, cy, 12.0, t.apagado);
        self.area(a, acao, dica);
        a.w
    }

    /// Os comandos do grupo Páginas, ou as opções de numerar e de cortar.
    pub fn pintar_grupo_das_folhas(&mut self, i: usize, a: R) {
        let t = self.tela.tema;
        let cy = a.cy();
        let mut x = a.x + 8.0;
        let titulo = |s: &mut App, i: Icone, texto: &str, x: f32| {
            s.tela.icone(i, x + 14.0, cy, 16.0, t.texto);
            s.tela.escrever(texto, x + 30.0, cy, FORTE, 14.0, t.texto, Lado::Esquerda);
            x + 30.0 + s.tela.largura(texto, FORTE, 14.0) + 16.0
        };
        match self.abas[i].ferramenta {
            Some(Ferramenta::Numerar) => {
                let largo = a.w > 860.0;
                x = titulo(self, Icone::Numerar, if largo { "Numerar" } else { "" }, x);
                let canto = CANTOS.iter().find(|c| c.1 == self.numera.canto).map_or("", |c| c.0);
                x += self.opcao(x, cy, canto, Acao::Folha(Folha::EscolherCanto), "Onde o número fica") + 8.0;
                let e = self.exemplo(self.numera.formato);
                x += self.opcao(x, cy, &e, Acao::Folha(Folha::EscolherFormato), "O que escrever") + 16.0;
                if largo {
                    self.tela.escrever("Começar em", x, cy, NORMAL, 14.0, t.texto, Lado::Esquerda);
                    x += self.tela.largura("Começar em", NORMAL, 14.0) + 8.0;
                }
                self.botao(x, cy - 16.0, 32.0, "", Some(Icone::Menos), Estilo::Simples, Acao::Folha(Folha::Comeco(-1)), "Começar um número antes");
                self.tela.escrever(&self.numera.comeco.to_string(), x + 50.0, cy, NORMAL, 14.0, t.texto, Lado::Centro);
                self.botao(x + 68.0, cy - 16.0, 32.0, "", Some(Icone::Abrir), Estilo::Simples, Acao::Folha(Folha::Comeco(1)), "Começar um número depois");
                let s = format!("Numerar {}", quantas(self.abas[i].a_numerar().len()));
                let mut dir = a.dir() - 6.0 - self.largura_botao(&s, false);
                self.botao(dir, cy - 16.0, 32.0, &s, None, Estilo::Primario, Acao::Folha(Folha::Numerar), "");
                dir -= self.largura_botao("Cancelar", false) + 8.0;
                self.botao(dir, cy - 16.0, 32.0, "Cancelar", None, Estilo::Simples, Acao::Usar(Ferramenta::Numerar), "Esc");
            }
            Some(Ferramenta::Cortar) => {
                x = titulo(self, Icone::Cortar, "Cortar", x);
                let mut dir = a.dir() - 6.0;
                let n = self.abas[i].escolhidas.len();
                if self.abas[i].corte.is_some() {
                    let uma = if n > 1 { format!("Cortar as {n} escolhidas") } else { "Cortar esta página".into() };
                    for (s, e, todas) in [(uma.as_str(), Estilo::Primario, false), ("Cortar todas", Estilo::Comum, true)] {
                        dir -= self.largura_botao(s, false);
                        self.botao(dir, cy - 16.0, 32.0, s, None, e, Acao::Folha(Folha::Cortar { todas }), "");
                        dir -= 8.0;
                    }
                }
                dir -= self.largura_botao("Cancelar", false);
                self.botao(dir, cy - 16.0, 32.0, "Cancelar", None, Estilo::Simples, Acao::Usar(Ferramenta::Cortar), "Esc");
                let s = if self.abas[i].corte.is_some() { "O que fica de fora some da tela e do papel, mas continua no arquivo" } else { "Arraste sobre a parte da página que fica" };
                let s = self.tela.cabe(s, NORMAL, 14.0, (dir - x - 12.0).max(0.0));
                self.tela.escrever(&s, x, cy, NORMAL, 14.0, t.apagado, Lado::Esquerda);
            }
            _ => {
                let usar: [(Icone, &str, Acao, &'static str); 2] = [
                    (Icone::Numerar, "Numerar", Acao::Usar(Ferramenta::Numerar), "Numerar páginas"),
                    (Icone::Cortar, "Cortar", Acao::Usar(Ferramenta::Cortar), "Cortar margens"),
                ];
                let mut grupos: Vec<Vec<(Icone, &str, Acao, &'static str)>> =
                    COMANDOS.iter().map(|g| g.iter().map(|c| (c.0, c.1, Acao::Folha(c.2), c.3)).collect()).collect();
                if let Some(g) = grupos.last_mut() {
                    g.splice(0..0, usar);
                }
                let largura = |s: &App, curto: bool, fim: bool| -> f32 {
                    let um = |c: &(Icone, &str, Acao, &str)| if c.1.is_empty() || curto || (fim && c.1 == "Inverter ordem") { 32.0 } else { s.largura_botao(c.1, true) };
                    grupos.iter().map(|g| g.iter().map(|c| um(c) + 2.0).sum::<f32>() + 13.0).sum::<f32>()
                };
                // Falta de largura tira primeiro o texto do último, depois o de todos
                let cabe = a.w - 16.0;
                let (curto, fim) = if largura(self, false, false) <= cabe { (false, false) } else { (largura(self, false, true) > cabe, true) };
                for (n, g) in grupos.into_iter().enumerate() {
                    if n > 0 {
                        x = self.divisa(x - 2.0, cy);
                    }
                    for (ic, s, acao, dica) in g {
                        let s = if curto || (fim && s == "Inverter ordem") { "" } else { s };
                        x += self.botao(x, cy - 16.0, 32.0, s, Some(ic), Estilo::Simples, acao, dica) + 2.0;
                    }
                }
            }
        }
    }

    /// Como o número vai ficar na página [p], que está em [q] na tela.
    pub fn pintar_numero(&mut self, i: usize, p: usize, q: &R) {
        let a = &self.abas[i];
        let l = a.a_numerar();
        let Some(n) = l.iter().position(|x| *x == p) else { return };
        let (w, h) = a.tamanhos[p];
        let k = a.zoom * PONTO;
        let texto = self.numera.texto(n, l.len());
        let Ok((x, y)) = self.numera.lugar(&texto, w, h) else { return };
        let (x, cy, tam) = (q.x + x * k, q.y + (y - 3.5) * k, 10.0 * k);
        let c = self.tela.tema.primaria;
        let fundo = r(x - 4.0 * k, cy - tam * 0.8, self.tela.largura(&texto, NORMAL, tam) + 8.0 * k, tam * 1.6);
        self.tela.veu(fundo, c, 46);
        self.tela.escrever(&texto, x, cy, NORMAL, tam, 0x1B1D22, Lado::Esquerda);
    }

    /// Escurece o que o corte tira da página.
    pub fn pintar_corte(&self, q: &R, c: R) {
        for f in [r(q.x, q.y, q.w, c.y - q.y), r(q.x, c.pe(), q.w, q.pe() - c.pe()), r(q.x, c.y, c.x - q.x, c.h), r(c.dir(), c.y, q.dir() - c.dir(), c.h)] {
            if f.w > 0.0 && f.h > 0.0 {
                self.tela.veu(f, 0, 120);
            }
        }
        self.tela.moldura(c, 2.0, self.tela.tema.primaria);
    }
}

/// O fundo de uma miniatura escolhida.
pub fn em_volta_da_mini(q: &R) -> R {
    r(q.x - 12.0, q.y - 8.0, LARGURA_MINI + 24.0, q.h + 33.0)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes_e_medidas() {
        assert_eq!((intervalos(&[1, 2, 3, 6]), intervalos(&[0])), ("2-4, 7".into(), "1".into()));
        assert_eq!(medida((595.0, 842.0)), "210 x 297 mm (A4)");
        assert_eq!(medida((3370.0, 2384.0)), "1189 x 841 mm (A0, deitada)");
        assert_eq!(medida((100.0, 100.0)), "35 x 35 mm");
    }
}
