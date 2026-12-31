// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Um PDF aberto para editar, com desfazer e refazer.

use std::ops::Deref;
use std::path::{Path, PathBuf};

use mupdf::pdf::{Encryption, PdfAnnotationType, PdfDocument, PdfObject, WidgetType};
use mupdf::{Image, Point, Quad, Rect};

use crate::gravar::{Marca, novo, substituir};
use crate::pdf::{caminho, letras, opcoes};
use crate::{Erro, aviso, tarja};

/// Vermelho, verde e azul, de 0 a 1.
pub type Cor = [f32; 3];

/// O que a pessoa tocou num formulário.
#[derive(Debug, Clone, PartialEq)]
pub enum Campo {
    Texto { valor: String, multilinha: bool },
    /// [opcoes] são os textos para mostrar.
    Escolha { opcoes: Vec<String>, valor: String },
    /// Caixa ou botão de opção: já mudou.
    Alternado,
}

/// Uma mudança feita. O [id] diz se o documento está como foi salvo.
struct Passo {
    id: u64,
    /// Mudou o número, a ordem ou o tamanho das páginas.
    folhas: bool,
    tarja: Option<(usize, Rect, String)>,
}

pub struct Editor {
    doc: PdfDocument,
    senha: String,
    passos: Vec<Passo>,
    /// Quantos passos estão valendo; os outros foram desfeitos.
    valem: usize,
    ultimo: u64,
    salvo: u64,
    /// As páginas mudaram desde a última pergunta.
    folhas_mudaram: bool,
    pub caminho: PathBuf,
    marca: Marca,
}

impl Deref for Editor {
    type Target = PdfDocument;
    fn deref(&self) -> &PdfDocument {
        &self.doc
    }
}

impl Editor {
    /// Abre um PDF. Sem a [senha] certa, devolve [`Erro::Senha`].
    ///
    /// O arquivo é lido inteiro para a memória: assim ele não fica preso, e o Windows deixa salvar por cima dele.
    pub fn abrir(p: &Path, senha: &str) -> Result<Editor, Erro> {
        let marca = Marca::de(p);
        let bytes = std::fs::read(p).map_err(|e| Erro::NaoAbre(e.to_string()))?;
        Ok(Editor { marca, ..Editor::dos_bytes(&bytes, p, senha)? })
    }

    fn dos_bytes(bytes: &[u8], p: &Path, senha: &str) -> Result<Editor, Erro> {
        let mut doc = PdfDocument::from_copied_bytes(bytes).map_err(|e| Erro::NaoAbre(e.to_string()))?;
        if doc.needs_password()? && !doc.authenticate(senha)? {
            return Err(Erro::Senha);
        }
        if doc.page_count().map_err(|e| Erro::NaoAbre(e.to_string()))? < 1 {
            return Err(Erro::NaoAbre("ele não tem nenhuma página".into()));
        }
        doc.enable_journal()?;
        Ok(Editor { doc, senha: senha.into(), passos: Vec::new(), valem: 0, ultimo: 0, salvo: 0, folhas_mudaram: false, caminho: p.into(), marca: Marca::de(p) })
    }

    /// Uma operação que mexe nas páginas em si. Uma tarja guarda o número da página dela, por isso as duas não se misturam.
    pub(crate) fn operacao_nas_folhas(&mut self, nome: &str, f: impl FnOnce(&mut PdfDocument) -> Result<(), Erro>) -> Result<(), Erro> {
        if self.tem_tarja() {
            return aviso("Salve o documento tarjado antes de mudar as páginas.");
        }
        self.operacao(nome, None, f)?;
        if let Some(p) = self.passos.last_mut() {
            p.folhas = true;
        }
        self.folhas_mudaram = true;
        Ok(())
    }

    /// Se o número, a ordem ou o tamanho das páginas mudou desde a última vez que se perguntou.
    pub fn folhas_mudaram(&mut self) -> bool {
        std::mem::take(&mut self.folhas_mudaram)
    }

