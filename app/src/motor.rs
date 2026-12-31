// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! A thread de cada documento. A janela manda pedidos e recebe respostas, e nunca espera o MuPDF.

use std::ops::Range;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};

use nucleo::comentarios::{Comentario, Forma, Traco, Trechos};
use nucleo::editor::{Campo, Cor, Editor};
use nucleo::folhas::Numeracao;
use nucleo::leitor::{Aberto, Destino, abrir, links, lista, recorte};
use nucleo::medidas::{Medida, Tipo};
use nucleo::mupdf::{DisplayList, Rect};
use nucleo::pdf::{Acerto, ItemSumario, letras, sumario, tamanhos};
use nucleo::selecao::TextoDaPagina;
use nucleo::{Erro, Imagem, conversor};

/// Um desenho que a janela quer ver.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Querer {
    Folha { pagina: usize, escala: f32 },
    /// Um pedaço de uma página grande demais para caber inteira na memória.
    Detalhe { pagina: usize, escala: f32, area: [i32; 4] },
    Miniatura { pagina: usize, escala: f32 },
}

pub enum Pedido {
    /// Há desenhos novos na lista.
    Acordar,
    /// O texto, os links e os campos da página.
    Conteudo(usize),
    /// [vez] diz a qual busca a resposta pertence.
    Buscar { vez: u64, texto: String },
    Marcar { traco: Traco, pagina: usize, faixas: Vec<[f32; 8]>, cor: Cor },
    Tinta { pagina: usize, traco: Vec<(f32, f32)>, cor: Cor, espessura: f32 },
    Texto { pagina: usize, x: f32, y: f32, texto: String, cor: Cor, tamanho: f32 },
    Nota { pagina: usize, x: f32, y: f32, texto: String, cor: Cor },
    Forma { pagina: usize, forma: Forma, de: (f32, f32), ate: (f32, f32), cor: Cor, espessura: f32 },
    /// Troca o que está escrito numa anotação.
    Comentar { pagina: usize, indice: usize, texto: String },
    Imagem { pagina: usize, png: Vec<u8>, area: [f32; 4] },
    Tocar { pagina: usize, x: f32, y: f32 },
    Preencher { pagina: usize, x: f32, y: f32, valor: String },
    Apagar { pagina: usize, indice: usize },
    Desfazer,
    Refazer,
    /// Com [por_cima], salva mesmo que outro programa tenha mudado o arquivo.
    Salvar { por_cima: bool },
    SalvarComo(PathBuf),
    Tarjar { areas: Vec<(usize, [f32; 4])>, destino: PathBuf },
    Folhas(Mudanca),
    CopiarFolhas { paginas: Vec<usize>, cortar: bool },
    Extrair { paginas: Vec<usize>, destino: PathBuf },
    Medir { pagina: usize, tipo: Tipo, pontos: Vec<(f32, f32)>, escala: f32 },
    /// Refaz todas as medidas nesta escala.
    Escala(f32),
    /// Os traços do desenho da página, para as medidas se prenderem.
    Linhas(usize),
    /// Desenha uma página para a impressora. [lado] é o tamanho maior, em pontos da imagem.
    Imprimir { pagina: usize, lado: f32, volta: Sender<Result<Imagem, Erro>> },
}

/// Uma mudança nas páginas do documento.
pub enum Mudanca {
    Girar(Vec<usize>, i32),
    Excluir(Vec<usize>),
    /// As páginas nesta ordem, e as que ficam escolhidas depois.
    Ordenar { ordem: Vec<usize>, escolher: Option<Range<usize>> },
    Duplicar(Vec<usize>),
    EmBranco(usize),
    Inserir { arquivo: PathBuf, onde: usize },
    Substituir { paginas: Vec<usize>, arquivo: PathBuf },
    Colar { folhas: Arc<Vec<u8>>, onde: usize },
    Numerar(Vec<usize>, Numeracao),
    Cortar(Vec<usize>, [f32; 4]),
}

/// Que páginas ficam escolhidas depois de uma mudança nelas.
#[derive(Debug, Clone, PartialEq)]
pub enum Depois {
    AsMesmas,
    Nenhuma,
    Estas(Range<usize>),
}

