// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O grupo Medir: marcar pontos sobre o desenho, a escala, a lista de medidas e a tabela delas.

use std::path::{Path, PathBuf};

use guardado::icones::Icone;
use nucleo::arquivo::{nome, sem_extensao};
use nucleo::medidas::{self, Medida, Tipo, comprimento, escala_escrita, prender};

use crate::aba::{Aba, Ferramenta, PONTO};
use crate::janela::{Acao, App, Dialogo, Grupo, Uso};
use crate::motor::Pedido;
use crate::pintura::Estilo;
use crate::tela::{FORTE, Lado, NORMAL, R, RAIO, r};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Medir {
    EscolherEscala,
    PorEscala(f32),
    OutraEscala,
    /// Tira a escala de uma distância que a pessoa conhece.
    Calibrar,
    /// Refaz na escala de agora as medidas que já existem.
    Refazer,
    Prender,
    Terminar,
    /// Mostra uma medida da lista.
    Escolher(usize),
    Exportar,
}

/// A cor das medidas, a mesma no papel e enquanto se marca.
const AZUL: u32 = 0x0F5FB8;
const ESCALAS: [f32; 10] = [20.0, 25.0, 50.0, 75.0, 100.0, 125.0, 200.0, 250.0, 500.0, 1000.0];
/// Largura da lista de medidas, e a janela em que ela ainda cabe.
const LATERAL: f32 = 260.0;
const CABE: f32 = 900.0;
/// De quão perto a linha puxa o mouse, em pontos de tela.
const ALCANCE: f32 = 10.0;

/// Onde o próximo ponto vai cair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mira {
    pub pagina: usize,
    pub ponto: (f32, f32),
    /// Está presa numa linha do desenho.
    pub presa: bool,
}

#[derive(Default)]
pub struct Medindo {
    /// A página e os pontos já marcados da medida que ainda não terminou.
    pub pontos: Option<(usize, Vec<(f32, f32)>)>,
    pub mira: Option<Mira>,
    /// A próxima distância serve para achar a escala.
    pub calibrar: bool,
}

/// "3,50 m", "350 cm" ou só o número, que vale em metros.
fn ler_comprimento(s: &str) -> Option<f64> {
    let s = s.trim().to_lowercase();
    let (n, k) = [("mm", 0.001), ("cm", 0.01), ("km", 1000.0), ("m", 1.0)].into_iter().find_map(|(u, k)| Some((s.strip_suffix(u)?, k))).unwrap_or((&s, 1.0));
    let n = n.trim();
    // Com vírgula, o ponto só separa os milhares
    let n = if n.contains(',') { n.replace('.', "").replace(',', ".") } else { n.to_string() };
    n.parse::<f64>().ok().map(|v| v * k).filter(|v| v.is_finite() && *v > 0.0)
}

/// "1:75", "1/75" ou só "75".
fn ler_escala(s: &str) -> Option<f32> {
    let (um, n) = s.trim().rsplit_once([':', '/']).unwrap_or(("1", s.trim()));
    let v = ler_comprimento(n)? / ler_comprimento(um)?;
    (0.001..=1e7).contains(&v).then_some(v as f32)
}

/// A cota do desenho é arredondada, e a escala tirada dela erra por pouco: 1:99,99 é 1:100.
fn redonda(e: f64) -> f32 {
    let r = e.round();
    (if r >= 1.0 && (e - r).abs() < r * 0.002 { r } else { e }) as f32
}

fn icone(t: Tipo) -> Icone {
    match t {
        Tipo::Distancia => Icone::Distancia,
        Tipo::Perimetro => Icone::Perimetro,
        Tipo::Area => Icone::Area,
    }
}

impl Aba {
    pub fn largar_medida(&mut self) {
        self.medindo = Medindo::default();
    }

    fn tipo_da_medida(&self) -> Option<Tipo> {
        if let Some(Ferramenta::Medir(t)) = self.ferramenta { Some(t) } else { None }
    }