    pub(crate) fn operacao<T>(
        &mut self,
        nome: &str,
        tarja: Option<(usize, Rect, String)>,
        f: impl FnOnce(&mut PdfDocument) -> Result<T, Erro>,
    ) -> Result<T, Erro> {
        self.doc.begin_operation(nome)?;
        match f(&mut self.doc) {
            Ok(r) => {
                self.doc.end_operation()?;
                self.passos.truncate(self.valem);
                self.ultimo += 1;
                self.passos.push(Passo { id: self.ultimo, folhas: false, tarja });
                self.valem += 1;
                Ok(r)
            }
            Err(e) => {
                self.doc.abandon_operation()?;
                Err(e)
            }
        }
    }

    /// Marca os trechos de linha dados pelos cantos, na ordem de [`crate::selecao::Letra::cantos`].
    pub fn marcar(&mut self, pagina: usize, faixas: &[[f32; 8]], cor: Cor) -> Result<(), Erro> {
        if faixas.is_empty() {
            return Ok(());
        }
        let ponto = |f: &[f32; 8], i: usize| Point::new(f[i], f[i + 1]);
        let quads: Vec<Quad> = faixas.iter().map(|f| Quad::new(ponto(f, 0), ponto(f, 2), ponto(f, 4), ponto(f, 6))).collect();
        self.operacao("Marcar", None, |d| {
            let mut p = d.load_pdf_page(pagina as i32)?;
            let mut a = p.add_highlight_annotation(quads)?;
            a.set_color(rgb(cor))?;
            a.update()?;
            p.update()?;
            Ok(())
        })
    }

    pub fn tinta(&mut self, pagina: usize, tracos: &[Vec<(f32, f32)>], cor: Cor, espessura: f32, opacidade: f32) -> Result<(), Erro> {
        let tracos: Vec<Vec<Point>> =
            tracos.iter().filter(|t| !t.is_empty()).map(|t| t.iter().map(|p| Point::new(p.0, p.1)).collect()).collect();
        if tracos.is_empty() {
            return Ok(());
        }
        self.operacao("Caneta", None, |d| {
            let mut p = d.load_pdf_page(pagina as i32)?;
            let mut a = p.add_ink_annotation(tracos)?;
            a.set_color(rgb(cor))?;
            a.set_border_width(espessura)?;
            if opacidade < 1.0 {
                a.set_opacity(opacidade)?;
            }
            a.update()?;
            p.update()?;
            Ok(())
        })
    }

    /// Escreve na página a partir do canto ([x], [y]).
    pub fn texto(&mut self, pagina: usize, x: f32, y: f32, conteudo: &str, cor: Cor, tamanho: f32) -> Result<(), Erro> {
        if conteudo.trim().is_empty() {
            return Ok(());
        }
        let largura = conteudo.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32;
        let (w, h) = ((largura * tamanho * 0.55 + 12.0).clamp(40.0, 400.0), conteudo.lines().count() as f32 * tamanho * 1.25 + 8.0);
        self.operacao("Texto", None, |d| {
            let mut p = d.load_pdf_page(pagina as i32)?;
            let mut a = p.add_free_text_annotation(Rect::new(x, y, x + w, y + h), conteudo)?;
            a.set_default_appearance("Helv", tamanho, Some(rgb(cor)))?;
            a.set_border_width(0.0)?;
            a.update()?;
            p.update()?;
            Ok(())
        })
    }

