// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O Conversor e as ferramentas: a lista de arquivos, as opções e a thread que faz o trabalho.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::Local;
use fltk::image::RgbImage;
use nucleo::arquivo::{livre, nome, sem_extensao, tamanho_legivel};
use nucleo::conv::formatos::{Fmt, Origem, alvos_comuns, extensao, origem, usa_dpi, usa_ocr};
use nucleo::conversor::{Etapa, Opcoes, converter, pdf_com_texto};
use nucleo::ferramentas::{
    EM_BRANCO, comprimir, em_branco, extrair, imagens_para_pdf, juntar, ler_intervalos, organizar, por_senha, problema_da_senha, separar, tirar_senha,
};
use nucleo::comparar::{Diferenca, comparar};
use nucleo::escrita::{Cabecalho, Conteudo, Escrita, Marca, escrever};
use nucleo::limpeza::{Limpar, limpar};
use nucleo::reconhecer::Motores;
use nucleo::renomear::{CAMPOS, Letras, ParaRenomear, Proposta, Regras, Renomeados, Separar, aplicar, data_no_nome, desfazer, erro_regex, ocupados, propor};
use nucleo::{Erro, imagem, metadados};
use guardado::icones::Icone;

use crate::aba::Aba;
use crate::janela::Acao;
use crate::tela::R;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Qual {
    Converter,
    Juntar,
    Dividir,
    Organizar,
    Comprimir,
    Fotos,
    Ler,
    Assinar,
    Formulario,
    Senha,
    Tarjar,
    Renomear,
    EmBranco,
    /// Do que está na área de transferência.
    Copiado,
    Inserir,
    Numerar,
    Cortar,
    Comentar,
    Medir,
    Comparar,
    /// Marca-d'água.
    Marca,
    /// Cabeçalho e rodapé.
    Cabecalho,
    /// Limpar dados ocultos.
    Ocultos,
}

/// O tamanho das folhas de um PDF em branco, em milímetros.
const PAPEIS: [(&str, f32, f32); 5] = [("A4", 210.0, 297.0), ("A3", 297.0, 420.0), ("A5", 148.0, 210.0), ("Carta", 215.9, 279.4), ("Ofício", 215.9, 355.6)];

impl Qual {
    pub fn titulo(self) -> &'static str {
        match self {
            Qual::Converter => "Conversor",
            Qual::Juntar => "Juntar",
            Qual::Dividir => "Dividir",
            Qual::Organizar => "Organizar páginas",
            Qual::Comprimir => "Comprimir",
            Qual::Fotos => "Juntar fotos em PDF",
            Qual::Ler => "Reconhecer texto",
            Qual::Assinar => "Assinar",
            Qual::Formulario => "Preencher formulário",
            Qual::Senha => "Pôr ou tirar senha",
            Qual::Tarjar => "Tarjar trechos",
            Qual::Renomear => "Renomear arquivos",
            Qual::EmBranco => "PDF em branco",
            Qual::Copiado => "PDF da área de transferência",
            Qual::Inserir => "Inserir ou substituir",
            Qual::Numerar => "Numerar páginas",
            Qual::Cortar => "Cortar margens",
            Qual::Comentar => "Comentar",
            Qual::Medir => "Medir",
            Qual::Comparar => "Comparar versões",
            Qual::Marca => "Marca-d'água",
            Qual::Cabecalho => "Cabeçalho e rodapé",
            Qual::Ocultos => "Limpar dados ocultos",
        }
    }

    /// O nome no cartão. Em Criar PDF, o título do grupo já diz o resto.
    pub fn no_cartao(self) -> &'static str {
        match self {
            Qual::EmBranco => "Em branco",
            Qual::Copiado => "Da área de transferência",
            Qual::Fotos => "De fotos",
            q => q.titulo(),
        }
    }

    pub fn descricao(self) -> &'static str {
        match self {
            Qual::Converter => "Os originais não mudam. Cada conversão gera um arquivo novo.",
            Qual::Juntar => "Vários PDFs num só, na ordem que você quiser",
            Qual::Dividir => "Por intervalo ou uma página por arquivo",
            Qual::Organizar => "Mudar a ordem, girar e excluir",
            Qual::Comprimir => "Diminuir o tamanho do arquivo",
            Qual::Fotos => "JPEG, PNG, HEIC e outras",
            Qual::Ler => "Pesquisar e copiar em páginas digitalizadas",
            Qual::Assinar => "Desenhar ou importar a assinatura",
            Qual::Formulario => "Campos, caixas e listas",
            Qual::Senha => "Proteger um PDF, ou fazer uma cópia sem a senha",
            Qual::Tarjar => "Apagar de vez um trecho do arquivo",
            Qual::Renomear => "Trocar o nome de muitos arquivos de uma vez",
            Qual::EmBranco => "Escolha o tamanho e o número de páginas",
            Qual::Copiado => "Imagem ou texto que você copiou",
            Qual::Inserir => "Páginas em branco ou de outro arquivo",
            Qual::Numerar => "Posição, formato e número inicial",
            Qual::Cortar => "Em uma página ou no documento todo",
            Qual::Comentar => "Notas, sublinhado, riscado e formas",
            Qual::Comparar => "O que mudou entre dois PDFs",
            Qual::Medir => "Distância, perímetro e área, com escala",
            Qual::Marca => "Texto ou imagem por cima das páginas",
            Qual::Cabecalho => "Texto, data e número em todas as páginas",
            Qual::Ocultos => "Autor, datas, comentários e anexos",
        }
    }

    pub fn icone(self) -> Icone {
        match self {
            Qual::Converter => Icone::Converter,
            Qual::Juntar => Icone::Juntar,
            Qual::Dividir => Icone::Dividir,
            Qual::Organizar => Icone::Organizar,
            Qual::Comprimir => Icone::Comprimir,
            Qual::Fotos => Icone::Fotos,
            Qual::Ler => Icone::Ler,
            Qual::Assinar => Icone::Assinar,
            Qual::Formulario => Icone::Formulario,
            Qual::Senha => Icone::Senha,
            Qual::Tarjar => Icone::Tarjar,
            Qual::Renomear => Icone::Renomear,
            Qual::EmBranco => Icone::EmBranco,
            Qual::Copiado => Icone::Colar,
            Qual::Inserir => Icone::DeArquivo,
            Qual::Numerar => Icone::Numerar,
            Qual::Cortar => Icone::Cortar,
            Qual::Comentar => Icone::Comentar,
            Qual::Medir => Icone::Medir,
            Qual::Comparar => Icone::Comparar,
            Qual::Marca => Icone::Marca,
            Qual::Cabecalho => Icone::Cabecalho,
            Qual::Ocultos => Icone::Vassoura,
        }
    }

    pub fn aceita(self, p: &Path) -> bool {
        let n = nome(p);
        let o = origem(&n);
        match self {
            Qual::Renomear => true,
            Qual::EmBranco | Qual::Copiado => false,
            Qual::Converter | Qual::Juntar => o.is_some(),
            Qual::Fotos => matches!(o, Some(Origem::Imagem)),
            Qual::Ler => matches!(o, Some(Origem::Imagem | Origem::Pdf)),
            _ => extensao(&n) == "pdf",
        }
    }

    /// Os tipos que a janela de escolher arquivo mostra.
    pub fn filtro(self) -> &'static str {
        match self {
            Qual::Renomear => "",
            Qual::Converter | Qual::Juntar => {
                "Arquivos que convertem\t*.{pdf,xps,oxps,epub,mobi,fb2,cbz,cbt,jpg,jpeg,png,webp,gif,bmp,tif,tiff,heic,heif,avif,svg,txt,log,md,markdown,html,htm,csv,tsv,json,srt,vtt}"
            }
            Qual::Fotos => "Imagens\t*.{jpg,jpeg,png,webp,gif,bmp,tif,tiff,heic,heif,avif}",
            Qual::Ler => "PDF e imagens\t*.{pdf,xps,jpg,jpeg,png,webp,gif,bmp,tif,tiff,heic,heif,avif}",
            _ => "PDF\t*.pdf",
        }
    }

    /// Trabalha com um arquivo de cada vez e mostra as páginas dele.
    pub fn paginas(self) -> bool {
        matches!(self, Qual::Dividir | Qual::Organizar)
    }

    /// Abre o arquivo no editor, em vez de ter uma tela própria.
    pub fn no_editor(self) -> bool {
        matches!(
            self,
            Qual::Assinar | Qual::Formulario | Qual::Tarjar | Qual::Inserir | Qual::Numerar | Qual::Cortar | Qual::Comentar | Qual::Medir
        )
    }

    /// Escreve por cima das páginas, e mostra antes como vai ficar.
    pub fn escreve(self) -> bool {
        matches!(self, Qual::Marca | Qual::Cabecalho)
    }

    /// Começa do nada, sem um arquivo.
    pub fn sem_arquivo(self) -> bool {
        matches!(self, Qual::EmBranco | Qual::Copiado)
    }
}

