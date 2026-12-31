// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Limpar dados ocultos e criar um PDF em branco.
mod comum;

use comum::*;
use nucleo::comentarios::{Forma, Traco, Trechos};
use nucleo::editor::Editor;
use nucleo::ferramentas::{em_branco, imagens_para_pdf};
use nucleo::limpeza::*;
use nucleo::pdf::{abrir, letras, tamanhos};

const TUDO: Limpar = Limpar { dados: true, comentarios: true, anexos: true };

fn jpeg_com_dados() -> Vec<u8> {
    let i = nucleo::imagem::ler(&png(40, 30, |x, y| [x as u8 * 6, y as u8 * 8, 90, 255])).unwrap();
    let b = nucleo::imagem::codificar(&i, "jpg", 90).unwrap();
    let mut r = b[..2].to_vec();
    for (marca, dado) in [(0xE1, b"Exif\0\0SEGREDO gps".as_slice()), (0xFE, b"SEGREDO comentario")] {
        r.extend([0xFF, marca, 0, dado.len() as u8 + 2]);
        r.extend(dado);
    }
    r.extend(&b[2..]);
    r
}

#[test]
fn tira_o_que_nao_aparece() {
    let p = pasta("limpeza");
    let f = pdf(p.join("a.pdf"), 2, "Contrato");
    let mut e = Editor::abrir(&f, "").unwrap();
    let t = letras(&e, 0).unwrap();
    e.tracar(0, Traco::Sublinhar, &t.faixas(t.buscar("fck 30")[0].clone()), [1.0, 0.0, 0.0]).unwrap();
    e.nota(0, 300.0, 300.0, "SEGREDO nota", [1.0, 0.8, 0.0]).unwrap();
    e.forma(1, Forma::Seta, (100.0, 100.0), (200.0, 200.0), [1.0, 0.0, 0.0], 2.0).unwrap();
    e.texto(1, 100.0, 300.0, "Recebido", [0.0; 3], 12.0).unwrap();
    e.salvar().unwrap();
    let com = mudar(&f, p.join("b.pdf"), |d| {
        let info = d.new_object_from_str("<</Author(SEGREDO autor)/Title(SEGREDO titulo)/Producer(SEGREDO prog)/CreationDate(D:20240101)>>").unwrap();
        let info = d.add_object(&info).unwrap();
        d.trailer().unwrap().dict_put("Info", info).unwrap();
        let mut raiz = d.catalog().unwrap();
        let js = d.new_object_from_str("<</S/JavaScript/JS(SEGREDO script)>>").unwrap();
        raiz.dict_put("OpenAction", js).unwrap();
        let xmp = d.add_stream(&mupdf::Buffer::from_copied_bytes(b"<x>SEGREDO xmp</x>").unwrap(), None, false).unwrap();
        raiz.dict_put("Metadata", xmp).unwrap();
        let dentro = d.add_stream(&mupdf::Buffer::from_copied_bytes(b"SEGREDO anexo").unwrap(), None, false).unwrap();
        let mut ef = d.new_dict().unwrap();
        ef.dict_put("F", dentro).unwrap();
        let mut esp = d.new_object_from_str("<</Type/Filespec/F(SEGREDO.txt)>>").unwrap();
        esp.dict_put("EF", ef).unwrap();
        let mut l = d.new_object_from_str("[(SEGREDO.txt)]").unwrap();
        l.array_push(d.add_object(&esp).unwrap()).unwrap();
        let mut a = d.new_dict().unwrap();
        a.dict_put("Names", l).unwrap();
        let mut n = d.new_dict().unwrap();
        n.dict_put("EmbeddedFiles", a).unwrap();
        raiz.dict_put("Names", n).unwrap();
    });
    assert!(tudo(&com).contains("SEGREDO autor"));

    let (s, r) = limpar(&com, TUDO, &p.join("limpo.pdf")).unwrap();
    let s = s.unwrap();
    assert_eq!(r, Achados { dados: vec!["título", "autor", "programa", "datas"], comentarios: 3, anexos: 1, scripts: 1, fotos: 0 });
    assert_eq!(r.frase(), "Saiu: título, autor, programa, datas, 3 comentários, 1 anexo e 1 script");
    assert!(!tudo(&s).contains("SEGREDO"), "sobrou alguma coisa");
    // O que se lê na página continua lá, com o texto que foi escrito nela
    let t = texto_de(&s);
    assert!(t.contains("fck 30 MPa") && paginas(&s) == 2);
    let l = Editor::abrir(&s, "").unwrap().comentarios(&mut Trechos::new()).unwrap();
    assert!(l.len() == 1 && l[0].texto == "Recebido", "{l:?}");
    // De novo não há o que tirar, e nenhum arquivo é criado
    let (x, r) = limpar(&s, TUDO, &p.join("outro.pdf")).unwrap();
    assert!(x.is_none() && r.vazio() && !p.join("outro.pdf").exists(), "{r:?}");
    // Só o que foi pedido
    let (_, r) = limpar(&com, Limpar { dados: false, comentarios: true, anexos: false }, &p.join("c.pdf")).unwrap();
    assert_eq!(r, Achados { comentarios: 3, ..Achados::default() });
    assert!(tudo(&p.join("c.pdf")).contains("SEGREDO autor") && !tudo(&p.join("c.pdf")).contains("SEGREDO nota"));
}