    /// A medida que está sendo marcada, contando o lugar do mouse.
    fn em_curso(&self) -> Option<Medida> {
        let (pagina, mut pontos) = self.medindo.pontos.clone()?;
        pontos.extend(self.medindo.mira.filter(|m| m.pagina == pagina).map(|m| m.ponto));
        Some(Medida { pagina, indice: 0, tipo: self.tipo_da_medida()?, pontos, escala: self.escala.unwrap_or(1.0) })
    }

    /// O ponto do papel para o mouse em ([x], [y]). Com [reta], a linha anda de 45 em 45 graus.
    fn mirar(&self, x: f32, y: f32, vista: &R, duas: bool, reta: bool, prende: bool) -> Option<Mira> {
        let l = self.visiveis(vista, duas);
        // Uma medida começada continua na página dela
        let (pagina, q) = match &self.medindo.pontos {
            Some((p, _)) => l.into_iter().find(|q| q.0 == *p)?,
            None => l.into_iter().find(|(_, q)| q.tem(x, y))?,
        };
        let (w, h) = self.tamanhos[pagina];
        let (px, py) = self.no_papel(&q, x, y);
        let solto = (px.clamp(0.0, w), py.clamp(0.0, h));
        let alcance = ALCANCE / (self.zoom * PONTO);
        let pontos = self.medindo.pontos.as_ref().map(|p| &p.1);
        if let Some(o) = pontos.and_then(|p| p.last()).filter(|_| reta) {
            let (dx, dy) = (solto.0 - o.0, solto.1 - o.1);
            let g = (dy.atan2(dx) / std::f32::consts::FRAC_PI_4).round() * std::f32::consts::FRAC_PI_4;
            let n = dx * g.cos() + dy * g.sin();
            return Some(Mira { pagina, ponto: (o.0 + n * g.cos(), o.1 + n * g.sin()), presa: false });
        }
        let desenho = self.linhas.get(&pagina).and_then(|l| l.as_ref()).filter(|_| prende);
        let preso = desenho.and_then(|l| prender(l, solto.0, solto.1, alcance));
        Some(Mira { pagina, ponto: preso.unwrap_or(solto), presa: preso.is_some() })
    }

    /// Pede as linhas do desenho das páginas à vista.
    pub fn pedir_linhas(&mut self, vista: &R, duas: bool) {
        if self.tipo_da_medida().is_none() {
            return;
        }
        for (p, _) in self.visiveis(vista, duas) {
            if !self.linhas.contains_key(&p) {
                self.linhas.insert(p, None);
                self.pedir(Pedido::Linhas(p));
            }
        }
    }

    fn e_a_escolhida(&self, m: &Medida) -> bool {
        self.anotacao.as_ref().is_some_and(|a| (a.0, a.1) == (m.pagina, m.indice))
    }
}

impl App {
    // ---------- Marcar ----------

    /// O mouse andou com uma ferramenta de medir na mão.
    pub fn apontar(&mut self, x: f32, y: f32) {
        let (v, duas, prende) = (self.vista(), self.pref.duas, self.prende);
        let reta = fltk::app::is_event_shift();
        let livre = !self.coberto() && self.area_em(x, y).is_none();
        let Some(a) = self.aba() else { return };
        let mira = if v.tem(x, y) && livre { a.mirar(x, y, &v, duas, reta, prende) } else { None };
        if mira != a.medindo.mira {
            a.medindo.mira = mira;
            self.sujo = true;
        }
    }

    /// Um clique na página. [cliques] acima de zero é o segundo de um clique duplo, que termina a medida.
    pub fn marcar_ponto(&mut self, x: f32, y: f32, cliques: i32) {
        self.apontar(x, y);
        let Some(a) = self.aba() else { return };
        let (Some(tipo), Some(m)) = (a.tipo_da_medida(), a.medindo.mira) else { return };
        let perto = |p: &(f32, f32), alcance: f32| (p.0 - m.ponto.0).hypot(p.1 - m.ponto.1) < alcance;
        let k = a.zoom * PONTO;
        let (_, l) = a.medindo.pontos.get_or_insert((m.pagina, Vec::new()));
        // Clicar de novo no primeiro ponto fecha a área
        let fecha = tipo == Tipo::Area && l.len() >= 3 && perto(&l[0], ALCANCE / k);
        if cliques > 0 && tipo != Tipo::Distancia || fecha {
            return self.terminar_medida();
        }
        if !l.last().is_some_and(|p| perto(p, 1.0 / k)) {
            l.push(m.ponto);
        }
        if tipo == Tipo::Distancia && l.len() == 2 {
            self.terminar_medida();
        }
    }

