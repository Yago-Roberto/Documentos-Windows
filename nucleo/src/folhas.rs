// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Mudanças nas páginas de um documento aberto. Todas entram no desfazer.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use mupdf::pdf::PdfDocument;
use mupdf::Rect;

use crate::editor::Editor;
use crate::escrita::{BORDA, Escritor, largura, letras};
use crate::ferramentas::{abrir_para_copiar, arrumar, conferir, copiar_para, salvar};
use crate::{Erro, aviso};

/// O que se escreve em cada página.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Formato {
    /// 1
    So,
    /// 1 de 12
    De,
    /// Página 1 de 12
    Pagina,
}

/// Onde o número fica, como a pessoa vê a página.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Canto {
    pub em_cima: bool,
    /// 0 à esquerda, 1 no meio, 2 à direita.
    pub lado: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Numeracao {
    pub canto: Canto,
    pub formato: Formato,
    /// O número da primeira página numerada.
    pub comeco: u32,
}

const LETRA: f32 = 10.0;
/// O menor lado que um corte pode deixar.
const MENOR: f32 = 36.0;

impl Numeracao {
    /// O texto da página que é a [i] entre as [n] numeradas.
    pub fn texto(&self, i: usize, n: usize) -> String {
        let a = self.comeco as usize + i;
        let fim = self.comeco as usize + n - 1;
        match self.formato {
            Formato::So => a.to_string(),
            Formato::De => format!("{a} de {fim}"),
            Formato::Pagina => format!("Página {a} de {fim}"),
        }
    }

    /// Onde o texto começa e a linha em que ele se apoia, numa página de [w] por [h].
    pub fn lugar(&self, texto: &str, w: f32, h: f32) -> Result<(f32, f32), Erro> {
        let largura = largura("Helvetica", texto)? * LETRA;
        let x = match self.canto.lado {
            0 => BORDA,
            1 => (w - largura) / 2.0,
            _ => w - BORDA - largura,
        };
        Ok((x, if self.canto.em_cima { BORDA + LETRA * 0.7 } else { h - BORDA }))
    }
}

/// As páginas em ordem e sem repetir.
fn em_ordem(paginas: &[usize]) -> Vec<usize> {
    paginas.iter().copied().collect::<BTreeSet<_>>().into_iter().collect()
}

/// Põe todas as páginas de [de] a partir do lugar [onde] e diz quantas eram.
fn colocar(d: &mut PdfDocument, de: &PdfDocument, onde: usize) -> Result<usize, Erro> {
    let n = de.page_count()? as usize;
    let mut mapa = d.new_graft_map()?;
    for i in 0..n {
        copiar_para(d, &mut mapa, de, i, (onde + i) as i32)?;
    }
    Ok(n)
}

impl Editor {
    fn total(&self) -> Result<usize, Erro> {
        Ok(self.page_count()? as usize)
    }

    pub fn girar(&mut self, paginas: &[usize], graus: i32) -> Result<(), Erro> {
        conferir(self, paginas)?;
        self.operacao_nas_folhas("Girar", |d| {
            for p in em_ordem(paginas) {
                let mut pg = d.load_pdf_page(p as i32)?;
                let atual = pg.rotation()?;
                pg.set_rotation((atual + graus).rem_euclid(360))?;
            }
            Ok(())
        })
    }

    /// Deixa só as páginas de [ordem], nessa ordem.
    pub fn ordenar(&mut self, ordem: &[usize]) -> Result<(), Erro> {
        self.operacao_nas_folhas("Páginas", |d| arrumar(d, ordem, &[]))
    }

    pub fn excluir(&mut self, paginas: &[usize]) -> Result<(), Erro> {
        conferir(self, paginas)?;
        let ficam: Vec<usize> = (0..self.total()?).filter(|i| !paginas.contains(i)).collect();
        if ficam.is_empty() {
            return aviso("Um documento precisa ter pelo menos uma página.");
        }
        self.ordenar(&ficam)
    }

    /// As páginas num PDF na memória, para colar aqui ou em outro documento. As anotações e os campos vão como desenho.
    pub fn copiar_folhas(&self, paginas: &[usize]) -> Result<Vec<u8>, Erro> {
        conferir(self, paginas)?;
        let mut de = self.copia()?;
        de.bake(true, true)?;
        let mut novo = PdfDocument::new();
        let mut mapa = novo.new_graft_map()?;
        for (i, p) in em_ordem(paginas).into_iter().enumerate() {
            copiar_para(&mut novo, &mut mapa, &de, p, i as i32)?;
        }
        let mut b = Vec::new();
        novo.write_to(&mut b)?;
        Ok(b)
    }

    /// Põe as páginas de [`Editor::copiar_folhas`] a partir do lugar [onde]. Devolve quantas eram.
    pub fn colar_folhas(&mut self, folhas: &[u8], onde: usize) -> Result<usize, Erro> {
        self.colocar_de(&PdfDocument::from_copied_bytes(folhas)?, onde)
    }