#[test]
fn fotos_perdem_os_dados_e_nada_mais() {
    let p = pasta("limpeza-fotos");
    let f = p.join("foto.pdf");
    let b = jpeg_com_dados();
    imagens_para_pdf(1, |_| Ok(b.clone()), true, &f, &mut |_, _| true).unwrap();
    let cru = |p: &std::path::Path| std::fs::read(p).unwrap().windows(7).any(|j| j == b"SEGREDO");
    assert!(cru(&f));
    let (s, r) = limpar(&f, TUDO, &p.join("limpa.pdf")).unwrap();
    let s = s.unwrap();
    assert_eq!((r.fotos, cru(&s)), (1, false));
    let ver = |p: &std::path::Path| nucleo::pdf::desenhar(&abrir(p).unwrap(), 0, 1.0).unwrap().rgb;
    assert_eq!(ver(&f), ver(&s));
    assert_eq!((jpeg_sem_dados(b"nada"), jpeg_sem_dados(&b[..30])), (None, None));
}

#[test]
fn formulario_continua_funcionando() {
    let p = pasta("limpeza-form");
    let f = formulario(p.join("f.pdf"));
    let d = mudar(&f, p.join("g.pdf"), |d| {
        let i = d.new_object_from_str("<</Author(Ana)>>").unwrap();
        d.trailer().unwrap().dict_put("Info", i).unwrap();
    });
    let (s, _) = limpar(&d, TUDO, &p.join("h.pdf")).unwrap();
    let mut e = Editor::abrir(&s.unwrap(), "").unwrap();
    assert_eq!(e.campos(0).unwrap().len(), Editor::abrir(&f, "").unwrap().campos(0).unwrap().len());
    e.preencher_campo(0, 100.0, 132.0, "Ana").unwrap();
    assert!(tudo(&s_salvo(&mut e, &p)).contains("Ana"));
}

fn s_salvo(e: &mut Editor, p: &std::path::Path) -> std::path::PathBuf {
    let s = p.join("preenchido.pdf");
    e.salvar_como(&s).unwrap();
    s
}

#[test]
fn pdf_em_branco() {
    let p = pasta("em-branco");
    let f = em_branco((842.0, 595.0), 3, &p.join("a.pdf")).unwrap();
    assert_eq!(tamanhos(&abrir(&f).unwrap()).unwrap(), vec![(842.0, 595.0); 3]);
    let mut e = Editor::abrir(&f, "").unwrap();
    e.texto(2, 100.0, 100.0, "Ata", [0.0; 3], 12.0).unwrap();
    e.salvar().unwrap();
    assert!(em_branco((842.0, 595.0), 0, &p.join("b.pdf")).is_err());
}