    fn terminar_medida(&mut self) {
        self.sujo = true;
        let Some(a) = self.aba() else { return };
        let Some(tipo) = a.tipo_da_medida() else { return };
        if a.medindo.pontos.as_ref().is_none_or(|p| p.1.len() < tipo.minimo()) {
            return;
        }
        if a.medindo.calibrar {
            // Os pontos ficam à vista até a pessoa dizer quanto eles medem
            a.medindo.mira = None;
            return self.perguntar("Quanto mede essa distância?", "A medida real, como está escrita no desenho. Exemplo: 3,50 m ou 350 cm.", Uso::Real);
        }
        let Some((pagina, pontos)) = a.medindo.pontos.take() else { return };
        let escala = a.escala.unwrap_or(1.0);
        a.pedir(Pedido::Medir { pagina, tipo, pontos, escala });
    }

    pub fn tirar_ponto(&mut self) {
        if let Some(a) = self.aba()
            && let Some((_, l)) = &mut a.medindo.pontos
        {
            l.pop();
            if l.is_empty() {
                a.medindo.pontos = None;
            }
        }
    }

    fn perguntar(&mut self, titulo: &str, texto: &str, uso: Uso) {
        self.dialogo = Some(Dialogo {
            titulo: titulo.into(),
            texto: texto.into(),
            botoes: vec![("Cancelar".into(), Acao::Voltar), ("Usar".into(), Acao::Confirmar)],
            campo: Some(uso.clone()),
        });
        self.digitar(uso, "");
    }

    // ---------- Escala ----------

    fn por_escala(&mut self, e: f32) {
        let Some(a) = self.aba() else { return };
        a.escala = Some(e);
        let n = a.medidas.iter().filter(|m| (m.escala - e).abs() > e * 1e-4).count();
        if n > 0 {
            let s = if n == 1 { "1 medida deste documento está em outra escala.".to_string() } else { format!("{n} medidas deste documento estão em outra escala.") };
            self.dizer(
                &format!("Escala {}", escala_escrita(e)),
                format!("{s} Refaça todas se a escala estava errada, ou use a nova só daqui em diante se é outro desenho."),
                vec![("Só daqui em diante", Acao::Voltar), ("Refazer todas", Acao::Medir(Medir::Refazer))],
            );
        }
    }

    /// Desistiu de dizer quanto a distância marcada mede.
    pub fn desistir_da_escala(&mut self) {
        if let Some(a) = self.aba() {
            a.largar_medida();
        }
    }

    /// O que a pessoa escreveu na pergunta da escala.
    pub fn escala_digitada(&mut self, s: &str) {
        match ler_escala(s) {
            Some(e) => self.por_escala(e),
            None => self.avisar("Escreva a escala assim: 1:75."),
        }
    }

    /// Quanto a distância marcada mede de verdade.
    pub fn real_digitado(&mut self, s: &str) {
        let Some(a) = self.aba() else { return };
        let papel = a.medindo.pontos.take().map(|(pagina, pontos)| Medida { pagina, indice: 0, tipo: Tipo::Distancia, pontos, escala: 1.0 }.comprimento());
        match (ler_comprimento(s), papel.filter(|p| *p > 0.0)) {
            (Some(real), Some(papel)) => {
                a.medindo.calibrar = false;
                let e = redonda(real / papel);
                self.avisar(format!("Escala {}", escala_escrita(e)));
                self.por_escala(e);
            }
            _ => self.avisar("Escreva a medida assim: 3,50 m. Marque a distância de novo."),
        }
    }

    // ---------- Comandos ----------

