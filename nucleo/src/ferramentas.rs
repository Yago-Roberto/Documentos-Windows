// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Operações em PDF. Todas geram arquivos novos e devolvem onde eles ficaram; nenhuma muda o original.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use mupdf::pdf::{Encryption, PdfDocument, PdfGraftMap, PdfObject};
use mupdf::{Buffer, Document, Image, Outline};

use crate::gravar::novo;
use crate::pdf::{A4, abrir_como_pdf, caminho, opcoes};
use crate::{Erro, aviso};

type Progresso<'a> = &'a mut dyn FnMut(usize, usize) -> bool;

fn seguir(p: &mut Progresso, i: usize, n: usize) -> Result<(), Erro> {
    if p(i, n) { Ok(()) } else { Err(Erro::Cancelado) }
}

pub(crate) fn salvar(d: &PdfDocument, destino: &Path) -> Result<PathBuf, Erro> {
    novo(destino, |t| Ok(d.save_with_options(caminho(t)?, opcoes())?))
}

/// Lê "1-3, 5, 8-10" e devolve as páginas, contadas a partir do zero. "5-3" vem de trás para a frente.
pub fn ler_intervalos(t: &str, total: usize) -> Option<Vec<usize>> {
    let pagina = |s: &str| {
        let s = s.trim();
        let n = s.parse::<usize>().ok().filter(|_| s.bytes().all(|b| b.is_ascii_digit()))?;
        (1..=total).contains(&n).then(|| n - 1)
    };
    let mut r = Vec::new();
    for parte in t.split([',', ';']).filter(|p| !p.trim().is_empty()) {
        match parte.split_once(['-', '–']) {
            Some((a, b)) => {
                let (a, b) = (pagina(a)?, pagina(b)?);
                if a <= b { r.extend(a..=b) } else { r.extend((b..=a).rev()) }
            }
            None => r.push(pagina(parte)?),
        }
    }
    (!r.is_empty()).then_some(r)
}

/// Deixa o PDF pronto para dar páginas a outro: as anotações e os campos viram desenho, porque a cópia de página só leva o
/// que está desenhado.
pub(crate) fn abrir_para_copiar(p: &Path) -> Result<PdfDocument, Erro> {
    let mut d = abrir_como_pdf(p)?;
    d.bake(true, true)?;
    Ok(d)
}

/// Copia uma página para o fim de [saida], com os links para a internet. O [mapa] evita repetir fontes e figuras.
fn copiar(saida: &mut PdfDocument, mapa: &mut PdfGraftMap, de: &PdfDocument, pagina: usize) -> Result<(), Erro> {
    let fim = saida.page_count()?;
    copiar_para(saida, mapa, de, pagina, fim)
}

/// Como [`copiar`], pondo a página no lugar [onde].
pub(crate) fn copiar_para(saida: &mut PdfDocument, mapa: &mut PdfGraftMap, de: &PdfDocument, pagina: usize, onde: i32) -> Result<(), Erro> {
    let o = de.find_page(pagina as i32)?;
    let mut nova = saida.new_dict()?;
    nova.dict_put("Type", PdfObject::new_name("Page")?)?;
    for k in ["Contents", "Resources", "MediaBox", "CropBox", "BleedBox", "TrimBox", "ArtBox", "Rotate", "UserUnit"] {
        if let Some(v) = o.get_dict_inheritable(k)? {
            nova.dict_put(k, mapa.graft_object(&v)?)?;
        }
    }
    let mut links = saida.new_array()?;
    for a in lista(o.get_dict("Annots")?)? {
        let uri = a.get_dict("A")?.map(|x| x.get_dict("URI")).transpose()?.flatten();
        if let (Some(uri), Some(rect)) = (uri, a.get_dict("Rect")?) {
            let mut acao = saida.new_dict()?;
            acao.dict_put("S", PdfObject::new_name("URI")?)?;
            acao.dict_put("URI", mapa.graft_object(&uri)?)?;
            let mut l = saida.new_object_from_str("<</Type/Annot/Subtype/Link/Border[0 0 0]>>")?;
            l.dict_put("Rect", mapa.graft_object(&rect)?)?;
            l.dict_put("A", acao)?;
            links.array_push(saida.add_object(&l)?)?;
        }
    }
    if links.len()? > 0 {
        nova.dict_put("Annots", links)?;
    }
    let r = saida.add_object(&nova)?;
    saida.insert_page(onde, &r)?;
    Ok(())
}