/// Um campo de digitar das opções.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ficha {
    Intervalos,
    Senha,
    Repetida,
    Antes,
    Novo,
    Depois,
    Inicio,
    Procurar,
    Trocar,
    Quantas,
    Marca,
    /// Um dos seis lugares: três no alto e três no pé.
    Cabecalho(usize),
}

impl Ficha {
    pub fn secreta(self) -> bool {
        matches!(self, Ficha::Senha | Ficha::Repetida)
    }
    /// Aceita os botões de Número, Data e os outros.
    fn com_dados(self) -> bool {
        matches!(self, Ficha::Antes | Ficha::Novo | Ficha::Depois | Ficha::Trocar | Ficha::Cabecalho(_))
    }
}

/// Uma escolha feita nas opções ou na lista.
#[derive(Debug, Clone, PartialEq)]
pub enum Mudar {
    Alvo(&'static str),
    Dpi(u32),
    Qualidade(u8),
    Separador(char),
    Ocr,
    Junto,
    A4,
    CadaPagina(bool),
    TirarSenha(bool),
    Regex,
    Maiusculas,
    Letras(Letras),
    Subpasta(Separar),
    Casas(usize),
    PorData(bool),
    Dado(&'static str),
    Papel(usize),
    Deitada(bool),
    Marca(&'static str),
    ComImagem(bool),
    Inclinada(bool),
    Tamanho(usize),
    Forca(usize),
    CorDaMarca(usize),
    LetraDoCabecalho(f32),
    PularCapa,
    SemDados,
    SemComentarios,
    SemAnexos,
    Tirar(usize),
    Subir(usize),
    Descer(usize),
    Limpar,
    Tocar(usize),
    Girar,
    ApagarPagina,
    Antes,
    Depois,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Estado {
    Espera,
    Andando,
    /// Os arquivos gerados e o que dizer deles.
    Pronto(Vec<PathBuf>, String),
    Falhou(String),
}

pub struct Item {
    pub caminho: PathBuf,
    pub tamanho: u64,
    pub estado: Estado,
}

/// Uma linha das opções.
pub enum Bloco {
    Titulo(String),
    Texto(String),
    Escolhas(Vec<(String, bool, Acao)>),
    Chave { titulo: &'static str, sub: &'static str, ligada: bool, acao: Acao },
    Campo { rotulo: &'static str, ficha: Ficha, dica: String, erro: Option<String> },
    Botoes(Vec<(Icone, &'static str, Acao)>),
    Linha { titulo: &'static str, sub: String, botao: &'static str, acao: Acao },
}

/// Como a primeira página do primeiro arquivo vai ficar.
#[derive(Default)]
pub struct Previa {
    pub imagem: Option<fltk::image::RgbImage>,
    pub erro: Option<String>,
    de: Option<(PathBuf, Escrita)>,
    pub andando: bool,
}

pub struct Bancada {
    pub qual: Qual,
    pub itens: Vec<Item>,
    /// Nada quer dizer a pasta de cada original.
    pub destino: Option<PathBuf>,
    /// O resultado do conjunto, quando os arquivos viram um só.
    pub conjunto: Option<Estado>,
    pub rolagem: f32,
    pub rolagem_opcoes: f32,
    pub alvo: Option<&'static str>,
    op: Opcoes,
    junto: bool,
    a4: bool,
    cada_pagina: bool,
    pub tirar: bool,
    intervalos: String,
    senha: String,
    repetida: String,
    regras: Regras,
    inicio: String,
    papel: usize,
    deitada: bool,
    quantas: String,
    limpar: Limpar,
    marca: String,
    /// O nome e os bytes da imagem escolhida.
    logo: Option<(String, Vec<u8>)>,
    com_imagem: bool,
    inclinada: bool,
    tamanho: usize,
    forca: usize,
    cor: usize,
    cabecalho: Cabecalho,
    pub previa: Previa,
    ultima: Ficha,
    para: Vec<ParaRenomear>,
    lido: bool,
    ocupados: HashSet<String>,
    pub propostas: Vec<Proposta>,
    /// O que foi renomeado e os caminhos de antes.
    pub desfazer: Option<(Renomeados, Vec<PathBuf>)>,
    pub lendo: bool,
    /// Até onde a lista e as opções rolam, medido ao desenhar.
    pub maximo: (f32, f32),
    /// O lugar de cada página na tela.
    pub celulas: Vec<R>,
    /// O documento de Dividir e Organizar.
    pub folhas: Option<Aba>,
    /// As páginas que ficam, com os quartos de volta de cada uma.
    pub ordem: Vec<(usize, usize)>,
    pub tocada: Option<usize>,
    pub giradas: HashMap<(usize, usize), RgbImage>,
}

fn plural(n: usize, um: &str, varios: &str) -> String {
    if n == 1 { format!("1 {um}") } else { format!("{n} {varios}") }
}

/// As páginas em intervalos: 1-3, 5.
fn em_intervalos(l: &[usize]) -> String {
    let mut r: Vec<(usize, usize)> = Vec::new();
    for p in l {
        match r.last_mut() {
            Some(u) if u.1 + 1 == *p => u.1 = *p,
            _ => r.push((*p, *p)),
        }
    }
    r.iter().map(|(a, b)| if a == b { format!("{}", a + 1) } else { format!("{}-{}", a + 1, b + 1) }).collect::<Vec<_>>().join(", ")
}

impl Bancada {
    pub fn nova(qual: Qual) -> Bancada {
        Bancada {
            qual,
            itens: Vec::new(),
            destino: None,
            conjunto: None,
            rolagem: 0.0,
            rolagem_opcoes: 0.0,
            alvo: None,
            op: Opcoes::default(),
            junto: false,
            a4: true,
            cada_pagina: false,
            tirar: false,
            intervalos: String::new(),
            senha: String::new(),
            repetida: String::new(),
            regras: Regras::default(),
            inicio: "1".into(),
            papel: 0,
            deitada: false,
            quantas: "1".into(),
            limpar: Limpar { dados: true, comentarios: true, anexos: true },
            marca: "RASCUNHO".into(),
            logo: None,
            com_imagem: false,
            inclinada: true,
            tamanho: 1,
            forca: 1,
            cor: 0,
            cabecalho: Cabecalho { letra: 9.0, ..Cabecalho::default() },
            previa: Previa::default(),
            ultima: if qual == Qual::Cabecalho { Ficha::Cabecalho(0) } else { Ficha::Novo },
            para: Vec::new(),
            lido: false,
            ocupados: HashSet::new(),
            propostas: Vec::new(),
            desfazer: None,
            lendo: false,
            maximo: (0.0, 0.0),
            celulas: Vec::new(),
            folhas: None,
            ordem: Vec::new(),
            tocada: None,
            giradas: HashMap::new(),
        }
    }

    pub fn alvos(&self) -> Vec<&'static Fmt> {
        alvos_comuns(&self.itens.iter().map(|i| nome(&i.caminho)).collect::<Vec<_>>())
    }

    pub fn caminhos(&self) -> Vec<PathBuf> {
        self.itens.iter().map(|i| i.caminho.clone()).collect()
    }

    /// Os arquivos da lista viram um só, e a ordem deles importa.
    pub fn num_so(&self) -> bool {
        match self.qual {
            Qual::Juntar | Qual::Fotos | Qual::Comparar => true,
            Qual::Converter => self.junto && self.alvo == Some("pdf") && self.itens.len() > 1,
            _ => false,
        }
    }

    /// Põe arquivos na lista. Devolve o que dizer à pessoa, se algum não serviu.
    pub fn acrescentar(&mut self, novos: Vec<PathBuf>) -> Option<String> {
        let (mut fora, mut entrou, mut demais) = (0, false, false);
        let (mut outra_pasta, vazia) = (false, self.itens.is_empty());
        for p in novos {
            if !p.is_file() || !self.qual.aceita(&p) {
                fora += 1;
                continue;
            }
            if self.itens.iter().any(|i| i.caminho == p) {
                continue;
            }
            if self.qual.paginas() {
                if entrou {
                    // Só um arquivo por vez: vale o primeiro
                    break;
                }
                self.itens.clear();
                self.sem_paginas();
            }
            if self.qual == Qual::Renomear && self.itens.first().is_some_and(|i| i.caminho.parent() != p.parent()) {
                outra_pasta = true;
                continue;
            }
            if self.qual == Qual::Comparar && self.itens.len() == 2 {
                demais = true;
                break;
            }
            let tamanho = std::fs::metadata(&p).map_or(0, |m| m.len());
            self.itens.push(Item { caminho: p, tamanho, estado: Estado::Espera });
            entrou = true;
        }
        if entrou {
            self.lista_mudou();
        }
        if self.qual == Qual::Comparar && vazia {
            // Soltos juntos, os dois vêm em qualquer ordem: o que foi salvo antes é a versão antiga
            self.itens.sort_by_key(|i| std::fs::metadata(&i.caminho).and_then(|m| m.modified()).ok());
        }
        if demais {
            return Some("A comparação é entre dois arquivos. Tire um da lista para trocar.".into());
        }
        if outra_pasta {
            return Some("Renomeie os arquivos de uma pasta de cada vez.".into());
        }
        (fora > 0).then(|| match self.qual {
            Qual::Converter | Qual::Juntar | Qual::Renomear => plural(fora, "arquivo não serve aqui.", "arquivos não servem aqui."),
            Qual::Fotos => "Aqui só entram imagens.".into(),
            Qual::Ler => "Aqui só entram PDFs e imagens.".into(),
            _ => "Aqui só entram PDFs.".into(),
        })
    }

    pub fn lista_mudou(&mut self) {
        self.conjunto = None;
        self.desfazer = None;
        for i in &mut self.itens {
            i.estado = Estado::Espera;
        }
        let a = self.alvos();
        if self.alvo.is_none_or(|x| !a.iter().any(|f| f.id == x)) {
            self.alvo = a.first().map(|f| f.id);
        }
        if self.qual == Qual::Renomear {
            self.para = self.itens.iter().map(|i| ParaRenomear::novo(&nome(&i.caminho))).collect();
            self.lido = false;
            let pasta = self.itens.first().and_then(|i| i.caminho.parent().map(Path::to_path_buf));
            self.ocupados = pasta.map(|p| ocupados(&p, &self.caminhos())).unwrap_or_default();
            self.refazer();
        }
        if self.qual.paginas() && self.itens.is_empty() {
            self.sem_paginas();
        }
    }

    fn sem_paginas(&mut self) {
        (self.folhas, self.tocada, self.rolagem) = (None, None, 0.0);
        self.ordem.clear();
        self.giradas.clear();
        self.intervalos.clear();
    }

    /// A senha digitada não fica guardada depois que a pessoa sai da ferramenta.
    pub fn esquecer_senha(&mut self) {
        self.senha.clear();
        self.repetida.clear();
    }

    /// Recalcula os nomes novos.
    pub fn refazer(&mut self) {
        if self.qual == Qual::Renomear {
            self.propostas = propor(&self.para, &self.regras, &self.ocupados, &Local);
        }
    }

    /// Se falta abrir os arquivos para saber a data, o título ou o autor.
    pub fn falta_ler(&self) -> bool {
        self.qual == Qual::Renomear && !self.lido && !self.itens.is_empty() && self.regras.ler_dentro()
    }

    pub fn leu(&mut self, de: &[PathBuf], l: Vec<ParaRenomear>) {
        self.lendo = false;
        if de == self.caminhos() {
            (self.para, self.lido) = (l, true);
            self.refazer();
        }
    }

    pub fn valor(&self, f: Ficha) -> &str {
        match f {
            Ficha::Intervalos => &self.intervalos,
            Ficha::Senha => &self.senha,
            Ficha::Repetida => &self.repetida,
            Ficha::Antes => &self.regras.antes,
            Ficha::Novo => &self.regras.novo,
            Ficha::Depois => &self.regras.depois,
            Ficha::Inicio => &self.inicio,
            Ficha::Procurar => &self.regras.procurar,
            Ficha::Trocar => &self.regras.trocar,
            Ficha::Quantas => &self.quantas,
            Ficha::Marca => &self.marca,
            Ficha::Cabecalho(i) => if i < 3 { &self.cabecalho.alto[i] } else { &self.cabecalho.pe[i - 3] },
        }
    }

    pub fn escrever(&mut self, f: Ficha, v: String) {
        self.limpar_resultado();
        match f {
            Ficha::Intervalos => self.intervalos = v,
            Ficha::Senha => self.senha = v,
            Ficha::Repetida => self.repetida = v,
            Ficha::Antes => self.regras.antes = v,
            Ficha::Novo => self.regras.novo = v,
            Ficha::Depois => self.regras.depois = v,
            Ficha::Inicio => {
                self.regras.inicio = v.trim().parse().ok().filter(|n| *n < 1_000_000).unwrap_or(1);
                self.inicio = v;
            }
            Ficha::Procurar => self.regras.procurar = v,
            Ficha::Trocar => self.regras.trocar = v,
            Ficha::Quantas => self.quantas = v,
            Ficha::Marca => self.marca = v,
            Ficha::Cabecalho(i) => *(if i < 3 { &mut self.cabecalho.alto[i] } else { &mut self.cabecalho.pe[i - 3] }) = v,
        }
        self.refazer();
    }

    pub fn tocou_no_campo(&mut self, f: Ficha) {
        if f.com_dados() {
            self.ultima = f;
        }
    }

    /// Mudou uma opção: o que está na tela já não é o resultado dela.
    fn limpar_resultado(&mut self) {
        self.conjunto = None;
        for i in &mut self.itens {
            i.estado = Estado::Espera;
        }
    }

    /// O tamanho de cada folha em branco, em pontos, e quantas são.
    pub fn folhas_em_branco(&self) -> ((f32, f32), Option<usize>) {
        let (_, w, h) = PAPEIS[self.papel];
        let (w, h) = (w * 72.0 / 25.4, h * 72.0 / 25.4);
        (if self.deitada { (h, w) } else { (w, h) }, self.quantas.trim().parse().ok().filter(|n| (1..=EM_BRANCO).contains(n)))
    }

    /// O que vai ser escrito em cada página.
    fn escrita(&self) -> Escrita {
        if self.qual == Qual::Cabecalho {
            return Escrita::Cabecalho(Cabecalho { data: chrono::Local::now().format("%d/%m/%Y").to_string(), ..self.cabecalho.clone() });
        }
        let conteudo = match &self.logo {
            Some(l) if self.com_imagem => Conteudo::Imagem(l.1.clone()),
            _ => Conteudo::Texto(if self.com_imagem { String::new() } else { self.marca.clone() }),
        };
        Escrita::Marca(Marca {
            conteudo,
            inclinada: self.inclinada,
            tamanho: [0.4, 0.6, 0.8][self.tamanho],
            forca: [0.12, 0.25, 0.5][self.forca],
            cor: [[0.35, 0.35, 0.35], [0.8, 0.1, 0.1], [0.1, 0.3, 0.75]][self.cor],
        })
    }

    pub fn por_logo(&mut self, nome: String, png: Vec<u8>) {
        self.limpar_resultado();
        (self.logo, self.com_imagem) = (Some((nome, png)), true);
    }

    /// O que falta desenhar para a prévia estar em dia. Uma de cada vez, para quem digita não formar fila.
    pub fn falta_previa(&mut self) -> Option<(PathBuf, Escrita)> {
        if !self.qual.escreve() || self.previa.andando {
            return None;
        }
        let Some(i) = self.itens.first() else {
            self.previa = Previa::default();
            return None;
        };
        let quer = (i.caminho.clone(), self.escrita());
        if self.previa.de.as_ref() == Some(&quer) {
            return None;
        }
        (self.previa.andando, self.previa.de) = (true, Some(quer.clone()));
        Some(quer)
    }

    pub fn criar_em_branco(&self, destino: &Path) -> Result<PathBuf, Erro> {
        let (t, n) = self.folhas_em_branco();
        em_branco(t, n.unwrap_or(0), destino)
    }

    fn total(&self) -> usize {
        self.folhas.as_ref().map_or(0, |a| a.tamanhos.len())
    }

    /// As páginas pedidas em Dividir.
    pub fn pedidas(&self) -> Option<Vec<usize>> {
        ler_intervalos(&self.intervalos, self.total())
    }

    pub fn mudar(&mut self, m: Mudar) {
        self.limpar_resultado();
        match m {
            Mudar::Alvo(a) => self.alvo = Some(a),
            Mudar::Dpi(d) => self.op.dpi = d,
            Mudar::Qualidade(q) => self.op.qualidade = q,
            Mudar::Separador(s) => self.op.separador = s,
            Mudar::Ocr => self.op.ocr = !self.op.ocr,
            Mudar::Junto => self.junto = !self.junto,
            Mudar::A4 => self.a4 = !self.a4,
            Mudar::CadaPagina(c) => self.cada_pagina = c,
            Mudar::TirarSenha(t) => {
                self.tirar = t;
                self.senha.clear();
                self.repetida.clear();
            }
            Mudar::Regex => self.regras.regex = !self.regras.regex,
            Mudar::Maiusculas => self.regras.maiusculas = !self.regras.maiusculas,
            Mudar::Letras(l) => self.regras.letras = l,
            Mudar::Subpasta(s) => self.regras.separar = s,
            Mudar::Casas(c) => self.regras.casas = c,
            Mudar::PorData(p) => self.regras.por_data = p,
            Mudar::Dado(d) => {
                let v = self.valor(self.ultima);
                // Num cabeçalho, a data não gruda no texto
                let vao = if self.qual == Qual::Cabecalho && !v.is_empty() && !v.ends_with(' ') { " " } else { "" };
                let v = format!("{v}{vao}{d}");
                self.escrever(self.ultima, v);
            }
            Mudar::Papel(p) => self.papel = p,
            Mudar::Deitada(d) => self.deitada = d,
            Mudar::Marca(s) => self.marca = s.into(),
            Mudar::ComImagem(c) => self.com_imagem = c,
            Mudar::Inclinada(i) => self.inclinada = i,
            Mudar::Tamanho(t) => self.tamanho = t,
            Mudar::Forca(f) => self.forca = f,
            Mudar::CorDaMarca(c) => self.cor = c,
            Mudar::LetraDoCabecalho(l) => self.cabecalho.letra = l,
            Mudar::PularCapa => self.cabecalho.pular_capa = !self.cabecalho.pular_capa,
            Mudar::SemDados => self.limpar.dados = !self.limpar.dados,
            Mudar::SemComentarios => self.limpar.comentarios = !self.limpar.comentarios,
            Mudar::SemAnexos => self.limpar.anexos = !self.limpar.anexos,
            Mudar::Tirar(i) => {
                if i < self.itens.len() {
                    self.itens.remove(i);
                    self.lista_mudou();
                }
            }
            Mudar::Subir(i) if i > 0 && i < self.itens.len() => self.itens.swap(i, i - 1),
            Mudar::Descer(i) if i + 1 < self.itens.len() => self.itens.swap(i, i + 1),
            Mudar::Subir(_) | Mudar::Descer(_) => {}
            Mudar::Limpar => {
                self.itens.clear();
                self.lista_mudou();
            }
            Mudar::Tocar(i) => {
                if self.qual == Qual::Dividir {
                    let mut l = self.pedidas().unwrap_or_default();
                    match l.iter().position(|p| *p == i) {
                        Some(k) => {
                            l.remove(k);
                        }
                        None => {
                            // Se a pessoa não escreveu uma ordem própria, a página entra no lugar dela
                            let k = if l.is_sorted() { l.partition_point(|p| *p < i) } else { l.len() };
                            l.insert(k, i);
                        }
                    }
                    self.intervalos = em_intervalos(&l);
                    self.cada_pagina = false;
                } else {
                    self.tocada = (self.tocada != Some(i)).then_some(i);
                }
            }
            Mudar::Girar => {
                if let Some(p) = self.tocada.and_then(|i| self.ordem.get_mut(i)) {
                    p.1 = (p.1 + 1) % 4;
                }
            }
            Mudar::ApagarPagina => {
                if let Some(i) = self.tocada.filter(|i| *i < self.ordem.len() && self.ordem.len() > 1) {
                    self.ordem.remove(i);
                    self.tocada = (i < self.ordem.len()).then_some(i);
                }
            }
            Mudar::Antes => {
                if let Some(i) = self.tocada.filter(|i| *i > 0) {
                    self.levar(i, i - 1);
                }
            }
            Mudar::Depois => {
                if let Some(i) = self.tocada.filter(|i| i + 1 < self.ordem.len()) {
                    self.levar(i, i + 1);
                }
            }
        }
        self.refazer();
    }

    /// Tira a página da posição [de] e põe na posição [para].
    pub fn levar(&mut self, de: usize, para: usize) {
        if de < self.ordem.len() && para < self.ordem.len() {
            let p = self.ordem.remove(de);
            self.ordem.insert(para, p);
            self.tocada = Some(para);
            self.conjunto = None;
        }
    }

    pub fn ultima(&self) -> Ficha {
        self.ultima
    }

    /// Os campos que estão nas opções, na ordem da tela.
    pub fn fichas(&self) -> Vec<Ficha> {
        self.opcoes().iter().flatten().filter_map(|b| if let Bloco::Campo { ficha, .. } = b { Some(*ficha) } else { None }).collect()
    }

    /// O nome que o arquivo vai ter, ou por que ele não muda.
    pub fn vai_virar(&self, i: usize) -> Result<String, String> {
        let n = nome(&self.itens[i].caminho);
        let base = sem_extensao(&n);
        Ok(match self.qual {
            Qual::Comparar => if i == 0 { "Antiga" } else { "Nova" }.into(),
            _ if self.num_so() => return Ok(String::new()),
            Qual::Converter => self.alvo.map(|a| format!("{base}.{a}")).unwrap_or_default(),
            Qual::Comprimir => format!("{base} - menor.pdf"),
            Qual::Ler => format!("{base} - com texto.pdf"),
            Qual::Senha if self.tirar => format!("{base} - sem senha.pdf"),
            Qual::Senha => format!("{base} - com senha.pdf"),
            Qual::Ocultos => format!("{base} - limpo.pdf"),
            Qual::Marca => format!("{base} - com marca.pdf"),
            Qual::Cabecalho => format!("{base} - com cabeçalho.pdf"),
            Qual::Renomear => match self.propostas.get(i) {
                Some(Proposta { problema: Some(p), .. }) => return Err(p.clone()),
                Some(Proposta { nome, pasta: Some(p), .. }) => format!("{p}{}{nome}", std::path::MAIN_SEPARATOR),
                Some(p) => p.nome.clone(),
                None => n,
            },
            _ => String::new(),
        })
    }

    /// Depois de renomear, a lista passa a mostrar os nomes de agora.
    pub fn renomeou(&mut self, r: Renomeados) {
        let antes = self.caminhos();
        for (i, p) in self.itens.iter_mut().zip(&r.agora) {
            i.caminho = p.clone();
        }
        // As mesmas regras de novo mudariam os nomes outra vez
        (self.regras, self.inicio) = (Regras::default(), "1".into());
        self.lista_mudou();
        let mudaram = antes.iter().zip(&r.agora).filter(|(a, b)| a != b).count();
        for (i, e) in &r.falhas {
            self.itens[*i].estado = Estado::Falhou(e.clone());
        }
        self.conjunto = Some(Estado::Pronto(Vec::new(), plural(mudaram, "arquivo renomeado", "arquivos renomeados")));
        self.desfazer = (mudaram > 0).then_some((r, antes));
    }

    /// Volta os nomes de antes. Devolve o que dizer à pessoa.
    pub fn desfazer_nomes(&mut self) -> String {
        let Some((r, antes)) = self.desfazer.take() else { return String::new() };
        let falhas = desfazer(&r);
        for (i, p) in self.itens.iter_mut().zip(antes) {
            if p.exists() {
                i.caminho = p;
            }
        }
        self.lista_mudou();
        if falhas == 0 { "Os nomes de antes voltaram".into() } else { "Alguns arquivos não puderam voltar ao nome de antes".into() }
    }

    /// O que dizer no fim, e se houve algum problema. Nada, se não há resultado na tela.
    pub fn resumo(&self) -> Option<(String, bool)> {
        let ruins = self.itens.iter().filter(|i| matches!(i.estado, Estado::Falhou(_))).count();
        let parte = match &self.conjunto {
            Some(Estado::Falhou(e)) => return Some((e.clone(), true)),
            Some(Estado::Pronto(l, t)) => l.first().map_or(t.clone(), |p| format!("Criado {}", nome(p))),
            _ => {
                let feitos: Vec<&Item> = self.itens.iter().filter(|i| matches!(i.estado, Estado::Pronto(..))).collect();
                let l = self.gerados();
                match (l.as_slice(), feitos.as_slice()) {
                    ([], []) => String::new(),
                    ([], [Item { estado: Estado::Pronto(_, t), .. }]) => t.clone(),
                    ([], _) => "Nada para mudar nestes arquivos".into(),
                    ([p], _) if p.is_dir() => format!("Páginas salvas na pasta {}", nome(p)),
                    ([p], [Item { estado: Estado::Pronto(_, t), .. }]) if self.qual == Qual::Ocultos => format!("Criado {}. {t}", nome(p)),
                    ([p], _) => format!("Criado {}", nome(p)),
                    (l, _) => format!("{} arquivos criados", l.len()),
                }
            }
        };
        let erro = match ruins {
            0 => String::new(),
            1 if self.itens.len() == 1 => "Não deu certo. O motivo está na lista".into(),
            n => plural(n, "não deu certo", "não deram certo"),
        };
        let l: Vec<String> = [parte, erro].into_iter().filter(|s| !s.is_empty()).collect();
        (!l.is_empty()).then(|| (l.join(". ") + ".", ruins > 0))
    }

    /// Quantos arquivos o Renomear vai mudar.
    fn mudam(&self) -> usize {
        let muda = |(p, i): (&Proposta, &Item)| p.problema.is_none() && (p.pasta.is_some() || p.nome != nome(&i.caminho));
        self.propostas.iter().zip(&self.itens).filter(|x| muda(*x)).count()
    }

    pub fn rotulo(&self) -> String {
        let n = self.itens.len();
        match self.qual {
            Qual::Converter if self.num_so() => format!("Juntar {n} arquivos em PDF"),
            Qual::Converter if n > 1 => format!("Converter {n} arquivos"),
            Qual::Converter => "Converter".into(),
            Qual::Juntar if n > 1 => format!("Juntar {n} arquivos"),
            Qual::Juntar => "Juntar".into(),
            Qual::Dividir if self.cada_pagina => "Separar as páginas".into(),
            Qual::Dividir => self.pedidas().map_or("Criar PDF".into(), |l| format!("Criar PDF com {}", plural(l.len(), "página", "páginas"))),
            Qual::Organizar => "Criar PDF organizado".into(),
            Qual::Comprimir => if n > 1 { format!("Comprimir {n} arquivos") } else { "Comprimir".into() },
            Qual::Fotos => if n > 1 { format!("Criar PDF com {n} fotos") } else { "Criar PDF".into() },
            Qual::Ler => "Reconhecer texto".into(),
            Qual::Senha => if self.tirar { "Criar cópia sem senha".into() } else { "Criar cópia com senha".into() },
            Qual::Renomear => match self.mudam() {
                0 => "Renomear".into(),
                k => format!("Renomear {}", plural(k, "arquivo", "arquivos")),
            },
            Qual::Comparar => "Comparar".into(),
            Qual::Ocultos => if n > 1 { format!("Limpar {n} arquivos") } else { "Criar cópia limpa".into() },
            Qual::Marca => if n > 1 { format!("Pôr a marca em {n} arquivos") } else { "Pôr a marca".into() },
            Qual::Cabecalho => if n > 1 { format!("Escrever em {n} arquivos") } else { "Escrever nas páginas".into() },
            Qual::EmBranco => "Criar PDF".into(),
            _ => String::new(),
        }
    }

    pub fn pronta(&self) -> bool {
        let n = self.itens.len();
        if self.qual == Qual::EmBranco {
            return self.folhas_em_branco().1.is_some();
        }
        n > 0
            && match self.qual {
                Qual::Converter => self.alvo.is_some(),
                Qual::Juntar => n > 1,
                Qual::Comparar => n == 2,
                Qual::Dividir => self.total() > 0 && (self.cada_pagina || self.pedidas().is_some()),
                Qual::Organizar => !self.ordem.is_empty() && self.ordem.iter().enumerate().any(|(i, p)| *p != (i, 0)) || self.ordem.len() < self.total(),
                Qual::Senha if self.tirar => !self.senha.is_empty(),
                Qual::Senha => problema_da_senha(&self.senha).is_none() && self.senha == self.repetida,
                Qual::Ocultos => self.limpar.dados || self.limpar.comentarios || self.limpar.anexos,
                Qual::Marca => if self.com_imagem { self.logo.is_some() } else { !self.marca.trim().is_empty() },
                Qual::Cabecalho => !self.cabecalho.vazio(),
                Qual::Renomear => self.mudam() > 0 && erro_regex(&self.regras).is_none() && !self.falta_ler(),
                _ => true,
            }
    }

    /// As opções, em cartões.
    pub fn opcoes(&self) -> Vec<Vec<Bloco>> {
        let m = |x: Mudar| Acao::Mudar(x);
        let escolhas = |l: Vec<(&str, bool, Mudar)>| Bloco::Escolhas(l.into_iter().map(|(t, s, a)| (t.to_string(), s, Acao::Mudar(a))).collect());
        let titulo = |t: &str| Bloco::Titulo(t.into());
        let texto = |t: &str| Bloco::Texto(t.into());
        let mut r: Vec<Vec<Bloco>> = Vec::new();
        match self.qual {
            Qual::Converter => {
                let l = self.alvos();
                if self.itens.is_empty() {
                    r.push(vec![titulo("Converter para"), texto("Ponha um arquivo na lista para ver os formatos.")]);
                } else if l.is_empty() {
                    r.push(vec![titulo("Converter para"), texto("Estes arquivos não têm um formato em comum. Converta cada tipo separadamente.")]);
                } else {
                    let mut c = vec![titulo("Converter para"), Bloco::Escolhas(l.iter().map(|f| (f.nome.into(), self.alvo == Some(f.id), m(Mudar::Alvo(f.id)))).collect())];
                    if self.itens.len() > 1 {
                        c.push(texto("Só aparecem os formatos que servem para todos os arquivos da lista."));
                    }
                    r.push(c);
                }
                let alvo = self.alvo.unwrap_or("");
                let algum = |f: fn(Option<Origem>, &str) -> bool| self.itens.iter().any(|i| f(origem(&nome(&i.caminho)), alvo));
                if alvo == "pdf" && self.itens.len() > 1 {
                    r.push(vec![Bloco::Chave { titulo: "Juntar num PDF só", sub: "Na ordem da lista", ligada: self.junto, acao: m(Mudar::Junto) }]);
                }
                if algum(usa_dpi) {
                    let d = self.op.dpi;
                    r.push(vec![
                        titulo("Resolução"),
                        escolhas(vec![("Tela", d == 100, Mudar::Dpi(100)), ("Normal", d == 150, Mudar::Dpi(150)), ("Impressão", d == 300, Mudar::Dpi(300))]),
                    ]);
                }
                if matches!(alvo, "jpg" | "webp") {
                    let q = self.op.qualidade;
                    r.push(vec![
                        titulo("Qualidade"),
                        escolhas(vec![("Alta", q == 95, Mudar::Qualidade(95)), ("Normal", q == 90, Mudar::Qualidade(90)), ("Arquivo menor", q == 70, Mudar::Qualidade(70))]),
                    ]);
                }
                if alvo == "csv" {
                    let s = self.op.separador;
                    r.push(vec![
                        titulo("Separador"),
                        escolhas(vec![("Ponto e vírgula", s == ';', Mudar::Separador(';')), ("Vírgula", s == ',', Mudar::Separador(','))]),
                        texto("O Excel em português usa ponto e vírgula."),
                    ]);
                }
                if algum(usa_ocr) {
                    r.push(vec![Bloco::Chave { titulo: "Reconhecer texto", sub: "Em fotos e páginas digitalizadas", ligada: self.op.ocr, acao: m(Mudar::Ocr) }]);
                }
            }
            Qual::Comparar => r.push(vec![
                texto("A versão nova abre com cada mudança marcada: textos, desenhos, imagens e tamanho das páginas. Nenhum arquivo é alterado."),
                texto("Se as versões estiverem trocadas, use as setas da lista."),
            ]),
            Qual::Juntar => r.push(vec![texto("Os arquivos entram na ordem da lista. O que não é PDF é convertido antes.")]),
            Qual::Dividir => {
                let mut c = vec![escolhas(vec![
                    ("Escolher páginas", !self.cada_pagina, Mudar::CadaPagina(false)),
                    ("Uma por arquivo", self.cada_pagina, Mudar::CadaPagina(true)),
                ])];
                if self.cada_pagina {
                    c.push(texto("Cada página vira um PDF, numa pasta nova."));
                } else {
                    let erro = (!self.intervalos.trim().is_empty() && self.total() > 0 && self.pedidas().is_none())
                        .then(|| format!("Use números de 1 a {}, como 1-3, 5", self.total()));
                    c.push(Bloco::Campo { rotulo: "Páginas", ficha: Ficha::Intervalos, dica: "Por exemplo 1-3, 5".into(), erro });
                    c.push(texto("Também dá para clicar nas páginas. Elas vão para um PDF novo, na ordem escrita."));
                }
                r.push(c);
            }
            Qual::Organizar => {
                r.push(vec![texto("Arraste uma página para mudar a ordem. Clique nela para girar ou excluir.")]);
                if let Some(i) = self.tocada {
                    r.push(vec![
                        Bloco::Titulo(format!("Página {} de {}", i + 1, self.ordem.len())),
                        Bloco::Botoes(vec![
                            (Icone::Esquerda, "Mover para antes", m(Mudar::Antes)),
                            (Icone::Direita, "Mover para depois", m(Mudar::Depois)),
                            (Icone::Girar, "Girar", m(Mudar::Girar)),
                            (Icone::Lixo, "Excluir a página", m(Mudar::ApagarPagina)),
                        ]),
                    ]);
                }
            }
            Qual::Comprimir => r.push(vec![texto("A compressão é sem perda: as imagens e o texto continuam iguais. PDFs com fotos grandes diminuem menos.")]),
            Qual::Fotos => r.push(vec![Bloco::Chave {
                titulo: "Folha A4",
                sub: if self.a4 { "Cada foto numa folha, com margem" } else { "Cada página no formato da foto" },
                ligada: self.a4,
                acao: m(Mudar::A4),
            }]),
            Qual::Ler => r.push(vec![texto(
                "Lê texto impresso em português e em outras línguas com alfabeto latino. A aparência do documento não muda. Letra de mão e fotos tremidas podem sair com erros.",
            )]),
            Qual::Senha => {
                let mut c = vec![escolhas(vec![("Pôr senha", !self.tirar, Mudar::TirarSenha(false)), ("Tirar senha", self.tirar, Mudar::TirarSenha(true))])];
                if self.tirar {
                    c.push(Bloco::Campo { rotulo: "Senha atual", ficha: Ficha::Senha, dica: String::new(), erro: None });
                    c.push(texto("O arquivo original continua com a senha."));
                } else {
                    let erro = problema_da_senha(&self.senha).filter(|_| !self.senha.is_empty()).map(Into::into);
                    c.push(Bloco::Campo { rotulo: "Senha nova", ficha: Ficha::Senha, dica: String::new(), erro });
                    let erro = (!self.repetida.is_empty() && self.repetida != self.senha).then(|| "As senhas não são iguais".into());
                    c.push(Bloco::Campo { rotulo: "Repita a senha", ficha: Ficha::Repetida, dica: String::new(), erro });
                    c.push(texto("Guarde bem a senha: sem ela ninguém abre a cópia, nem este programa. O original continua sem senha."));
                }
                r.push(c);
            }
            Qual::Renomear => {
                let g = &self.regras;
                let campo = |rotulo, ficha, dica: &str| Bloco::Campo { rotulo, ficha, dica: dica.into(), erro: None };
                r.push(vec![
                    campo("Antes", Ficha::Antes, "Antes do nome"),
                    campo("Nome", Ficha::Novo, "Manter o atual"),
                    campo("Depois", Ficha::Depois, "Depois do nome"),
                    texto("Acrescentar ao último campo usado:"),
                    Bloco::Escolhas(CAMPOS.iter().map(|(c, n)| (n.to_string(), false, m(Mudar::Dado(c)))).collect()),
                ]);
                if g.numera() {
                    r.push(vec![
                        titulo("Numeração"),
                        campo("Começar em", Ficha::Inicio, "1"),
                        Bloco::Escolhas((1..=4).map(|c| (format!("{:0>c$}", g.inicio), g.casas == c, m(Mudar::Casas(c)))).collect()),
                        escolhas(vec![("Pelo nome", !g.por_data, Mudar::PorData(false)), ("Pela data", g.por_data, Mudar::PorData(true))]),
                    ]);
                }
                r.push(vec![
                    titulo("Trocar texto"),
                    Bloco::Campo { rotulo: "Procurar", ficha: Ficha::Procurar, dica: "Texto do nome atual".into(), erro: erro_regex(g) },
                    campo("Trocar por", Ficha::Trocar, "Vazio para apagar"),
                    Bloco::Chave { titulo: "Expressão regular", sub: "$1 e $2 são o que está entre parênteses", ligada: g.regex, acao: m(Mudar::Regex) },
                    Bloco::Chave { titulo: "Diferenciar maiúsculas", sub: "", ligada: g.maiusculas, acao: m(Mudar::Maiusculas) },
                ]);
                let (l, s) = (g.letras, g.separar);
                r.push(vec![
                    titulo("Letras"),
                    escolhas(vec![
                        ("Como estão", l == Letras::Iguais, Mudar::Letras(Letras::Iguais)),
                        ("minúsculas", l == Letras::Minusculas, Mudar::Letras(Letras::Minusculas)),
                        ("MAIÚSCULAS", l == Letras::Maiusculas, Mudar::Letras(Letras::Maiusculas)),
                        ("Iniciais", l == Letras::Iniciais, Mudar::Letras(Letras::Iniciais)),
                    ]),
                    titulo("Separar em subpastas"),
                    escolhas(vec![
                        ("Não", s == Separar::Nao, Mudar::Subpasta(Separar::Nao)),
                        ("Ano", s == Separar::Ano, Mudar::Subpasta(Separar::Ano)),
                        ("Mês", s == Separar::Mes, Mudar::Subpasta(Separar::Mes)),
                        ("Tipo", s == Separar::Tipo, Mudar::Subpasta(Separar::Tipo)),
                        ("Autor", s == Separar::Autor, Mudar::Subpasta(Separar::Autor)),
                    ]),
                ]);
            }
            Qual::EmBranco => {
                let erro = self.folhas_em_branco().1.is_none().then(|| format!("Use um número de 1 a {EM_BRANCO}"));
                r.push(vec![
                    titulo("Tamanho"),
                    Bloco::Escolhas(PAPEIS.iter().enumerate().map(|(i, p)| (p.0.to_string(), i == self.papel, m(Mudar::Papel(i)))).collect()),
                    escolhas(vec![("Em pé", !self.deitada, Mudar::Deitada(false)), ("Deitada", self.deitada, Mudar::Deitada(true))]),
                ]);
                r.push(vec![
                    Bloco::Campo { rotulo: "Número de páginas", ficha: Ficha::Quantas, dica: "1".into(), erro },
                    texto("O PDF abre numa aba, para escrever, desenhar ou inserir páginas."),
                ]);
            }
            Qual::Marca => {
                let tres = |l: [&'static str; 3], atual: usize, x: fn(usize) -> Mudar| escolhas(l.into_iter().enumerate().map(|(i, s)| (s, i == atual, x(i))).collect());
                let mut c = vec![escolhas(vec![("Texto", !self.com_imagem, Mudar::ComImagem(false)), ("Imagem", self.com_imagem, Mudar::ComImagem(true))])];
                if self.com_imagem {
                    let sub = self.logo.as_ref().map_or("Um logotipo ou carimbo".into(), |l| l.0.clone());
                    c.push(Bloco::Linha { titulo: "Imagem", sub, botao: if self.logo.is_some() { "Trocar" } else { "Escolher" }, acao: Acao::ImagemDaMarca });
                } else {
                    c.push(Bloco::Campo { rotulo: "Texto", ficha: Ficha::Marca, dica: "RASCUNHO".into(), erro: None });
                    let prontos = [("Rascunho", "RASCUNHO"), ("Cópia", "CÓPIA"), ("Confidencial", "CONFIDENCIAL")];
                    c.push(Bloco::Escolhas(prontos.iter().map(|(n, s)| (n.to_string(), self.marca == *s, m(Mudar::Marca(s)))).collect()));
                }
                r.push(c);
                let mut c = vec![
                    titulo("Tamanho"),
                    tres(["Pequena", "Média", "Grande"], self.tamanho, Mudar::Tamanho),
                    titulo("Intensidade"),
                    tres(["Fraca", "Média", "Forte"], self.forca, Mudar::Forca),
                    titulo("Posição"),
                    escolhas(vec![("Inclinada", self.inclinada, Mudar::Inclinada(true)), ("Reta", !self.inclinada, Mudar::Inclinada(false))]),
                ];
                if !self.com_imagem {
                    c.push(titulo("Cor"));
                    c.push(tres(["Cinza", "Vermelho", "Azul"], self.cor, Mudar::CorDaMarca));
                }
                r.push(c);
            }
            Qual::Cabecalho => {
                let campo = |rotulo, i| Bloco::Campo { rotulo, ficha: Ficha::Cabecalho(i), dica: String::new(), erro: None };
                r.push(vec![
                    texto("Acrescentar ao último campo usado:"),
                    Bloco::Escolhas(nucleo::escrita::CAMPOS.iter().map(|(c, n)| (n.to_string(), false, m(Mudar::Dado(c)))).collect()),
                ]);
                r.push(vec![titulo("Cabeçalho"), campo("Esquerda", 0), campo("Meio", 1), campo("Direita", 2)]);
                r.push(vec![titulo("Rodapé"), campo("Esquerda", 3), campo("Meio", 4), campo("Direita", 5)]);
                let l = self.cabecalho.letra;
                r.push(vec![
                    titulo("Letra"),
                    escolhas(vec![
                        ("Pequena", l == 7.0, Mudar::LetraDoCabecalho(7.0)),
                        ("Média", l == 9.0, Mudar::LetraDoCabecalho(9.0)),
                        ("Grande", l == 12.0, Mudar::LetraDoCabecalho(12.0)),
                    ]),
                    Bloco::Chave { titulo: "Pular a primeira página", sub: "Para uma capa", ligada: self.cabecalho.pular_capa, acao: m(Mudar::PularCapa) },
                ]);
            }
            Qual::Ocultos => {
                let l = &self.limpar;
                let chave = |titulo, sub, ligada, x| Bloco::Chave { titulo, sub, ligada, acao: Acao::Mudar(x) };
                r.push(vec![
                    chave("Dados do arquivo", "Título, autor, programa, datas e dados da câmera nas fotos", l.dados, Mudar::SemDados),
                    chave("Comentários", "Notas, marcações, formas, desenhos e medidas", l.comentarios, Mudar::SemComentarios),
                    chave("Anexos e scripts", "Arquivos guardados dentro do PDF e programas que rodam ao abrir", l.anexos, Mudar::SemAnexos),
                ]);
                r.push(vec![texto(
                    "O texto escrito na página, a assinatura e o formulário ficam. Uma assinatura digital deixa de valer na cópia. Para apagar um trecho do documento, use Tarjar trechos.",
                )]);
            }
            _ => {}
        }
        if !matches!(self.qual, Qual::Renomear | Qual::EmBranco | Qual::Comparar) {
            let onde = self.destino.as_ref().map_or("Mesma pasta de cada original".to_string(), |p| p.display().to_string());
            r.push(vec![Bloco::Linha { titulo: "Salvar em", sub: onde, botao: "Trocar", acao: Acao::TrocarDestino }]);
        }
        r
    }

    /// Tudo que a thread precisa saber.
    pub fn trabalho(&self) -> Trabalho {
        Trabalho {
            qual: self.qual,
            arquivos: self.caminhos(),
            destino: self.destino.clone(),
            num_so: self.num_so(),
            alvo: self.alvo.unwrap_or("pdf"),
            op: self.op.clone(),
            a4: self.a4,
            cada_pagina: self.cada_pagina,
            tirar: self.tirar,
            limpar: self.limpar,
            escrita: self.escrita(),
            senha: self.senha.clone(),
            paginas: self.pedidas().unwrap_or_default(),
            intervalos: self.intervalos.trim().into(),
            ordem: self.ordem.clone(),
            propostas: self.propostas.clone(),
        }
    }

    /// Os arquivos gerados, para abrir ou mostrar a pasta.
    pub fn gerados(&self) -> Vec<PathBuf> {
        let de = |e: &Estado| if let Estado::Pronto(l, _) = e { l.clone() } else { Vec::new() };
        self.conjunto.iter().flat_map(de).chain(self.itens.iter().flat_map(|i| de(&i.estado))).collect()
    }
}

pub struct Trabalho {
    pub qual: Qual,
    pub arquivos: Vec<PathBuf>,
    destino: Option<PathBuf>,
    num_so: bool,
    alvo: &'static str,
    op: Opcoes,
    a4: bool,
    cada_pagina: bool,
    tirar: bool,
    limpar: Limpar,
    escrita: Escrita,
    senha: String,
    paginas: Vec<usize>,
    intervalos: String,
    ordem: Vec<(usize, usize)>,
    propostas: Vec<Proposta>,
}

type Feito = Result<(Vec<PathBuf>, String), Erro>;

/// O que as threads contam para a janela.
pub enum Novidade {
    Passo { texto: String, feito: usize, total: usize },
    Comecou(usize),
    Item(usize, Feito),
    /// O resultado do conjunto, quando ele é um arquivo só.
    Conjunto(Feito),
    Comparou(Vec<Diferenca>),
    Previa(Result<nucleo::Imagem, Erro>),
    Renomeou(Renomeados),
    Dentro(Vec<PathBuf>, Vec<ParaRenomear>),
    Acabou,
}

impl Trabalho {
    fn pasta(&self, p: &Path) -> PathBuf {
        self.destino.clone().unwrap_or_else(|| p.parent().unwrap_or(Path::new("")).into())
    }

    /// "nome - sufixo.pdf" na pasta do resultado.
    fn saida(&self, p: &Path, sufixo: &str) -> PathBuf {
        self.pasta(p).join(format!("{}{sufixo}.pdf", sem_extensao(&nome(p))))
    }

    fn um(&self, p: &Path, motores: &Motores, andar: &mut dyn FnMut(&str, usize, usize) -> bool) -> Feito {
        let so = |p: PathBuf| (vec![p], String::new());
        match self.qual {
            Qual::Converter => {
                let r = converter(p, self.alvo, &self.pasta(p), &self.op, motores, &mut |e, f, t| {
                    let texto = match e {
                        Etapa::Paginas => "Lendo as páginas",
                        Etapa::Reconhecendo => "Reconhecendo o texto",
                        Etapa::Gravando => "Gravando",
                    };
                    andar(texto, f, t)
                })?;
                Ok((r, String::new()))
            }
            Qual::Dividir if self.cada_pagina => {
                let base = sem_extensao(&nome(p)).to_string();
                let pasta = livre(&self.pasta(p).join(format!("{base} - páginas")));
                std::fs::create_dir(&pasta)?;
                match separar(p, &pasta, &base, &mut |f, t| andar("Separando", f, t)) {
                    Ok(l) => Ok((vec![pasta], plural(l.len(), "arquivo", "arquivos"))),
                    Err(e) => {
                        // A pasta é nova: só tem as páginas que já tinham saído
                        let _ = std::fs::remove_dir_all(&pasta);
                        Err(e)
                    }
                }
            }
            Qual::Dividir => {
                let s = if self.intervalos.chars().count() <= 40 { format!(" - páginas {}", self.intervalos.replace(';', ",")) } else { " - páginas".into() };
                extrair(p, &self.paginas, &self.saida(p, &s)).map(so)
            }
            Qual::Organizar => {
                let ordem: Vec<usize> = self.ordem.iter().map(|x| x.0).collect();
                let giros: Vec<(usize, i32)> = self.ordem.iter().filter(|x| x.1 > 0).map(|x| (x.0, x.1 as i32 * 90)).collect();
                organizar(p, &ordem, &giros, &self.saida(p, " - organizado")).map(so)
            }
            Qual::Comprimir => {
                let antes = std::fs::metadata(p)?.len();
                let s = comprimir(p, &self.saida(p, " - menor"))?;
                let depois = std::fs::metadata(&s)?.len();
                if depois >= antes {
                    // Uma cópia igual ou maior não serve para nada
                    std::fs::remove_file(&s)?;
                    return Ok((Vec::new(), "Já estava compacto".into()));
                }
                let menos = (100 - depois * 100 / antes.max(1)).max(1);
                Ok((vec![s], format!("{}, {menos}% menor", tamanho_legivel(depois))))
            }
            Qual::Ler => {
                let (s, f) = pdf_com_texto(p, &self.saida(p, " - com texto"), motores, &mut |f, t| andar("Reconhecendo o texto", f, t))?;
                Ok(match s {
                    Some(s) => (vec![s], format!("Texto em {}", plural(f.lidas.len(), "página", "páginas"))),
                    None if f.sem_texto == 0 => (Vec::new(), "Já tem texto em todas as páginas".into()),
                    None => (Vec::new(), "Nenhum texto encontrado".into()),
                })
            }
            Qual::Senha if self.tirar => match tirar_senha(p, &self.senha, &self.saida(p, " - sem senha")) {
                Err(Erro::Senha) => Err(Erro::Aviso("A senha não serviu neste arquivo.".into())),
                r => r.map(so),
            },
            Qual::Senha => por_senha(p, &self.senha, &self.saida(p, " - com senha")).map(so),
            Qual::Marca => escrever(p, &self.escrita, &self.saida(p, " - com marca")).map(so),
            Qual::Cabecalho => escrever(p, &self.escrita, &self.saida(p, " - com cabeçalho")).map(so),
            Qual::Ocultos => {
                let (s, r) = limpar(p, self.limpar, &self.saida(p, " - limpo"))?;
                Ok((s.into_iter().collect(), r.frase()))
            }
            _ => Err(Erro::Falhou("ferramenta sem trabalho".into())),
        }
    }

    /// Todos os arquivos num PDF só.
    fn juntos(&self, motores: &Motores, andar: &mut dyn FnMut(&str, usize, usize) -> bool) -> Feito {
        let l = &self.arquivos;
        let Some(primeiro) = l.first() else { return Err(Erro::Aviso("Escolha pelo menos um arquivo.".into())) };
        let pasta = self.pasta(primeiro);
        let s = if self.qual == Qual::Fotos {
            let destino = if l.len() == 1 { self.saida(primeiro, "") } else { pasta.join("Imagens.pdf") };
            let foto = |i: usize| -> Result<Vec<u8>, Erro> {
                let r = std::fs::read(&l[i]).map_err(Erro::from).and_then(imagem::para_pdf);
                r.map_err(|e| Erro::Aviso(format!("{}: {e}", nome(&l[i]))))
            };
            imagens_para_pdf(l.len(), foto, self.a4, &destino, &mut |f, t| andar("Juntando as fotos", f, t))?
        } else {
            // O que não é PDF vira um, numa pasta provisória que some no fim
            let provisoria = Provisoria::nova()?;
            let mut prontos = Vec::with_capacity(l.len());
            for (i, p) in l.iter().enumerate() {
                if !andar("Preparando", i, l.len()) {
                    return Err(Erro::Cancelado);
                }
                if extensao(&nome(p)) == "pdf" {
                    prontos.push(p.clone());
                    continue;
                }
                let op = Opcoes { ocr: false, ..self.op.clone() };
                let r = converter(p, "pdf", &provisoria.0, &op, motores, &mut |_, _, _| andar("Preparando", i, l.len()));
                prontos.extend(r.map_err(|e| if e == Erro::Cancelado { e } else { Erro::Aviso(format!("{}: {}", nome(p), motivo(&e))) })?);
            }
            juntar(&prontos, &pasta.join("Documentos juntos.pdf"), &mut |f, t| andar("Juntando", f, t))?
        };
        Ok((vec![s], String::new()))
    }

    /// Faz o trabalho nesta thread. [parar] interrompe no próximo passo.
    pub fn fazer(&self, motores: &Motores, parar: &AtomicBool, avisar: &dyn Fn(Novidade)) {
        let segue = || !parar.load(Ordering::Relaxed);
        let n = self.arquivos.len();
        if self.qual == Qual::Renomear {
            let pasta = self.arquivos.first().and_then(|p| p.parent()).unwrap_or(Path::new(""));
            // A pasta pode ter mudado desde a prévia
            let o = ocupados(pasta, &self.arquivos);
            avisar(Novidade::Renomeou(aplicar(&self.arquivos, &self.propostas, &o, &mut |f, t| {
                avisar(Novidade::Passo { texto: "Renomeando".into(), feito: f, total: t });
            })));
        } else if let (Qual::Comparar, [antiga, nova]) = (self.qual, self.arquivos.as_slice()) {
            let mut l = Vec::new();
            let r = protegido(|| {
                let (a, b) = (nucleo::pdf::abrir(antiga)?, nucleo::pdf::abrir(nova)?);
                l = comparar(&a, &b, &mut |feito, total| {
                    avisar(Novidade::Passo { texto: "Comparando".into(), feito, total });
                    segue()
                })?;
                Ok((Vec::new(), if l.is_empty() { "As duas versões são iguais".into() } else { plural(l.len(), "mudança", "mudanças") }))
            });
            avisar(Novidade::Conjunto(r));
            if !l.is_empty() {
                avisar(Novidade::Comparou(l));
            }
        } else if self.num_so {
            let r = protegido(|| {
                self.juntos(motores, &mut |t, feito, total| {
                    avisar(Novidade::Passo { texto: t.into(), feito, total });
                    segue()
                })
            });
            avisar(Novidade::Conjunto(r));
        } else {
            for (i, p) in self.arquivos.iter().enumerate() {
                if !segue() {
                    break;
                }
                avisar(Novidade::Comecou(i));
                let r = protegido(|| {
                    self.um(p, motores, &mut |t, feito, total| {
                        let texto = if n > 1 { format!("{t}, arquivo {} de {n}", i + 1) } else { t.into() };
                        avisar(Novidade::Passo { texto, feito, total });
                        segue()
                    })
                });
                avisar(Novidade::Item(i, r));
            }
        }
        avisar(Novidade::Acabou);
    }
}

/// O que estava na área de transferência.
pub enum Copiado {
    Imagem(image::DynamicImage),
    Texto(String),
}

/// Faz um PDF do que foi copiado. A página de uma imagem tem o formato dela.
pub fn pdf_do_copiado(c: &Copiado, destino: &Path) -> Result<PathBuf, Erro> {
    match c {
        Copiado::Imagem(i) => {
            let b = imagem::para_pdf(imagem::codificar(i, "png", 100)?)?;
            imagens_para_pdf(1, |_| Ok(b.clone()), false, destino, &mut |_, _| true)
        }
        Copiado::Texto(t) => {
            // O caminho é o mesmo de um arquivo .txt no conversor
            let p = Provisoria::nova()?;
            let txt = p.0.join("texto.txt");
            std::fs::write(&txt, t)?;
            let l = converter(&txt, "pdf", &p.0, &Opcoes { ocr: false, ..Opcoes::default() }, &Motores::em(Path::new("")), &mut |_, _, _| true)?;
            let feito = l.first().ok_or(Erro::Falhou("o texto não virou PDF".into()))?;
            nucleo::gravar::novo(destino, |x| Ok(std::fs::copy(feito, x).map(|_| ())?))
        }
    }
}

/// Uma pasta só deste trabalho, apagada no fim mesmo que ele falhe.
struct Provisoria(PathBuf);

impl Provisoria {
    fn nova() -> Result<Self, Erro> {
        let base = std::env::temp_dir().join(format!("Documentos {}", std::process::id()));
        let p = livre(&base);
        std::fs::create_dir(&p)?;
        Ok(Provisoria(p))
    }
}

impl Drop for Provisoria {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Um arquivo estragado que derruba um motor vira um erro dele, e não do programa.
fn protegido(f: impl FnOnce() -> Feito) -> Feito {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(Err(Erro::Falhou("este arquivo não pôde ser lido até o fim".into())))
}

/// A mensagem para a linha de um arquivo. Nas ferramentas não existe "Salvar como".
pub fn motivo(e: &Erro) -> String {
    match e {
        Erro::Senha => "Tem senha. Tire a senha antes, em Pôr ou tirar senha.".into(),
        e => e.to_string().replace(" ou use Salvar como", "").replace("Use Salvar como.", "Escolha outra pasta."),
    }
}

/// Lê a data, o título e o autor de cada arquivo.
pub fn ler_dentro(l: &[PathBuf]) -> Vec<ParaRenomear> {
    l.iter()
        .map(|p| {
            let n = nome(p);
            let m = std::panic::catch_unwind(|| metadados::ler(p, &Local)).unwrap_or_default();
            let do_disco = || {
                let d = std::fs::metadata(p).ok()?;
                let t = d.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
                Some(t.as_millis() as i64)
            };
            let data = m.data.or_else(|| data_no_nome(&n, &Local)).or_else(do_disco);
            ParaRenomear { nome: n, data, titulo: m.titulo, autor: m.autor }
        })
        .collect()
}

pub struct Tarefa {
    pub qual: Qual,
    pub parar: Arc<AtomicBool>,
    pub texto: String,
    pub feito: usize,
    pub total: usize,
}