    /// Põe uma imagem na página, com a transparência dela. [area] e a imagem estão como a pessoa vê a página.
    pub fn imagem(&mut self, pagina: usize, png: &[u8], area: Rect) -> Result<(), Erro> {
        let img = Image::from_bytes(png)?;
        self.operacao("Imagem", None, |d| {
            let p = d.load_pdf_page(pagina as i32)?;
            // A página é desenhada e depois girada; o desenho gira ao contrário para a imagem ficar em pé
            let matriz = match p.rotation()?.rem_euclid(360) {
                90 => "0 1 -1 0 0 0",
                180 => "-1 0 0 -1 0 0",
                270 => "0 -1 1 0 0 0",
                _ => "1 0 0 1 0 0",
            };
            let r = area.transform(&p.ctm()?.invert().ok_or(Erro::Falhou("página sem tamanho".into()))?);
            let mut x = d.new_dict()?;
            x.dict_put("Im0", d.add_image(&img)?)?;
            let mut res = d.new_dict()?;
            res.dict_put("XObject", x)?;
            let mut forma = d.new_object_from_str(&format!("<</Type/XObject/Subtype/Form/BBox[0 0 1 1]/Matrix[{matriz}]>>"))?;
            forma.dict_put("Resources", res)?;
            let forma = d.add_stream(&mupdf::Buffer::from_copied_bytes(b"/Im0 Do")?, Some(&forma), false)?;
            let mut ap = d.new_dict()?;
            ap.dict_put("N", forma)?;
            // F 4: aparece também na impressão
            let mut a = d.new_object_from_str(&format!("<</Type/Annot/Subtype/Stamp/F 4/Rect[{} {} {} {}]>>", r.x0, r.y0, r.x1, r.y1))?;
            a.dict_put("AP", ap)?;
            let a = d.add_object(&a)?;
            let mut o = p.object();
            let mut l = match o.get_dict("Annots")? {
                Some(l) if l.is_array()? => l.copy_array()?,
                _ => d.new_array()?,
            };
            l.array_push(a)?;
            o.dict_put("Annots", l)?;
            Ok(())
        })
    }

    /// Cobre [area] de preto e apaga o que havia ali, inclusive as cópias escondidas do texto.
    pub fn tarjar(&mut self, pagina: usize, area: Rect) -> Result<(), Erro> {
        if area.is_empty() || !area.is_valid() {
            return Ok(());
        }
        let anteriores: Vec<Rect> = self.tarjas().filter(|t| t.0 == pagina).map(|t| t.1).collect();
        let t = letras(&self.doc, pagina as i32)?;
        let dentro = |l: &crate::selecao::Letra| area.contains((l.cantos[0] + l.cantos[6]) / 2.0, (l.cantos[1] + l.cantos[7]) / 2.0);
        let mut escondido = String::new();
        for l in &t.linhas {
            escondido.extend(t.letras[l.inicio..l.fim].iter().filter(|l| dentro(l)).map(|l| l.c));
            escondido.push(' ');
        }
        self.operacao("Tarjar", Some((pagina, area, escondido)), |d| tarja::aplicar(d, pagina as i32, area, &anteriores))
    }

    fn tarjas(&self) -> impl Iterator<Item = &(usize, Rect, String)> {
        self.passos[..self.valem].iter().filter_map(|p| p.tarja.as_ref())
    }

    /// Com tarja, o documento só pode ser salvo num arquivo novo.
    pub fn tem_tarja(&self) -> bool {
        self.tarjas().next().is_some()
    }

    /// A anotação de cima sob o ponto: o número dela na página.
    pub fn anotacao_em(&self, pagina: usize, x: f32, y: f32) -> Result<Option<usize>, Erro> {
        let p = self.doc.load_pdf_page(pagina as i32)?;
        let mut r = None;
        for (i, a) in p.annotations().enumerate() {
            if !matches!(a.r#type()?, PdfAnnotationType::Link | PdfAnnotationType::Popup) && a.bounds()?.contains(x, y) {
                r = Some(i);
            }
        }
        Ok(r)
    }