fn lista(o: Option<PdfObject>) -> Result<Vec<PdfObject>, Erro> {
    let Some(o) = o.filter(|o| o.is_array().unwrap_or(false)) else { return Ok(Vec::new()) };
    (0..o.len()? as i32).filter_map(|i| o.get_array(i).transpose()).map(|x| Ok(x?)).collect()
}

/// Junta os arquivos na ordem dada. O que não é PDF é convertido antes.
pub fn juntar(arquivos: &[PathBuf], destino: &Path, mut progresso: Progresso) -> Result<PathBuf, Erro> {
    let mut saida = PdfDocument::new();
    for (k, f) in arquivos.iter().enumerate() {
        seguir(&mut progresso, k, arquivos.len())?;
        // Num lote, a pessoa precisa saber qual arquivo deu problema
        let de = abrir_para_copiar(f).map_err(|e| Erro::Aviso(format!("{}: {e}", crate::arquivo::nome(f))))?;
        let mut mapa = saida.new_graft_map()?;
        for i in 0..de.page_count()? as usize {
            copiar(&mut saida, &mut mapa, &de, i)?;
        }
    }
    if saida.page_count()? == 0 {
        return aviso("Escolha pelo menos um arquivo.");
    }
    salvar(&saida, destino)
}

/// Copia só as páginas pedidas, na ordem dada, para um PDF novo. Uma página pode aparecer mais de uma vez.
pub fn extrair(origem: &Path, paginas: &[usize], destino: &Path) -> Result<PathBuf, Erro> {
    if paginas.iter().collect::<HashSet<_>>().len() == paginas.len() {
        return organizar(origem, paginas, &[], destino);
    }
    let de = abrir_para_copiar(origem)?;
    conferir(&de, paginas)?;
    let mut saida = PdfDocument::new();
    let mut mapa = saida.new_graft_map()?;
    for p in paginas {
        copiar(&mut saida, &mut mapa, &de, *p)?;
    }
    salvar(&saida, destino)
}

pub(crate) fn conferir(d: &PdfDocument, paginas: &[usize]) -> Result<(), Erro> {
    let n = d.page_count()? as usize;
    if paginas.is_empty() || paginas.iter().any(|p| *p >= n) {
        return aviso(format!("Escolha páginas de 1 a {n}."));
    }
    Ok(())
}

/// Grava cada página num PDF próprio: "nome - 01.pdf", "nome - 02.pdf"...
pub fn separar(origem: &Path, pasta: &Path, nome: &str, mut progresso: Progresso) -> Result<Vec<PathBuf>, Erro> {
    let de = abrir_para_copiar(origem)?;
    let n = de.page_count()? as usize;
    let casas = n.to_string().len();
    (0..n)
        .map(|i| {
            seguir(&mut progresso, i, n)?;
            let mut saida = PdfDocument::new();
            let mut mapa = saida.new_graft_map()?;
            copiar(&mut saida, &mut mapa, &de, i)?;
            salvar(&saida, &pasta.join(format!("{nome} - {:0>casas$}.pdf", i + 1)))
        })
        .collect()
}

/// Reorganiza as páginas. [ordem] lista as que ficam, na nova ordem e sem repetir; [giros] soma graus às páginas originais.
/// Anotações, formulário e sumário continuam funcionando, e nada das páginas tiradas fica no arquivo.
pub fn organizar(origem: &Path, ordem: &[usize], giros: &[(usize, i32)], destino: &Path) -> Result<PathBuf, Erro> {
    let mut d = abrir_como_pdf(origem)?;
    arrumar(&mut d, ordem, giros)?;
    salvar(&d, destino)
}

