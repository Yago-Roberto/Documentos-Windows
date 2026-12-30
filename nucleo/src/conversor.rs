// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Converte um arquivo para outro formato, passando por um documento no meio do caminho quando é preciso.

use std::path::{Path, PathBuf};

use image::DynamicImage;
use mupdf::pdf::PdfDocument;
use mupdf::Document;

use crate::arquivo::{nome, nome_limpo, sem_extensao};
use crate::conv::dados::{self, Folha};
use crate::conv::epub::sem_porcento;
use crate::conv::formatos::{Origem, extensao, origem};
use crate::conv::modelo::{Bloco, Doc, LARGURA_UTIL, ext_imagem, figura_de};
use crate::conv::{docx, epub, html, legendas, markdown, paginas, texto};
use crate::ferramentas::album;
use crate::gravar::novo;
use crate::pdf::{abrir_como_pdf, abrir_html, abrir_sem_senha, caminho, como_pdf, desenhar, opcoes};
use crate::reconhecer::{self, Feito, Motores};
use crate::{Erro, aviso, extrair, imagem};

const SEM_TEXTO: &str = "Não encontrei texto neste arquivo.";

/// Lado maior de uma imagem gerada, em pixels: uma prancha A0 não pode estourar a memória.
const LADO_PAGINA: f32 = 9000.0;
const LADO_IMAGEM: u32 = 12000;

/// Escolhas da pessoa para a conversão.
#[derive(Debug, Clone)]
pub struct Opcoes {
    pub dpi: u32,
    /// De 1 a 100, para JPEG e WebP.
    pub qualidade: u8,
    /// Separador do CSV gravado.
    pub separador: char,
    /// Reconhecer o texto de páginas digitalizadas e fotos.
    pub ocr: bool,
}

impl Default for Opcoes {
    fn default() -> Self {
        Opcoes { dpi: 150, qualidade: 90, separador: ';', ocr: true }
    }
}

/// O que a conversão está fazendo, para mostrar na tela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etapa {
    Paginas,
    Reconhecendo,
    Gravando,
}

/// Recebe a etapa, quantos passos já foram e quantos são. Devolver falso cancela.
pub type Andar<'a> = &'a mut dyn FnMut(Etapa, usize, usize) -> bool;

/// Converte [entrada] para o formato [alvo] dentro de [pasta], sem trocar nenhum arquivo que já esteja lá. Pode gerar
/// vários arquivos, um por página ou tabela. Se falhar ou for cancelada, não deixa nenhum.
pub fn converter(entrada: &Path, alvo: &str, pasta: &Path, op: &Opcoes, motores: &Motores, andar: Andar) -> Result<Vec<PathBuf>, Erro> {
    let arquivo = nome(entrada);
    let Some(origem) = origem(&arquivo) else {
        return aviso("Este tipo de arquivo ainda não pode ser convertido.");
    };
    let mut c = Conversao {
        entrada,
        origem,
        alvo,
        nome: sem_extensao(&arquivo).to_string(),
        pasta,
        op,
        motores,
        andar,
        feitos: Vec::new(),
    };
    match c.fazer() {
        Ok(()) if c.feitos.is_empty() => aviso("A conversão não gerou nenhum arquivo."),
        Ok(()) => Ok(c.feitos),
        Err(e) => {
            for f in &c.feitos {
                let _ = std::fs::remove_file(f);
            }
            Err(e)
        }
    }
}