    pub fn agir_no_medir(&mut self, m: Medir) {
        let (v, duas) = (self.vista(), self.pref.duas);
        let Some(a) = self.aba() else { return };
        match m {
            Medir::EscolherEscala => {
                let atual = a.escala;
                let por = |e: f32| (escala_escrita(e), atual == Some(e), Acao::Medir(Medir::PorEscala(e)));
                let mut itens: Vec<_> = ESCALAS.into_iter().map(por).collect();
                itens.extend([
                    ("Tamanho do papel (1:1)".to_string(), atual == Some(1.0), Acao::Medir(Medir::PorEscala(1.0))),
                    (String::new(), false, Acao::Nada),
                    ("Outra escala…".into(), false, Acao::Medir(Medir::OutraEscala)),
                    ("Tirar de uma distância conhecida…".into(), false, Acao::Medir(Medir::Calibrar)),
                ]);
                self.abrir_lista(&Acao::Medir(m), itens);
            }
            Medir::PorEscala(e) => self.por_escala(e),
            Medir::OutraEscala => self.perguntar("Escala do desenho", "A que está escrita no carimbo da prancha. Exemplo: 1:75.", Uso::Escala),
            Medir::Calibrar => {
                a.ferramenta = Some(Ferramenta::Medir(Tipo::Distancia));
                a.medindo = Medindo { calibrar: true, ..Default::default() };
            }
            Medir::Refazer => {
                self.dialogo = None;
                if let Some(a) = self.aba()
                    && let Some(e) = a.escala
                {
                    a.pedir(Pedido::Escala(e));
                }
            }
            Medir::Prender => self.prende = !self.prende,
            Medir::Terminar => self.terminar_medida(),
            Medir::Escolher(n) => {
                let Some(m) = a.medidas.get(n).cloned() else { return };
                let ponta = |f: fn(f32, f32) -> f32, v: fn(&(f32, f32)) -> f32| m.pontos.iter().map(v).reduce(f).unwrap_or(0.0);
                let (x, y) = (ponta(f32::min, |p| p.0), ponta(f32::min, |p| p.1));
                let q = r(x, y, ponta(f32::max, |p| p.0) - x, ponta(f32::max, |p| p.1) - y);
                a.largar_medida();
                (a.ferramenta, a.anotacao) = (None, Some((m.pagina, m.indice, q)));
                let (cx, cy) = m.lugar_do_valor();
                a.mostrar(m.pagina, cx, cy, &v, duas);
            }
            // Abre antes um diálogo do Windows
            Medir::Exportar => {}
        }
    }

    pub fn nome_da_tabela(&mut self) -> Option<PathBuf> {
        let a = self.aba().filter(|a| !a.medidas.is_empty())?;
        Some(a.caminho.with_file_name(format!("{} - medidas.csv", sem_extensao(&nome(&a.caminho)))))
    }

    pub fn exportar_para(&mut self, p: &Path) {
        let Some(a) = self.aba() else { return };
        match std::fs::write(p, medidas::csv(&a.medidas)) {
            Ok(()) => self.avisar(format!("Criado {}", nome(p))),
            Err(e) => self.dizer("Não foi possível criar a tabela", format!("{e}. Ela pode estar aberta em outro programa."), vec![("Fechar", Acao::Voltar)]),
        }
    }

    // ---------- Desenho ----------

    /// Quanto da direita a lista de medidas ocupa.
    pub fn largura_lateral(&self) -> f32 {
        if self.grupo == Some(Grupo::Medir) && self.tem_opcoes() && self.tamanho().0 >= CABE { LATERAL } else { 0.0 }
    }