/// O trabalho de [`organizar`], num documento aberto.
pub(crate) fn arrumar(d: &mut PdfDocument, ordem: &[usize], giros: &[(usize, i32)]) -> Result<(), Erro> {
    conferir(d, ordem)?;
    if ordem.iter().collect::<HashSet<_>>().len() != ordem.len() {
        return aviso("Há uma página repetida.");
    }
    for (p, graus) in giros {
        conferir(d, &[*p])?;
        let mut pg = d.load_pdf_page(*p as i32)?;
        let atual = pg.rotation()?;
        pg.set_rotation((atual + graus).rem_euclid(360))?;
    }
    let n = d.page_count()? as usize;
    // O que a página herda do grupo em que está precisa ir com ela quando muda de lugar
    let mut paginas = Vec::with_capacity(n);
    for i in 0..n {
        let mut o = d.find_page(i as i32)?;
        for k in ["Resources", "MediaBox", "CropBox", "Rotate"] {
            if o.get_dict(k)?.is_none() && let Some(v) = o.get_dict_inheritable(k)? {
                o.dict_put(k, v)?;
            }
        }
        paginas.push(o);
    }
    let ficam: HashSet<usize> = ordem.iter().copied().collect();
    let saem: Vec<usize> = (0..n).filter(|i| !ficam.contains(i)).collect();
    for i in &saem {
        let mut p = d.load_pdf_page(*i as i32)?;
        for w in p.widgets().collect::<Vec<_>>() {
            p.delete_widget(w)?;
        }
    }
    // Lido antes de mexer nas páginas: depois, um título sem página apontaria para a primeira
    let sumario = d.outlines().unwrap_or_default();
    let mortas: HashSet<i32> = saem.iter().filter_map(|i| paginas[*i].as_indirect().ok()).collect();
    let mut atual: Vec<usize> = (0..n).filter(|i| ficam.contains(i)).collect();
    if !saem.is_empty() {
        d.delete_pages(saem.as_slice())?;
        // Links e sumário ainda apontam para as páginas tiradas; vazias, elas não levam o conteúdo para o arquivo novo
        for i in &saem {
            let o = &mut paginas[*i];
            for _ in 0..o.dict_len()? {
                if let Some(k) = o.get_dict_key(0)? {
                    o.dict_delete(k)?;
                }
            }
        }
        d.catalog()?.dict_delete("StructTreeRoot")?;
        for i in &atual {
            tirar_links(&paginas[*i], &mortas)?;
        }
    }
    for (para, p) in ordem.iter().enumerate() {
        if let Some(de) = atual.iter().position(|x| x == p).filter(|de| *de != para) {
            d.move_page(de, para)?;
            let x = atual.remove(de);
            atual.insert(para, x);
        }
    }
    if !saem.is_empty() && !sumario.is_empty() {
        // O MuPDF apagaria os títulos antigos sem anotar no diário, e desfazer não os traria de volta. Soltos, a gravação os tira
        d.catalog()?.dict_delete("Outlines")?;
        d.set_outlines(&vivos(sumario, ordem))?;
    }
    Ok(())
}

/// Os itens do sumário que ainda levam a algum lugar, com o número novo da página.
fn vivos(l: Vec<Outline>, ordem: &[usize]) -> Vec<Outline> {
    l.into_iter()
        .filter_map(|mut o| {
            let nova = o.dest.and_then(|x| ordem.iter().position(|p| *p == x.loc.page_number as usize));
            let externo = o.dest.is_none() && o.uri.is_some();
            o.dest = nova.and_then(|n| {
                let mut x = o.dest?;
                x.loc.page_number = n as u32;
                Some(x)
            });
            if !externo {
                o.uri = None;
            }
            o.down = vivos(o.down, ordem);
            (o.dest.is_some() || externo || !o.down.is_empty()).then_some(o)
        })
        .collect()
}