/// Um PDF igual ao original, ou feito da foto, com o texto reconhecido por cima, invisível. Sem nada para reconhecer, não
/// grava nenhum arquivo.
pub fn pdf_com_texto(
    entrada: &Path,
    destino: &Path,
    motores: &Motores,
    progresso: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<(Option<PathBuf>, Feito), Erro> {
    let mut d = match origem(&nome(entrada)) {
        Some(Origem::Imagem) if !varias_folhas(entrada) => da_imagem(entrada)?,
        Some(Origem::Pdf | Origem::Imagem | Origem::ImagemMu) => abrir_como_pdf(entrada)?,
        _ => return aviso("Escolha um PDF ou uma imagem."),
    };
    let feito = reconhecer::pesquisavel(&mut d, motores, progresso)?;
    if feito.lidas.is_empty() {
        return Ok((None, feito));
    }
    Ok((Some(novo(destino, |t| Ok(d.save_with_options(caminho(t)?, opcoes())?))?), feito))
}

/// Um TIFF de fax ou de scanner pode ter uma folha em cada quadro, e o leitor de imagens só vê a primeira.
pub(crate) fn varias_folhas(p: &Path) -> bool {
    matches!(extensao(&nome(p)).as_str(), "tif" | "tiff") && abrir_sem_senha(p).and_then(|d| Ok(d.page_count()?)).is_ok_and(|n| n > 1)
}

pub(crate) fn da_imagem(p: &Path) -> Result<PdfDocument, Erro> {
    let b = imagem::para_pdf(std::fs::read(p)?)?;
    album(1, |_| Ok(b.clone()), false, &mut |_, _| true)
}

/// Texto, página web, tabela ou legenda diagramados em folhas, para ler e imprimir.
pub fn folhas(entrada: &Path) -> Result<Document, Erro> {
    let arquivo = nome(entrada);
    let Some(origem) = origem(&arquivo) else {
        return aviso("Este tipo de arquivo não pode ser aberto.");
    };
    let motores = Motores::em(Path::new(""));
    let op = Opcoes { ocr: false, ..Default::default() };
    let mut andar = |_, _, _| true;
    let mut c = Conversao {
        entrada,
        origem,
        alvo: "pdf",
        nome: String::new(),
        pasta: Path::new(""),
        op: &op,
        motores: &motores,
        andar: &mut andar,
        feitos: Vec::new(),
    };
    c.paginado()
}

struct Conversao<'a> {
    entrada: &'a Path,
    origem: Origem,
    alvo: &'a str,
    nome: String,
    pasta: &'a Path,
    op: &'a Opcoes,
    motores: &'a Motores,
    andar: Andar<'a>,
    feitos: Vec<PathBuf>,
}