/// O que há sob o ponto tocado.
pub enum Tocado {
    Nada,
    Campo(Campo),
    /// [area] é esquerda, alto, direita e baixo.
    Anotacao { indice: usize, area: [f32; 4] },
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Situacao {
    /// Muda a cada edição: um desenho de uma versão antiga precisa ser refeito.
    pub versao: u64,
    pub alterado: bool,
    pub pode_desfazer: bool,
    pub pode_refazer: bool,
}

pub struct Conteudo {
    pub pagina: usize,
    pub versao: u64,
    pub texto: TextoDaPagina,
    pub links: Vec<([f32; 4], Destino)>,
    pub campos: Vec<[f32; 4]>,
}

pub enum Resposta {
    Abriu { tamanhos: Vec<(f32, f32)>, sumario: Vec<ItemSumario>, pdf: bool },
    NaoAbriu(Erro),
    Desenho { querer: Querer, versao: u64, imagem: Imagem },
    Conteudo(Conteudo),
    Achados { vez: u64, acertos: Vec<Acerto>, fim: bool },
    Mudou(Situacao),
    /// O número, a ordem ou o tamanho das páginas mudou.
    Folhas { tamanhos: Vec<(f32, f32)>, sumario: Vec<ItemSumario>, depois: Depois, situacao: Situacao },
    Medidas(Vec<Medida>),
    Comentarios(Vec<Comentario>),
    Linhas(usize, Vec<[f32; 4]>),
    Copiou { folhas: Vec<u8>, paginas: Vec<usize>, cortar: bool },
    Extraiu(Result<PathBuf, Erro>),
    Tocado { pagina: usize, x: f32, y: f32, o_que: Tocado },
    Salvou(PathBuf),
    /// Outro programa mexeu no arquivo.
    MudouNoDisco,
    NaoSalvou(Erro),
    Tarjou(Result<PathBuf, Erro>),
    Falhou(Erro),
    /// Tamanho em bytes de um dos recentes.
    Tamanho(PathBuf, u64),
}

/// O lado da janela. Quando é solto, a thread termina sozinha.
pub struct Motor {
    pedidos: Sender<Pedido>,
    fila: Arc<Mutex<Vec<Querer>>>,
}

impl Motor {
    /// Abre o arquivo numa thread nova. [avisar] recebe as respostas, fora da thread da janela.
    pub fn abrir(caminho: PathBuf, senha: String, folhas: bool, avisar: impl Fn(Resposta) + Send + 'static) -> Motor {
        let (pedidos, recebe) = channel();
        let fila = Arc::new(Mutex::new(Vec::new()));
        let f = fila.clone();
        let r = std::thread::Builder::new().name("documento".into()).stack_size(32 << 20).spawn(move || {
            let avisar = Arc::new(avisar);
            let a = avisar.clone();
            let feito = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                let aberto = if folhas { conversor::folhas(&caminho).map(Aberto::Outro) } else { abrir(&caminho, &senha) };
                match aberto.and_then(|d| Oficina::nova(d, f, &*a)) {
                    Ok(mut o) => o.trabalhar(&recebe),
                    Err(e) => a(Resposta::NaoAbriu(e)),
                }
            }));
            if feito.is_err() {
                avisar(Resposta::NaoAbriu(Erro::Falhou("este arquivo não pôde ser lido até o fim".into())));
            }
        });
        if let Err(e) = r {
            eprintln!("a thread do documento não começou: {e}");
        }
        Motor { pedidos, fila }
    }

    pub fn pedir(&self, p: Pedido) {
        let _ = self.pedidos.send(p);
    }

    /// Troca a lista de desenhos: o que a janela não quer mais deixa de ser feito.
    pub fn querer(&self, l: Vec<Querer>) {
        if let Ok(mut f) = self.fila.lock()
            && *f != l
        {
            *f = l;
            drop(f);
            self.pedir(Pedido::Acordar);
        }
    }
}

struct Oficina<'a> {
    doc: Aberto,
    fila: Arc<Mutex<Vec<Querer>>>,
    avisar: &'a dyn Fn(Resposta),
    versao: u64,
    /// As últimas páginas lidas, prontas para desenhar em outro tamanho.
    listas: Vec<(usize, u64, DisplayList)>,
    busca: Option<(u64, String, usize)>,
    paginas: usize,
    /// As que a janela já conhece.
    medidas: Vec<Medida>,
    comentarios: Vec<Comentario>,
    lidos: Trechos,
}

fn retangulo(a: [f32; 4]) -> Rect {
    Rect::new(a[0], a[1], a[2], a[3])
}

fn cantos(r: Rect) -> [f32; 4] {
    [r.x0, r.y0, r.x1, r.y1]
}