    pub fn pintar_grupo_medir(&mut self, i: usize, a: R) {
        let cy = a.cy();
        let tipos = [Tipo::Distancia, Tipo::Perimetro, Tipo::Area];
        let escala = self.abas[i].escala.map_or("Escolher escala".to_string(), |e| format!("Escala {}", escala_escrita(e)));
        let (usa, linhas, tabela) = (self.abas[i].tipo_da_medida(), "Prender nas linhas", "Exportar CSV");
        // Falta de largura tira primeiro o texto dos comandos da direita, depois o dos outros
        let um = |s: &str, curto: bool| if curto { 32.0 } else { self.largura_botao(s, true) };
        let largura = |curto: bool, fim: bool| {
            tipos.iter().map(|t| um(t.nome(), curto) + 2.0).sum::<f32>() + self.tela.largura(&escala, NORMAL, 14.0) + 44.0 + um(linhas, fim) + um(tabela, fim) + 60.0
        };
        let (curto, fim) = if largura(false, false) <= a.w { (false, false) } else { (largura(false, true) > a.w, true) };
        let mut x = a.x + 6.0;
        for t in tipos {
            let e = if usa == Some(t) { Estilo::Escolhido } else { Estilo::Simples };
            x += self.botao(x, cy - 16.0, 32.0, if curto { "" } else { t.nome() }, Some(icone(t)), e, Acao::Usar(Ferramenta::Medir(t)), if curto { t.nome() } else { "" }) + 2.0;
        }
        x = self.divisa(x - 2.0, cy) + 2.0;
        x += self.opcao(x, cy, &escala, Acao::Medir(Medir::EscolherEscala), "A escala do desenho") + 2.0;
        x = self.divisa(x - 2.0, cy);
        let e = if self.prende { Estilo::Ligado } else { Estilo::Simples };
        self.botao(x, cy - 16.0, 32.0, if fim { "" } else { linhas }, Some(Icone::Prender), e, Acao::Medir(Medir::Prender), "O ponto vai para o canto ou a linha mais perto");
        let s = if fim { "" } else { tabela };
        let e = if self.abas[i].medidas.is_empty() { Estilo::Desligado } else { Estilo::Simples };
        let w = if fim { 32.0 } else { self.largura_botao(s, true) };
        self.botao(a.dir() - 6.0 - w, cy - 16.0, 32.0, s, Some(Icone::Exportar), e, Acao::Medir(Medir::Exportar), "Uma tabela das medidas, para o Excel");
    }