impl Conversao<'_> {
    fn fazer(&mut self) -> Result<(), Erro> {
        if self.origem == Origem::Imagem && varias_folhas(self.entrada) {
            self.origem = Origem::ImagemMu;
        }
        self.passo(Etapa::Paginas, 0, 1)?;
        match self.alvo {
            "jpg" | "png" | "webp" if self.origem == Origem::Imagem => {
                let i = imagem::caber(imagem::abrir(self.entrada)?, LADO_IMAGEM);
                self.imagem(&i, None)
            }
            "jpg" | "png" | "webp" => self.paginas_imagem(),
            "svg" => self.paginas_svg(),
            "pdf" => self.pdf(),
            "srt" | "vtt" => {
                let t = self.texto()?;
                let t = if self.alvo == "srt" { legendas::para_srt(&t)? } else { legendas::para_vtt(&t)? };
                self.gravar(None, |p| Ok(std::fs::write(p, &t)?))
            }
            "xlsx" | "csv" | "json" => self.tabelas(),
            _ => self.documento(),
        }
    }

    fn passo(&mut self, e: Etapa, i: usize, n: usize) -> Result<(), Erro> {
        if (self.andar)(e, i, n) { Ok(()) } else { Err(Erro::Cancelado) }
    }

    /// Grava um dos arquivos do resultado. Com [parte], ele se chama "nome - parte".
    fn gravar(&mut self, parte: Option<&str>, escrever: impl FnOnce(&Path) -> Result<(), Erro>) -> Result<(), Erro> {
        let n = parte.map_or(self.nome.clone(), |x| format!("{} - {x}", self.nome));
        self.feitos.push(novo(&self.pasta.join(format!("{n}.{}", self.alvo)), escrever)?);
        Ok(())
    }

    // ---------- Páginas prontas ----------

    /// Documento com páginas prontas para desenhar.
    fn paginado(&mut self) -> Result<Document, Erro> {
        match self.origem {
            Origem::Pdf | Origem::Livro | Origem::Epub | Origem::ImagemMu => abrir_sem_senha(self.entrada),
            Origem::Imagem => {
                let d = da_imagem(self.entrada)?;
                Ok(Document::clone(&d))
            },
            Origem::Texto | Origem::Markdown | Origem::Html | Origem::Tabela | Origem::Json | Origem::Legenda => {
                let d = self.ler(true)?;
                // Tabela larga cabe melhor na folha deitada
                let deitada = d.tabelas().any(|t| t.colunas() > 6);
                abrir_html(&html::para_folhas(&d), deitada)
            }
        }
    }

    /// Faz [cada] em todas as páginas, com o número delas no nome quando são várias.
    fn por_pagina(&mut self, mut cada: impl FnMut(&mut Self, &Document, i32, Option<&str>) -> Result<(), Erro>) -> Result<(), Erro> {
        let d = self.paginado()?;
        let n = d.page_count()?;
        let casas = n.to_string().len();
        for i in 0..n {
            self.passo(Etapa::Paginas, i as usize, n as usize)?;
            let parte = format!("{:0casas$}", i + 1);
            cada(self, &d, i, (n > 1).then_some(parte.as_str()))?;
        }
        Ok(())
    }

    fn paginas_imagem(&mut self) -> Result<(), Erro> {
        self.por_pagina(|c, d, i, parte| {
            let b = d.load_page(i)?.bounds()?;
            let k = (c.op.dpi as f32 / 72.0).min(LADO_PAGINA / b.width().max(b.height()).max(1.0));
            c.imagem(&imagem::de_rgb(desenhar(d, i, k)?)?, parte)
        })
    }

    fn paginas_svg(&mut self) -> Result<(), Erro> {
        self.por_pagina(|c, d, i, parte| {
            let s = extrair::svg(d, i)?;
            c.gravar(parte, |p| Ok(std::fs::write(p, &s)?))
        })
    }

    fn imagem(&mut self, i: &DynamicImage, parte: Option<&str>) -> Result<(), Erro> {
        let b = imagem::codificar(i, self.alvo, self.op.qualidade)?;
        self.gravar(parte, |p| Ok(std::fs::write(p, &b)?))
    }

    fn pdf(&mut self) -> Result<(), Erro> {
        let d = self.paginado()?;
        let d = if d.is_pdf() { PdfDocument::try_from(d)? } else { como_pdf(&d)? };
        self.passo(Etapa::Gravando, 0, 1)?;
        self.gravar(None, |p| Ok(d.save_with_options(caminho(p)?, opcoes())?))
    }

    // ---------- Tabelas ----------

    fn tabelas(&mut self) -> Result<(), Erro> {
        let folha = |linhas| Folha { nome: self.nome.clone(), linhas };
        let fs = match self.origem {
            Origem::Tabela => vec![folha(self.csv()?)],
            Origem::Json => vec![folha(dados::ler_json(&self.texto()?)?)],
            _ => dados::tabelas_de(&self.ler(false)?),
        };
        if fs.is_empty() {
            return aviso("Não encontrei nenhuma tabela neste arquivo.");
        }
        if fs.iter().all(|f| f.linhas.is_empty()) {
            return aviso("O arquivo está vazio.");
        }
        self.passo(Etapa::Gravando, 0, 1)?;
        if self.alvo == "xlsx" {
            return self.gravar(None, |p| dados::gravar_xlsx(&fs, p));
        }
        for f in &fs {
            // A marca no começo faz o Excel reconhecer os acentos
            let t = match self.alvo {
                "csv" => format!("\u{FEFF}{}", dados::gravar_csv(&f.linhas, self.op.separador)),
                _ => dados::gravar_json(&f.linhas),
            };
            let parte = nome_limpo(&f.nome);
            self.gravar((fs.len() > 1).then_some(&parte), |p| Ok(std::fs::write(p, &t)?))?;
        }
        Ok(())
    }

    // ---------- Documentos ----------

    fn documento(&mut self) -> Result<(), Erro> {
        let sem_figuras = matches!(self.alvo, "txt" | "md");
        let mut d = self.ler(!sem_figuras)?;
        if !d.blocos.iter().any(|b| !sem_figuras || !matches!(b, Bloco::Figura(_))) {
            return aviso(SEM_TEXTO);
        }
        self.passo(Etapa::Gravando, 0, 1)?;
        match self.alvo {
            "docx" => self.gravar(None, |p| docx::gravar(&d, p)),
            "html" => self.gravar(None, |p| Ok(std::fs::write(p, html::gravar(&d))?)),
            "epub" => {
                if d.titulo.is_empty() {
                    d.titulo = self.nome.clone();
                }
                self.gravar(None, |p| epub::gravar(&d, p))
            }
            "md" => self.gravar(None, |p| Ok(std::fs::write(p, markdown::gravar(&d))?)),
            "txt" => self.gravar(None, |p| Ok(std::fs::write(p, texto::gravar(&d))?)),
            _ => aviso("Esta conversão não existe."),
        }
    }

    fn texto(&self) -> Result<String, Erro> {
        Ok(texto::decodificar(&std::fs::read(self.entrada)?))
    }

    fn csv(&self) -> Result<Vec<Vec<String>>, Erro> {
        let sep = (extensao(&nome(self.entrada)) == "tsv").then_some('\t');
        Ok(dados::ler_csv(&self.texto()?, sep))
    }

    /// O conteúdo como parágrafos, títulos, listas, tabelas e figuras.
    fn ler(&mut self, figuras: bool) -> Result<Doc, Erro> {
        let pasta = self.entrada.parent();
        let mut vizinha = |src: &str| vizinha(pasta?, src);
        Ok(match self.origem {
            Origem::Markdown => markdown::ler(&self.texto()?, &mut vizinha),
            Origem::Html => html::ler(&self.texto()?, &mut vizinha),
            Origem::Texto => texto::ler(&self.texto()?),
            Origem::Legenda => texto::ler(&legendas::para_texto(&self.texto()?)?.replace('\n', "\n\n")),
            Origem::Epub => epub::ler(self.entrada)?,
            Origem::Tabela => dados::para_doc(self.csv()?),
            Origem::Json => dados::para_doc(dados::ler_json(&self.texto()?)?),
            Origem::Imagem => self.da_foto()?,
            Origem::Pdf | Origem::Livro | Origem::ImagemMu => {
                let d = extrair::abrir(self.entrada)?;
                let mut ps = extrair::paginas(&d, figuras, &mut |i, n| (self.andar)(Etapa::Paginas, i, n))?;
                if self.op.ocr {
                    ps = reconhecer::completar(&d, ps, self.motores, &mut |i, n| (self.andar)(Etapa::Reconhecendo, i, n))?;
                }
                let d = paginas::montar(&ps, "");
                if d.blocos.is_empty() {
                    return aviso(SEM_TEXTO);
                }
                d
            }
        })
    }

    fn da_foto(&mut self) -> Result<Doc, Erro> {
        let i = imagem::abrir(self.entrada)?;
        if self.op.ocr
            && let Some(p) = reconhecer::foto(i.clone(), self.motores, &mut |i, n| (self.andar)(Etapa::Reconhecendo, i, n))?
        {
            return Ok(paginas::montar(&[p], ""));
        }
        let (b, _) = imagem::compacta(&imagem::caber(i, 4000), 90)?;
        Ok(Doc::novo(figura_de(b, LARGURA_UTIL).map(Bloco::Figura).into_iter().collect(), ""))
    }
}

/// Uma imagem que o documento chama pelo nome. Só vale o que está na pasta dele ou dentro dela: um arquivo recebido de
/// outra pessoa não pode puxar imagens do resto do computador.
fn vizinha(pasta: &Path, src: &str) -> Option<Vec<u8>> {
    let limpo = sem_porcento(src.split(['#', '?']).next()?);
    let partes: Vec<&str> = limpo.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".").collect();
    if limpo.starts_with(['/', '\\']) || limpo.contains(':') || partes.contains(&"..") {
        return None;
    }
    let pasta = if pasta.as_os_str().is_empty() { Path::new(".") } else { pasta }.canonicalize().ok()?;
    let p = partes.iter().fold(pasta.clone(), |p, x| p.join(x)).canonicalize().ok()?;
    if !p.starts_with(&pasta) {
        return None;
    }
    let b = std::fs::read(p).ok()?;
    if ext_imagem(&b).is_some() {
        return Some(b);
    }
    // O Word e o PDF não mostram os outros formatos
    imagem::ler(&b).and_then(|i| imagem::codificar(&i, "png", 100)).ok()
}