impl<'a> Oficina<'a> {
    fn nova(doc: Aberto, fila: Arc<Mutex<Vec<Querer>>>, avisar: &'a dyn Fn(Resposta)) -> Result<Self, Erro> {
        let t = tamanhos(&doc)?;
        let paginas = t.len();
        avisar(Resposta::Abriu { tamanhos: t, sumario: sumario(&doc), pdf: matches!(doc, Aberto::Pdf(_)) });
        let mut o = Oficina { doc, fila, avisar, versao: 0, listas: Vec::new(), busca: None, paginas, medidas: Vec::new(), comentarios: Vec::new(), lidos: Trechos::new() };
        o.contar_anotacoes();
        Ok(o)
    }

    fn trabalhar(&mut self, recebe: &Receiver<Pedido>) {
        loop {
            match recebe.try_recv() {
                Ok(p) => {
                    self.atender(p);
                    continue;
                }
                Err(TryRecvError::Disconnected) => return,
                Err(TryRecvError::Empty) => {}
            }
            let proximo = self.fila.lock().ok().and_then(|mut f| (!f.is_empty()).then(|| f.remove(0)));
            if let Some(q) = proximo {
                // Uma página estragada fica em branco e não impede as outras
                if let Ok(imagem) = self.desenhar(q) {
                    (self.avisar)(Resposta::Desenho { querer: q, versao: self.versao, imagem });
                }
            } else if self.busca.is_some() {
                self.buscar_uma();
            } else {
                match recebe.recv() {
                    Ok(p) => self.atender(p),
                    Err(_) => return,
                }
            }
        }
    }

    fn lista(&mut self, pagina: usize) -> Result<&DisplayList, Erro> {
        let i = match self.listas.iter().position(|l| l.0 == pagina && l.1 == self.versao) {
            Some(i) => i,
            None => {
                let l = lista(&self.doc, pagina)?;
                let v = self.versao;
                self.listas.retain(|l| l.1 == v);
                if self.listas.len() >= 6 {
                    self.listas.remove(0);
                }
                self.listas.push((pagina, v, l));
                self.listas.len() - 1
            }
        };
        Ok(&self.listas[i].2)
    }

    fn inteira(&mut self, pagina: usize, escala: f32) -> Result<Imagem, Erro> {
        let b = self.doc.load_page(pagina as i32)?.bounds()?;
        let area = [
            (b.x0 * escala).round() as i32,
            (b.y0 * escala).round() as i32,
            (b.width() * escala).round() as i32,
            (b.height() * escala).round() as i32,
        ];
        recorte(self.lista(pagina)?, escala, area)
    }

    fn desenhar(&mut self, q: Querer) -> Result<Imagem, Erro> {
        match q {
            Querer::Folha { pagina, escala } | Querer::Miniatura { pagina, escala } => self.inteira(pagina, escala),
            Querer::Detalhe { pagina, escala, area } => recorte(self.lista(pagina)?, escala, area),
        }
    }

    fn buscar_uma(&mut self) {
        let Some((vez, texto, i)) = &mut self.busca else { return };
        let (vez, i_agora) = (*vez, *i);
        *i += 1;
        let fim = *i >= self.paginas;
        let acertos = match letras(&self.doc, i_agora as i32) {
            Ok(t) => t.buscar(texto).into_iter().map(|x| Acerto { pagina: i_agora, faixas: t.faixas(x) }).collect(),
            Err(_) => Vec::new(),
        };
        if fim {
            self.busca = None;
        }
        if fim || !acertos.is_empty() {
            (self.avisar)(Resposta::Achados { vez, acertos, fim });
        }
    }

    fn conteudo(&self, pagina: usize) -> Result<Conteudo, Erro> {
        let campos = match &self.doc {
            Aberto::Pdf(e) => e.campos(pagina).unwrap_or_default().into_iter().map(cantos).collect(),
            Aberto::Outro(_) => Vec::new(),
        };
        Ok(Conteudo {
            pagina,
            versao: self.versao,
            texto: letras(&self.doc, pagina as i32)?,
            links: links(&self.doc, pagina).unwrap_or_default(),
            campos,
        })
    }

    /// Faz uma mudança e conta à janela como o documento ficou.
    fn mudar(&mut self, f: impl FnOnce(&mut Editor) -> Result<(), Erro>) {
        let Aberto::Pdf(e) = &mut self.doc else { return };
        let r = f(e);
        self.versao += 1;
        self.contar(Depois::Nenhuma);
        if let Err(e) = r {
            (self.avisar)(Resposta::Falhou(e));
        }
    }