    /// Se a anotação é uma marcação de texto.
    pub fn e_marcacao(&self, pagina: usize, indice: usize) -> Result<bool, Erro> {
        let p = self.doc.load_pdf_page(pagina as i32)?;
        Ok(p.annotations().nth(indice).is_some_and(|a| a.r#type().is_ok_and(|t| t == PdfAnnotationType::Highlight)))
    }

    pub fn apagar_anotacao(&mut self, pagina: usize, indice: usize) -> Result<(), Erro> {
        self.operacao("Apagar", None, |d| {
            let mut p = d.load_pdf_page(pagina as i32)?;
            if let Some(a) = p.annotations().nth(indice) {
                p.delete_annotation(a)?;
                p.update()?;
            }
            Ok(())
        })
    }

    /// Toca num campo de formulário. Caixas e botões de opção mudam na hora; texto e lista pedem o valor novo.
    pub fn tocar_campo(&mut self, pagina: usize, x: f32, y: f32) -> Result<Option<Campo>, Erro> {
        let p = self.doc.load_pdf_page(pagina as i32)?;
        let Some(w) = p.widgets().find(|w| w.annotation().bounds().is_ok_and(|b| b.contains(x, y))) else { return Ok(None) };
        if w.is_readonly()? {
            return Ok(None);
        }
        let valor = w.value()?.unwrap_or_default();
        let o = w.annotation().object();
        let bandeiras = w.field_flags()?;
        let r = match w.r#type()? {
            WidgetType::Text => Campo::Texto { valor, multilinha: bandeiras.contains(mupdf::pdf::FieldFlags::MULTILINE) },
            WidgetType::Combobox | WidgetType::Listbox => {
                let opcoes = opcoes_do_campo(&o)?;
                let valor = opcoes.iter().find(|x| x.0 == valor).map_or(valor, |x| x.1.clone());
                Campo::Escolha { opcoes: opcoes.into_iter().map(|x| x.1).collect(), valor }
            }
            WidgetType::Checkbox | WidgetType::RadioButton => {
                let Some(ligado) = estado_ligado(&o)? else { return Ok(None) };
                let agora = o.get_dict("AS")?.map(|v| v.as_name()).transpose()?.unwrap_or_default();
                let estava = agora == ligado.as_bytes();
                drop((w, p));
                if estava && bandeiras.contains(mupdf::pdf::FieldFlags::NO_TOGGLE_TO_OFF) {
                    return Ok(Some(Campo::Alternado));
                }
                let novo = if estava { "Off" } else { &ligado };
                self.operacao("Formulário", None, |_| {
                    let mut grupo = o;
                    for _ in 0..16 {
                        match grupo.get_dict("Parent")?.filter(|_| grupo.get_dict("T").is_ok_and(|t| t.is_none())) {
                            Some(pai) => grupo = pai,
                            None => break,
                        }
                    }
                    grupo.dict_put("V", PdfObject::new_name(novo)?)?;
                    ligar(grupo, novo, 0)
                })?;
                Campo::Alternado
            }
            _ => return Ok(None),
        };
        Ok(Some(r))
    }

    /// Escreve [valor] no campo sob o ponto. Numa lista, é o texto mostrado da opção.
    pub fn preencher_campo(&mut self, pagina: usize, x: f32, y: f32, valor: &str) -> Result<(), Erro> {
        self.operacao("Formulário", None, |d| {
            let mut p = d.load_pdf_page(pagina as i32)?;
            let Some(mut w) = p.widgets().find(|w| w.annotation().bounds().is_ok_and(|b| b.contains(x, y))) else { return Ok(()) };
            if !w.set_value(d, valor, true)? {
                return aviso("Este campo não aceita este valor.");
            }
            w.update()?;
            p.update()?;
            // O desenho mostra o texto da opção, mas o arquivo guarda o código dela
            let mut o = w.annotation().object();
            let codigo = opcoes_do_campo(&o)?.into_iter().find(|x| x.1 == valor && x.0 != valor);
            if let Some((codigo, _)) = codigo {
                for _ in 0..16 {
                    match o.get_dict("Parent")?.filter(|_| o.get_dict("V").is_ok_and(|v| v.is_none())) {
                        Some(pai) => o = pai,
                        None => break,
                    }
                }
                o.dict_put("V", PdfObject::new_string(&codigo)?)?;
            }
            Ok(())
        })
    }

    /// Onde estão os campos de formulário da página, para a tela realçar.
    pub fn campos(&self, pagina: usize) -> Result<Vec<Rect>, Erro> {
        let p = self.doc.load_pdf_page(pagina as i32)?;
        Ok(p.widgets().filter(|w| !w.is_readonly().unwrap_or(true)).filter_map(|w| w.annotation().bounds().ok()).collect())
    }

    /// O retângulo de uma anotação achada por [`Editor::anotacao_em`].
    pub fn caixa_da_anotacao(&self, pagina: usize, indice: usize) -> Result<Option<Rect>, Erro> {
        let p = self.doc.load_pdf_page(pagina as i32)?;
        Ok(p.annotations().nth(indice).map(|a| a.bounds()).transpose()?)
    }

    pub fn pode_desfazer(&self) -> bool {
        self.valem > 0
    }

    pub fn pode_refazer(&self) -> bool {
        self.valem < self.passos.len()
    }

    pub fn desfazer(&mut self) -> Result<(), Erro> {
        if self.pode_desfazer() {
            self.doc.undo()?;
            self.valem -= 1;
            self.folhas_mudaram |= self.passos[self.valem].folhas;
        }
        Ok(())
    }

    pub fn refazer(&mut self) -> Result<(), Erro> {
        if self.pode_refazer() {
            self.doc.redo()?;
            self.folhas_mudaram |= self.passos[self.valem].folhas;
            self.valem += 1;
        }
        Ok(())
    }

    fn versao(&self) -> u64 {
        self.valem.checked_sub(1).map_or(0, |i| self.passos[i].id)
    }

    /// Se há mudanças que não estão no arquivo.
    pub fn alterado(&self) -> bool {
        self.versao() != self.salvo
    }

    /// Se outro programa mexeu no arquivo depois que ele foi aberto ou salvo. Pergunte antes de salvar por cima.
    pub fn mudou_no_disco(&self) -> bool {
        Marca::de(&self.caminho) != self.marca
    }

    /// O documento como está agora, solto do que está aberto e do desfazer.
    pub(crate) fn copia(&self) -> Result<PdfDocument, Erro> {
        let mut b = Vec::new();
        let mut o = opcoes();
        o.set_garbage_level(0);
        self.doc.write_to_with_options(&mut b, o)?;
        let mut c = PdfDocument::from_copied_bytes(&b)?;
        if c.needs_password()? && !c.authenticate(&self.senha)? {
            return aviso("Não foi possível preparar o arquivo.");
        }
        Ok(c)
    }

    /// Grava o documento como está. O que está aberto não muda, para desfazer continuar valendo: a limpeza é feita numa cópia.
    fn gravar(&self, saida: &Path, sem_senha: bool) -> Result<(), Erro> {
        let c = self.copia()?;
        if self.tem_tarja() {
            tarja::limpar_documento(&c, &self.tarjas().map(|t| t.2.clone()).collect::<Vec<_>>())?;
        }
        let mut o = opcoes();
        if sem_senha {
            o.set_encryption(Encryption::None);
        }
        Ok(c.save_with_options(caminho(saida)?, o)?)
    }

    /// Salva por cima do arquivo aberto.
    pub fn salvar(&mut self) -> Result<(), Erro> {
        if self.tem_tarja() {
            return aviso("Um documento com tarja é salvo num arquivo novo, para o original não se perder. Use Salvar como.");
        }
        substituir(&self.caminho, |t| self.gravar(t, false))?;
        self.salvo = self.versao();
        self.marca = Marca::de(&self.caminho);
        Ok(())
    }

    /// Salva em [destino], que a pessoa escolheu, e passa a trabalhar nele. O original com tarja nunca é trocado.
    pub fn salvar_como(&mut self, destino: &Path) -> Result<(), Erro> {
        let mesmo = std::fs::canonicalize(destino).is_ok_and(|d| std::fs::canonicalize(&self.caminho).is_ok_and(|c| c == d));
        if mesmo && self.tem_tarja() {
            return aviso("Escolha outro nome: o original fica sem a tarja.");
        }
        substituir(destino, |t| self.gravar(t, false))?;
        self.caminho = destino.into();
        self.salvo = self.versao();
        self.marca = Marca::de(destino);
        Ok(())
    }

    /// Grava um arquivo novo com as [areas] tarjadas. O que está aberto não muda e continua podendo ser salvo.
    pub fn tarjado(&self, areas: &[(usize, Rect)], destino: &Path) -> Result<PathBuf, Erro> {
        let mut b = Vec::new();
        let mut o = opcoes();
        o.set_garbage_level(0);
        self.doc.write_to_with_options(&mut b, o)?;
        let mut c = Editor::dos_bytes(&b, &self.caminho, &self.senha)?;
        drop(b);
        for (pagina, area) in areas {
            c.tarjar(*pagina, *area)?;
        }
        c.salvar_copia(destino, false)
    }

    /// Grava uma cópia num arquivo novo, sem mudar o que está aberto. [sem_senha] serve para imprimir.
    pub fn salvar_copia(&self, destino: &Path, sem_senha: bool) -> Result<PathBuf, Erro> {
        novo(destino, |t| self.gravar(t, sem_senha))
    }
}

fn rgb(c: Cor) -> mupdf::color::AnnotationColor {
    mupdf::color::AnnotationColor::Rgb { red: c[0], green: c[1], blue: c[2] }
}

/// O nome do estado marcado de uma caixa ou botão de opção.
fn estado_ligado(o: &PdfObject) -> Result<Option<String>, Erro> {
    let Some(n) = o.get_dict("AP")?.map(|a| a.get_dict("N")).transpose()?.flatten() else { return Ok(None) };
    for i in 0..n.dict_len()? as i32 {
        if let Some(k) = n.get_dict_key(i)? {
            let k = String::from_utf8_lossy(&k.as_name()?).into_owned();
            if k != "Off" {
                return Ok(Some(k));
            }
        }
    }
    Ok(None)
}

/// Liga os quadros do grupo que têm o estado [novo] e desliga os outros.
fn ligar(mut o: PdfObject, novo: &str, nivel: usize) -> Result<(), Erro> {
    match o.get_dict("Kids")? {
        Some(filhos) if nivel < 16 => {
            for i in 0..filhos.len()? as i32 {
                filhos.get_array(i)?.map_or(Ok(()), |f| ligar(f, novo, nivel + 1))?;
            }
            Ok(())
        }
        _ => {
            let este = estado_ligado(&o)?.is_some_and(|e| e == novo);
            Ok(o.dict_put("AS", PdfObject::new_name(if este { novo } else { "Off" })?)?)
        }
    }
}

/// Código e texto de cada opção de uma lista.
fn opcoes_do_campo(o: &PdfObject) -> Result<Vec<(String, String)>, Erro> {
    let Some(l) = o.get_dict_inheritable("Opt")?.filter(|l| l.is_array().unwrap_or(false)) else { return Ok(Vec::new()) };
    let mut r = Vec::new();
    for i in 0..l.len()? as i32 {
        let Some(x) = l.get_array(i)? else { continue };
        if !x.is_array()? {
            let t = x.as_string_lossy()?;
            r.push((t.clone(), t));
        } else if let (Some(a), Some(b)) = (x.get_array(0)?, x.get_array(1)?) {
            r.push((a.as_string_lossy()?, b.as_string_lossy()?));
        }
    }
    Ok(r)
}