    fn colocar_de(&mut self, de: &PdfDocument, onde: usize) -> Result<usize, Erro> {
        let onde = onde.min(self.total()?);
        let mut n = 0;
        self.operacao_nas_folhas("Inserir", |d| {
            n = colocar(d, de, onde)?;
            Ok(())
        })?;
        Ok(n)
    }

    /// Põe todas as páginas de um arquivo a partir do lugar [onde]. O que não é PDF é convertido antes.
    pub fn inserir_arquivo(&mut self, arquivo: &Path, onde: usize) -> Result<usize, Erro> {
        self.colocar_de(&abrir_para_copiar(arquivo)?, onde)
    }

    /// Troca as [paginas] pelas de um arquivo, no lugar da primeira delas. Devolve onde as novas começam e quantas são.
    pub fn substituir_folhas(&mut self, paginas: &[usize], arquivo: &Path) -> Result<(usize, usize), Erro> {
        conferir(self, paginas)?;
        let de = abrir_para_copiar(arquivo)?;
        let saem = em_ordem(paginas);
        let total = self.total()?;
        let mut n = 0;
        self.operacao_nas_folhas("Substituir", |d| {
            n = colocar(d, &de, saem[0])?;
            let ordem: Vec<usize> = (0..total + n).filter(|i| (saem[0]..saem[0] + n).contains(i) || !saem.contains(&if *i < saem[0] { *i } else { *i - n })).collect();
            arrumar(d, &ordem, &[])
        })?;
        Ok((saem[0], n))
    }

    /// Uma página vazia no lugar [onde], do tamanho da vizinha.
    pub fn inserir_em_branco(&mut self, onde: usize) -> Result<(), Erro> {
        let onde = onde.min(self.total()?);
        let b = self.load_page(onde.saturating_sub(1) as i32)?.bounds()?;
        self.operacao_nas_folhas("Página em branco", |d| {
            let p = d.new_object_from_str(&format!("<</Type/Page/MediaBox[0 0 {} {}]/Resources<<>>>>", b.width(), b.height()))?;
            let p = d.add_object(&p)?;
            Ok(d.insert_page(onde as i32, &p)?)
        })
    }

    /// Grava as [paginas] num arquivo novo. O que está aberto não muda, e a senha, se houver, vai junto.
    pub fn extrair_folhas(&self, paginas: &[usize], destino: &Path) -> Result<PathBuf, Erro> {
        let mut c = self.copia()?;
        arrumar(&mut c, &em_ordem(paginas), &[])?;
        salvar(&c, destino)
    }

    /// Escreve o número em cada uma das [paginas], no conteúdo delas.
    pub fn numerar(&mut self, paginas: &[usize], como: &Numeracao) -> Result<(), Erro> {
        conferir(self, paginas)?;
        let paginas = em_ordem(paginas);
        self.operacao("Numerar", None, |d| {
            let (e, fonte) = (Escritor::novo(d)?, Escritor::fonte(d, "Helvetica")?);
            for (i, p) in paginas.iter().enumerate() {
                let pg = d.load_pdf_page(*p as i32)?;
                let b = pg.bounds()?;
                let texto = como.texto(i, paginas.len());
                let (x, y) = como.lugar(&texto, b.width(), b.height())?;
                let s = format!("0 g BT /DocNumero {LETRA} Tf {x} {} Td <{}> Tj ET", b.height() - y, letras(&texto)?);
                e.por(d, &pg, if como.canto.em_cima { "Header" } else { "Footer" }, &s, &[("Font", "DocNumero", &fonte)])?;
            }
            Ok(())
        })
    }

    /// Tira das [paginas] uma faixa de cada lado: esquerda, alto, direita e baixo, em pontos e como a pessoa vê a página.
    /// O que fica de fora some da tela e do papel, mas continua no arquivo. Página pequena demais para o corte fica como está.
    pub fn cortar(&mut self, paginas: &[usize], faixas: [f32; 4]) -> Result<(), Erro> {
        conferir(self, paginas)?;
        let area = |b: Rect| Rect::new(b.x0 + faixas[0].max(0.0), b.y0 + faixas[1].max(0.0), b.x1 - faixas[2].max(0.0), b.y1 - faixas[3].max(0.0));
        let mut cabem = Vec::new();
        for p in em_ordem(paginas) {
            let a = area(self.load_page(p as i32)?.bounds()?);
            if a.x1 - a.x0 >= MENOR && a.y1 - a.y0 >= MENOR {
                cabem.push(p);
            }
        }
        if cabem.is_empty() {
            return aviso("Sobraria pouco da página. Escolha uma área maior.");
        }
        self.operacao_nas_folhas("Cortar", |d| {
            for p in cabem {
                let pg = d.load_pdf_page(p as i32)?;
                let r = area(pg.bounds()?).transform(&pg.ctm()?.invert().ok_or(Erro::Falhou("página sem tamanho".into()))?);
                pg.object().dict_put("CropBox", d.new_object_from_str(&format!("[{} {} {} {}]", r.x0, r.y0, r.x1, r.y1))?)?;
            }
            Ok(())
        })
    }
}