    fn mudar_folhas(&mut self, m: Mudanca) {
        let Aberto::Pdf(e) = &mut self.doc else { return };
        let depois_de = |l: &[usize]| l.iter().max().map_or(0, |p| p + 1);
        let r = match m {
            Mudanca::Girar(l, g) => e.girar(&l, g).map(|_| Depois::AsMesmas),
            Mudanca::Excluir(l) => e.excluir(&l).map(|_| Depois::Nenhuma),
            Mudanca::Ordenar { ordem, escolher } => e.ordenar(&ordem).map(|_| escolher.map_or(Depois::AsMesmas, Depois::Estas)),
            Mudanca::Duplicar(l) => {
                let onde = depois_de(&l);
                e.copiar_folhas(&l).and_then(|c| e.colar_folhas(&c, onde)).map(|n| Depois::Estas(onde..onde + n))
            }
            Mudanca::EmBranco(onde) => e.inserir_em_branco(onde).map(|_| Depois::Estas(onde..onde + 1)),
            Mudanca::Inserir { arquivo, onde } => e.inserir_arquivo(&arquivo, onde).map(|n| Depois::Estas(onde..onde + n)),
            Mudanca::Substituir { paginas, arquivo } => e.substituir_folhas(&paginas, &arquivo).map(|(de, n)| Depois::Estas(de..de + n)),
            Mudanca::Colar { folhas, onde } => e.colar_folhas(&folhas, onde).map(|n| Depois::Estas(onde..onde + n)),
            Mudanca::Numerar(l, como) => e.numerar(&l, &como).map(|_| Depois::AsMesmas),
            Mudanca::Cortar(l, faixas) => e.cortar(&l, faixas).map(|_| Depois::AsMesmas),
        };
        self.versao += 1;
        match r {
            Ok(d) => self.contar(d),
            Err(e) => {
                self.contar(Depois::AsMesmas);
                (self.avisar)(Resposta::Falhou(e));
            }
        }
    }

    fn contar(&mut self, depois: Depois) {
        let Aberto::Pdf(e) = &mut self.doc else { return };
        let situacao =
            Situacao { versao: self.versao, alterado: e.alterado(), pode_desfazer: e.pode_desfazer(), pode_refazer: e.pode_refazer() };
        if e.folhas_mudaram()
            && let Ok(t) = tamanhos(e)
        {
            // Uma busca em andamento contaria as páginas de antes
            (self.paginas, self.busca) = (t.len(), None);
            self.lidos.clear();
            (self.avisar)(Resposta::Folhas { tamanhos: t, sumario: sumario(e), depois, situacao });
        } else {
            (self.avisar)(Resposta::Mudou(situacao));
        }
        self.contar_anotacoes();
    }

    fn contar_anotacoes(&mut self) {
        let Aberto::Pdf(e) = &self.doc else { return };
        if let Ok(l) = e.comentarios(&mut self.lidos)
            && l != self.comentarios
        {
            self.comentarios = l.clone();
            (self.avisar)(Resposta::Comentarios(l));
        }
        if let Ok(l) = e.medidas()
            && l != self.medidas
        {
            self.medidas = l.clone();
            (self.avisar)(Resposta::Medidas(l));
        }
    }

    fn tocar(&mut self, pagina: usize, x: f32, y: f32) -> Result<Tocado, Erro> {
        let Aberto::Pdf(e) = &mut self.doc else { return Ok(Tocado::Nada) };
        if let Some(c) = e.tocar_campo(pagina, x, y)? {
            if c == Campo::Alternado {
                self.versao += 1;
                self.contar(Depois::Nenhuma);
            }
            return Ok(Tocado::Campo(c));
        }
        let Some(indice) = e.anotacao_em(pagina, x, y)? else { return Ok(Tocado::Nada) };
        Ok(e.caixa_da_anotacao(pagina, indice)?.map_or(Tocado::Nada, |r| Tocado::Anotacao { indice, area: cantos(r) }))
    }

    fn salvar(&mut self, f: impl FnOnce(&mut Editor) -> Result<(), Erro>) {
        let Aberto::Pdf(e) = &mut self.doc else { return };
        let r = match f(e) {
            Ok(()) => Resposta::Salvou(e.caminho.clone()),
            Err(x) => Resposta::NaoSalvou(x),
        };
        self.contar(Depois::AsMesmas);
        (self.avisar)(r);
    }