/// Tira da página os links que levavam a uma das páginas [mortas].
fn tirar_links(pagina: &PdfObject, mortas: &HashSet<i32>) -> Result<(), Erro> {
    let Some(mut l) = pagina.get_dict("Annots")?.filter(|l| l.is_array().unwrap_or(false)) else { return Ok(()) };
    for i in (0..l.len()? as i32).rev() {
        let Some(a) = l.get_array(i)?.filter(|a| a.is_dict().unwrap_or(false)) else { continue };
        let destino = match a.get_dict("Dest")? {
            Some(d) => Some(d),
            None => a.get_dict("A")?.map(|x| x.get_dict("D")).transpose()?.flatten(),
        };
        let alvo = destino.filter(|d| d.is_array().unwrap_or(false)).map(|d| d.get_array(0)).transpose()?.flatten();
        if alvo.is_some_and(|p| p.is_indirect().unwrap_or(false) && p.as_indirect().is_ok_and(|n| mortas.contains(&n))) {
            l.array_delete(i)?;
        }
    }
    Ok(())
}

/// Compactação sem perda: tira objetos repetidos e aperta fontes e imagens.
pub fn comprimir(origem: &Path, destino: &Path) -> Result<PathBuf, Erro> {
    let d = abrir_como_pdf(origem)?;
    novo(destino, |t| {
        let mut o = opcoes();
        o.set_garbage_level(4).set_compress_fonts(true).set_compress_images(true).set_clean(true);
        Ok(d.save_with_options(caminho(t)?, o)?)
    })
}

/// Monta um PDF com uma imagem por página, em JPEG ou PNG. [a4] encaixa cada uma numa folha A4 com margem; sem isso, a página
/// tem o formato da imagem.
pub fn imagens_para_pdf(
    quantas: usize,
    imagem: impl FnMut(usize) -> Result<Vec<u8>, Erro>,
    a4: bool,
    destino: &Path,
    progresso: Progresso,
) -> Result<PathBuf, Erro> {
    salvar(&album(quantas, imagem, a4, progresso)?, destino)
}

/// O PDF de [`imagens_para_pdf`], ainda na memória.
pub(crate) fn album(
    quantas: usize,
    mut imagem: impl FnMut(usize) -> Result<Vec<u8>, Erro>,
    a4: bool,
    mut progresso: Progresso,
) -> Result<PdfDocument, Erro> {
    const MARGEM: f32 = 28.0;
    if quantas == 0 {
        return aviso("Escolha pelo menos uma imagem.");
    }
    let mut d = PdfDocument::new();
    for i in 0..quantas {
        seguir(&mut progresso, i, quantas)?;
        let img = Image::from_bytes(&imagem(i)?)?;
        let (iw, ih) = (img.width().max(1) as f32, img.height().max(1) as f32);
        let (curto, longo) = A4;
        let (pw, ph) = match (a4, iw > ih) {
            (true, true) => (longo, curto),
            (true, false) => (curto, longo),
            (false, true) => (longo, longo * ih / iw),
            (false, false) => (curto, curto * ih / iw),
        };
        let m = if a4 { MARGEM } else { 0.0 };
        let k = ((pw - 2.0 * m) / iw).min((ph - 2.0 * m) / ih);
        let (w, h) = (iw * k, ih * k);
        let conteudo = format!("q {w:.3} 0 0 {h:.3} {:.3} {:.3} cm /Im0 Do Q", (pw - w) / 2.0, (ph - h) / 2.0);
        let mut x = d.new_dict()?;
        x.dict_put("Im0", d.add_image(&img)?)?;
        let mut res = d.new_dict()?;
        res.dict_put("XObject", x)?;
        let mut p = d.new_object_from_str(&format!("<</Type/Page/MediaBox[0 0 {pw:.3} {ph:.3}]>>"))?;
        p.dict_put("Resources", res)?;
        p.dict_put("Contents", d.add_stream(&Buffer::from_copied_bytes(conteudo.as_bytes())?, None, false)?)?;
        let p = d.add_object(&p)?;
        d.insert_page(d.page_count()?, &p)?;
    }
    Ok(d)
}