    /// O que fazer agora, para a barra de baixo.
    pub fn dica_do_medir(&self, i: usize) -> Option<&'static str> {
        let a = &self.abas[i];
        let t = a.tipo_da_medida()?;
        let n = a.medindo.pontos.as_ref().map_or(0, |p| p.1.len());
        Some(match (t, n) {
            (_, 0) if a.medindo.calibrar => "Clique no começo de uma distância que você conhece",
            (Tipo::Distancia, 0) => "Clique no começo da distância",
            (Tipo::Distancia, _) => "Clique no fim. Shift mantém a linha reta",
            (_, 0) => "Clique no primeiro canto",
            (Tipo::Area, 3..) => "Enter ou um clique no primeiro canto fecha a área. Backspace tira o último ponto",
            (Tipo::Perimetro, 2..) => "Enter ou um clique duplo termina. Backspace tira o último ponto",
            _ => "Clique no próximo canto. Shift mantém a linha reta",
        })
    }

    /// A medida sendo marcada, com o valor de agora.
    pub fn pintar_medindo(&mut self, i: usize, visiveis: &[(usize, R)]) {
        let a = &self.abas[i];
        if a.tipo_da_medida().is_none() {
            return;
        }
        let k = a.zoom * PONTO;
        let (mira, medida, calibrar) = (a.medindo.mira, a.em_curso(), a.medindo.calibrar);
        let onde = |p: usize| visiveis.iter().find(|q| q.0 == p).map(|q| q.1);
        if let Some(m) = &medida
            && let Some(q) = onde(m.pagina)
        {
            let l: Vec<_> = m.pontos.iter().map(|p| (q.x + p.0 * k, q.y + p.1 * k)).collect();
            self.tela.traco(&l, 2.0, AZUL);
            if m.tipo == Tipo::Area && l.len() > 2 {
                self.tela.traco(&[l[l.len() - 1], l[0]], 1.0, AZUL);
            }
            for p in &l {
                self.tela.redondo(r(p.0 - 5.0, p.1 - 5.0, 10.0, 10.0), 5.0, AZUL);
                self.tela.redondo(r(p.0 - 3.0, p.1 - 3.0, 6.0, 6.0), 3.0, 0xFFFFFF);
            }
            let total = m.comprimento();
            if total > 0.0 && !calibrar {
                let s = if m.tipo == Tipo::Area && l.len() > 2 { m.valor() } else { comprimento(total) };
                let p = l[l.len() - 1];
                let b = r(p.0 + 14.0, p.1 + 14.0, self.tela.largura(&s, FORTE, 14.0) + 16.0, 26.0);
                self.tela.redondo(b, RAIO, AZUL);
                self.tela.escrever(&s, b.cx(), b.cy(), FORTE, 14.0, 0xFFFFFF, Lado::Centro);
            }
        }
        // Um quadrado mostra que o ponto está preso no desenho
        if let Some(m) = mira.filter(|m| m.presa)
            && let Some(q) = onde(m.pagina)
        {
            self.tela.moldura(r(q.x + m.ponto.0 * k - 7.0, q.y + m.ponto.1 * k - 7.0, 14.0, 14.0), 2.0, 0xE8590C);
        }
    }

    pub fn altura_das_medidas(&self, i: usize) -> f32 {
        52.0 + self.abas[i].medidas.len() as f32 * 56.0
    }

    /// A lista das medidas, à direita.
    pub fn pintar_medidas(&mut self, i: usize, m: R) {
        let t = self.tela.tema;
        self.tela.cheio(r(m.x, m.y, 1.0, m.h), t.linha);
        let l = self.abas[i].medidas.clone();
        if l.is_empty() {
            self.tela.escrever("Medidas", m.x + 16.0, m.y + 28.0, FORTE, 14.0, t.texto, Lado::Esquerda);
            let s = "Escolha Distância, Perímetro ou Área e clique nos pontos do desenho.";
            self.tela.paragrafo(s, m.x + 16.0, m.y + 48.0, m.w - 32.0, NORMAL, 14.0, t.apagado, true);
            return;
        }
        self.tela.recortar(m);
        let topo = m.y - self.abas[i].rolagem_medidas;
        self.tela.escrever("Medidas", m.x + 16.0, topo + 28.0, FORTE, 14.0, t.texto, Lado::Esquerda);
        for (n, (x, nome)) in l.iter().zip(medidas::nomes(&l)).enumerate() {
            let a = r(m.x + 8.0, topo + 48.0 + n as f32 * 56.0, m.w - 16.0, 52.0);
            if !a.cruza(&m) {
                continue;
            }
            if self.abas[i].e_a_escolhida(x) || self.passa(&a) {
                self.tela.redondo(a, RAIO, t.alto);
            }
            self.tela.icone(icone(x.tipo), a.x + 20.0, a.cy(), 20.0, t.primaria);
            let v = x.valor();
            self.tela.escrever(&v, a.dir() - 10.0, a.cy(), FORTE, 14.0, t.texto, Lado::Direita);
            let cabe = a.w - 50.0 - self.tela.largura(&v, FORTE, 14.0) - 14.0;
            let sub = if x.tipo == Tipo::Area { format!("Perímetro {}", comprimento(x.comprimento())) } else { format!("Página {}", x.pagina + 1) };
            for (s, cy, tam, c) in [(nome, a.cy() - 9.0, 14.0, t.texto), (sub, a.cy() + 10.0, 12.0, t.apagado)] {
                self.tela.escrever(&self.tela.cabe(&s, NORMAL, tam, cabe), a.x + 40.0, cy, NORMAL, tam, c, Lado::Esquerda);
            }
            self.area(crate::pintura::cortado(a, &m), Acao::Medir(Medir::Escolher(n)), "");
        }
        fltk::draw::pop_clip();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_o_que_a_pessoa_escreve() {
        for (s, v) in [("3,50", 3.5), ("3.5 m", 3.5), ("350 cm", 3.5), ("3500mm", 3.5), ("1.250,5", 1250.5), (" 2 KM ", 2000.0)] {
            assert!((ler_comprimento(s).unwrap() - v).abs() < 1e-9, "{s}");
        }
        for s in ["", "abc", "0", "-3", "3 pés"] {
            assert_eq!(ler_comprimento(s), None, "{s}");
        }
        assert_eq!((ler_escala("1:75"), ler_escala("1/50"), ler_escala(" 100 "), ler_escala("2:1")), (Some(75.0), Some(50.0), Some(100.0), Some(0.5)));
        assert_eq!((redonda(99.99), redonda(47.3), redonda(0.5)), (100.0, 47.3, 0.5));
        assert_eq!((ler_escala("1:"), ler_escala("0:5"), ler_escala("x")), (None, None, None));
    }
}