    fn atender(&mut self, p: Pedido) {
        match p {
            Pedido::Acordar => {}
            Pedido::Conteudo(i) => {
                if let Ok(c) = self.conteudo(i) {
                    (self.avisar)(Resposta::Conteudo(c));
                }
            }
            Pedido::Buscar { vez, texto } => self.busca = (!texto.trim().is_empty() && self.paginas > 0).then_some((vez, texto, 0)),
            Pedido::Marcar { traco, pagina, faixas, cor } => self.mudar(|e| e.tracar(pagina, traco, &faixas, cor)),
            Pedido::Nota { pagina, x, y, texto, cor } => self.mudar(|e| e.nota(pagina, x, y, &texto, cor)),
            Pedido::Forma { pagina, forma, de, ate, cor, espessura } => self.mudar(|e| e.forma(pagina, forma, de, ate, cor, espessura)),
            Pedido::Comentar { pagina, indice, texto } => self.mudar(|e| e.comentar(pagina, indice, &texto)),
            Pedido::Tinta { pagina, traco, cor, espessura } => self.mudar(|e| e.tinta(pagina, &[traco], cor, espessura, 1.0)),
            Pedido::Texto { pagina, x, y, texto, cor, tamanho } => self.mudar(|e| e.texto(pagina, x, y, &texto, cor, tamanho)),
            Pedido::Imagem { pagina, png, area } => self.mudar(|e| e.imagem(pagina, &png, retangulo(area))),
            Pedido::Preencher { pagina, x, y, valor } => self.mudar(|e| e.preencher_campo(pagina, x, y, &valor)),
            Pedido::Apagar { pagina, indice } => self.mudar(|e| e.apagar_anotacao(pagina, indice)),
            Pedido::Medir { pagina, tipo, pontos, escala } => self.mudar(|e| e.medir(pagina, tipo, &pontos, escala)),
            Pedido::Escala(k) => self.mudar(|e| e.trocar_escala(k)),
            Pedido::Linhas(p) => {
                if let Aberto::Pdf(e) = &self.doc {
                    // Sem as linhas, os pontos só não se prendem
                    (self.avisar)(Resposta::Linhas(p, e.linhas(p).unwrap_or_default()));
                }
            }
            Pedido::Desfazer => self.mudar(Editor::desfazer),
            Pedido::Refazer => self.mudar(Editor::refazer),
            Pedido::Tocar { pagina, x, y } => match self.tocar(pagina, x, y) {
                Ok(o_que) => (self.avisar)(Resposta::Tocado { pagina, x, y, o_que }),
                Err(e) => (self.avisar)(Resposta::Falhou(e)),
            },
            Pedido::Salvar { por_cima } => {
                if !por_cima && matches!(&self.doc, Aberto::Pdf(e) if e.mudou_no_disco()) {
                    (self.avisar)(Resposta::MudouNoDisco);
                } else {
                    self.salvar(Editor::salvar);
                }
            }
            Pedido::SalvarComo(d) => self.salvar(|e| e.salvar_como(&d)),
            Pedido::Tarjar { areas, destino } => {
                if let Aberto::Pdf(e) = &self.doc {
                    let areas: Vec<_> = areas.into_iter().map(|(p, a)| (p, retangulo(a))).collect();
                    (self.avisar)(Resposta::Tarjou(e.tarjado(&areas, &destino)));
                }
            }
            Pedido::Folhas(m) => self.mudar_folhas(m),
            Pedido::CopiarFolhas { paginas, cortar } => {
                if let Aberto::Pdf(e) = &self.doc {
                    (self.avisar)(match e.copiar_folhas(&paginas) {
                        Ok(folhas) => Resposta::Copiou { folhas, paginas, cortar },
                        Err(e) => Resposta::Falhou(e),
                    });
                }
            }
            Pedido::Extrair { paginas, destino } => {
                if let Aberto::Pdf(e) = &self.doc {
                    (self.avisar)(Resposta::Extraiu(e.extrair_folhas(&paginas, &destino)));
                }
            }
            Pedido::Imprimir { pagina, lado, volta } => {
                let r = tamanho(&self.doc, pagina).and_then(|(w, h)| self.inteira(pagina, lado / w.max(h)));
                let _ = volta.send(r);
            }
        }
    }
}

fn tamanho(d: &Aberto, pagina: usize) -> Result<(f32, f32), Erro> {
    let b = d.load_page(pagina as i32)?.bounds()?;
    Ok((b.width().max(1.0), b.height().max(1.0)))
}