/// Um PDF novo com [quantas] páginas vazias de [tamanho] pontos.
pub fn em_branco(tamanho: (f32, f32), quantas: usize, destino: &Path) -> Result<PathBuf, Erro> {
    if !(1..=EM_BRANCO).contains(&quantas) {
        return aviso(format!("Escolha de 1 a {EM_BRANCO} páginas."));
    }
    let mut d = PdfDocument::new();
    for i in 0..quantas {
        let p = d.new_object_from_str(&format!("<</Type/Page/MediaBox[0 0 {:.3} {:.3}]/Resources<<>>>>", tamanho.0, tamanho.1))?;
        let p = d.add_object(&p)?;
        d.insert_page(i as i32, &p)?;
    }
    salvar(&d, destino)
}

/// O máximo de páginas de um PDF em branco.
pub const EM_BRANCO: usize = 500;

fn abrir_original(p: &Path) -> Result<PdfDocument, Erro> {
    let d = Document::open(caminho(p)?).map_err(|e| Erro::NaoAbre(e.to_string()))?;
    if d.is_pdf() { Ok(PdfDocument::try_from(d)?) } else { aviso("Escolha um PDF.") }
}

pub fn tem_senha(p: &Path) -> Result<bool, Erro> {
    Ok(abrir_original(p)?.needs_password()?)
}

/// O que há de errado com uma senha nova, ou nada se ela serve.
pub fn problema_da_senha(s: &str) -> Option<&'static str> {
    if s.is_empty() {
        Some("Escreva uma senha")
    } else if s.len() > 120 {
        // O PDF guarda no máximo 127 bytes
        Some("A senha é longa demais")
    } else if s.chars().any(|c| c.is_control() || c > '\u{FFFF}') {
        // Outros leitores não esperam emojis do jeito que o MuPDF os grava
        Some("Use só letras, números e sinais")
    } else {
        None
    }
}

/// Grava uma cópia que só abre com [senha] (AES de 256 bits) e confere se ela abre mesmo.
pub fn por_senha(origem: &Path, senha: &str, destino: &Path) -> Result<PathBuf, Erro> {
    if let Some(p) = problema_da_senha(senha) {
        return aviso(p);
    }
    let d = abrir_original(origem)?;
    if d.needs_password()? {
        return aviso("Este arquivo já tem senha. Tire a senha antes de pôr outra.");
    }
    if d.trailer()?.get_dict("Encrypt")?.is_some() {
        return aviso("Quem criou este PDF limitou as mudanças nele.");
    }
    novo(destino, |t| {
        let mut o = opcoes();
        o.set_encryption(Encryption::Aes256).set_user_password(senha).set_owner_password(senha);
        d.save_with_options(caminho(t)?, o)?;
        let abre = crate::pdf::abrir(t).err() == Some(Erro::Senha) && crate::pdf::abrir_com_senha(t, senha).is_ok();
        if abre { Ok(()) } else { aviso("Não foi possível pôr esta senha. Tente outra.") }
    })
}

/// Grava uma cópia sem senha. Devolve [`Erro::Senha`] se [senha] não abre o arquivo.
pub fn tirar_senha(origem: &Path, senha: &str, destino: &Path) -> Result<PathBuf, Erro> {
    let mut d = abrir_original(origem)?;
    if d.needs_password()? && !d.authenticate(senha)? {
        return Err(Erro::Senha);
    }
    novo(destino, |t| {
        let mut o = opcoes();
        o.set_encryption(Encryption::None);
        Ok(d.save_with_options(caminho(t)?, o)?)
    })
}
