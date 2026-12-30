// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
mod comum;

use std::path::Path;

use comum::*;
use mupdf::Rect;
use mupdf::pdf::PdfObject;
use nucleo::Erro;
use nucleo::editor::{Campo, Editor};
use nucleo::ferramentas::{juntar, por_senha, tem_senha};
use nucleo::pdf::{abrir_com_senha, buscar, desenhar, letras, sumario};
use nucleo::tarja::sem_texto_alternativo;

fn anotacoes(p: &Path, pagina: i32) -> usize {
    abrir_pdf(p).load_pdf_page(pagina).unwrap().annotations().count()
}

fn achar(e: &Editor, t: &str) -> Vec<nucleo::pdf::Acerto> {
    buscar(e, t, &mut |_, _| true).unwrap()
}

/// Retângulo em volta da primeira vez que [t] aparece.
fn area(e: &Editor, t: &str) -> Rect {
    let f = achar(e, t)[0].faixas[0];
    Rect::new(f[0] - 2.0, f[1], f[6] + 2.0, f[7])
}

#[test]
fn busca_sem_acento_e_sumario() {
    let p = pasta("busca");
    let e = Editor::abrir(&pdf(p.join("a.pdf"), 3, "Boletim"), "").unwrap();
    assert_eq!((achar(&e, "pagina").len(), achar(&e, "CONCRETO  armado").len(), achar(&e, "xyz").len(), achar(&e, " ").len()), (3, 3, 0, 0));
    assert_eq!(buscar(&e, "a", &mut |i, _| i < 1), Err(Erro::Cancelado));
    let e = Editor::abrir(&formulario(p.join("f.pdf")), "").unwrap();
    assert_eq!(sumario(&e).iter().map(|i| i.pagina).collect::<Vec<_>>(), [Some(0), Some(1)]);
}

#[test]
fn anota_desfaz_e_salva() {
    let p = pasta("editor");
    let f = pdf(p.join("b.pdf"), 2, "Boletim");
    let mut e = Editor::abrir(&f, "").unwrap();
    let faixas = achar(&e, "concreto armado")[0].faixas.clone();
    e.marcar(0, &faixas, [1.0, 0.84, 0.29]).unwrap();
    e.tinta(0, &[vec![(100.0, 600.0), (150.0, 620.0), (200.0, 600.0)]], [0.2, 0.4, 0.9], 2.5, 1.0).unwrap();
    e.texto(1, 60.0, 650.0, "Conferir ação", [0.1; 3], 12.0).unwrap();
    assert!(e.alterado() && e.pode_desfazer() && !e.pode_refazer());
    e.desfazer().unwrap();
    assert!(e.pode_refazer());
    let s = p.join("salvo.pdf");
    e.salvar_como(&s).unwrap();
    assert!(!e.alterado());
    assert_eq!((anotacoes(&s, 0), anotacoes(&s, 1), anotacoes(&f, 0)), (2, 0, 0));
    // Refazer depois de salvar ainda vale, e salvar de novo leva a mudança
    e.refazer().unwrap();
    assert!(e.alterado());
    e.salvar().unwrap();
    assert_eq!(anotacoes(&s, 1), 1);
    e.desfazer().unwrap();
    e.desfazer().unwrap();
    e.salvar().unwrap();
    assert_eq!((anotacoes(&s, 0), anotacoes(&s, 1)), (1, 0));
    e.refazer().unwrap();
    e.salvar().unwrap();

    let mut e = Editor::abrir(&s, "").unwrap();
    let i = e.anotacao_em(0, 150.0, 612.0).unwrap().unwrap();
    assert!(!e.e_marcacao(0, i).unwrap() && e.anotacao_em(0, 5.0, 5.0).unwrap().is_none());
    e.apagar_anotacao(0, i).unwrap();
    e.salvar().unwrap();
    assert_eq!(anotacoes(&s, 0), 1);
    assert_eq!(std::fs::read_dir(&p).unwrap().count(), 2, "sobrou arquivo provisório");
}

#[test]
fn avisa_quando_o_arquivo_mudou_ou_nao_da_para_gravar() {
    let p = pasta("mudou");
    let f = pdf(p.join("a.pdf"), 1, "Boletim");
    let mut e = Editor::abrir(&f, "").unwrap();
    e.texto(0, 60.0, 650.0, "Nota", [0.0; 3], 12.0).unwrap();
    assert!(!e.mudou_no_disco());
    let mut b = std::fs::read(&f).unwrap();
    b.push(b'\n');
    std::fs::write(&f, b).unwrap();
    assert!(e.mudou_no_disco());
    e.salvar().unwrap();
    assert!(!e.mudou_no_disco());

    e.texto(0, 60.0, 600.0, "Outra", [0.0; 3], 12.0).unwrap();
    let antes = std::fs::read(&f).unwrap();
    let mut m = std::fs::metadata(&f).unwrap().permissions();
    m.set_readonly(true);
    std::fs::set_permissions(&f, m).unwrap();
    assert!(e.salvar().unwrap_err().to_string().contains("Salvar como"));
    assert!(e.alterado() && std::fs::read(&f).unwrap() == antes);
    assert!(e.salvar_como(&p.join("sem pasta").join("x.pdf")).is_err());
}

/// No Windows, um arquivo aberto por outro programa não pode ser trocado, e a pessoa precisa saber disso.
#[cfg(windows)]
#[test]
fn arquivo_preso_por_outro_programa() {
    use std::os::windows::fs::OpenOptionsExt;
    let p = pasta("preso");
    let f = pdf(p.join("a.pdf"), 1, "Boletim");
    let mut e = Editor::abrir(&f, "").unwrap();
    e.texto(0, 60.0, 650.0, "Nota", [0.0; 3], 12.0).unwrap();
    // 1: deixa os outros lerem, mas não trocarem
    let preso = std::fs::OpenOptions::new().read(true).share_mode(1).open(&f).unwrap();
    let m = e.salvar().unwrap_err().to_string();
    assert!(m.contains("Salvar como"), "{m}");
    assert!(e.alterado());
    drop(preso);
    e.salvar().unwrap();
    assert_eq!(std::fs::read_dir(&p).unwrap().count(), 1);
}

#[test]
fn tarja_apaga_tudo() {
    let p = pasta("tarja");
    let f = pdf(p.join("t.pdf"), 2, "Boletim");
    // Segredo também num comentário, num dado de outro programa, no texto alternativo, no sumário e no título
    let cheio = mudar(&f, p.join("cheio.pdf"), |d| {
        let e = Editor::abrir(&f, "").unwrap();
        let r = area(&e, "cobrimento");
        let mut pg = d.load_pdf_page(0).unwrap();
        let mut a = pg.add_highlight_annotation(r.quad()).unwrap();
        a.set_contents("SEGREDO comentario").unwrap();
        a.update().unwrap();
        pg.update().unwrap();
        d.find_page(0).unwrap().dict_put("PieceInfo", d.new_object_from_str("<</X(SEGREDO programa)>>").unwrap()).unwrap();
        d.catalog().unwrap().dict_put("StructTreeRoot", d.new_object_from_str("<</Alt(SEGREDO alt)>>").unwrap()).unwrap();
        let info = d.new_object_from_str("<</Title(SEGREDO titulo)>>").unwrap();
        let info = d.add_object(&info).unwrap();
        d.trailer().unwrap().dict_put("Info", info).unwrap();
        let mut s = d.new_dict().unwrap();
        s.dict_put("Title", PdfObject::new_string("Sobre o cobrimento").unwrap()).unwrap();
        let s = d.add_object(&s).unwrap();
        let mut o = d.new_dict().unwrap();
        o.dict_put("First", s.clone()).unwrap();
        o.dict_put("Last", s).unwrap();
        let o = d.add_object(&o).unwrap();
        d.catalog().unwrap().dict_put("Outlines", o).unwrap();
    });
    assert!(tudo(&cheio).contains("SEGREDO") && tudo(&cheio).contains("Sobre o cobrimento"));

    let mut e = Editor::abrir(&cheio, "").unwrap();
    let r = area(&e, "cobrimento");
    let da = |e: &Editor, i| e.load_page(i).unwrap().text(Default::default()).unwrap();
    e.tarjar(0, r).unwrap();
    assert!(!da(&e, 0).contains("cobrimento") && da(&e, 0).contains("Página 1 de 2") && da(&e, 1).contains("cobrimento"));
    let meio = (((r.x0 + r.x1) / 2.0) as usize, ((r.y0 + r.y1) / 2.0) as usize);
    assert_eq!(desenhar(&e, 0, 1.0).unwrap().ponto(meio.0, meio.1), [0; 3]);
    // Desfazer traz de volta; uma tarja que encosta na outra não tira o preto dela
    e.desfazer().unwrap();
    assert!(da(&e, 0).contains("cobrimento") && !e.tem_tarja());
    e.tarjar(0, r).unwrap();
    e.tarjar(0, Rect::new(r.x1 - 3.0, r.y0, r.x1 + 30.0, r.y1)).unwrap();
    assert_eq!(desenhar(&e, 0, 1.0).unwrap().ponto(meio.0, meio.1), [0; 3]);

    // O original nunca é trocado
    let antes = std::fs::read(&cheio).unwrap();
    assert!(e.salvar().is_err() && e.salvar_como(&cheio).is_err());
    let s = p.join("tarjado.pdf");
    e.salvar_como(&s).unwrap();
    assert_eq!(std::fs::read(&cheio).unwrap(), antes);
    let t = tudo(&s);
    assert!(!t.contains("SEGREDO") && !t.contains("Sobre o"), "{t}");
    assert_eq!(texto_de(&s).matches("cobrimento").count(), 1, "só a página 2 guarda a linha");
    assert_eq!(anotacoes(&s, 0), 0);
}

#[test]
fn tarja_apaga_campo_de_formulario() {
    let p = pasta("tarja campo");
    let mut e = Editor::abrir(&formulario(p.join("f.pdf")), "").unwrap();
    e.tarjar(1, Rect::new(40.0, 40.0, 300.0, 150.0)).unwrap();
    let s = p.join("s.pdf");
    e.salvar_como(&s).unwrap();
    let t = tudo(&s);
    assert!(!t.contains("SEGREDO da outra") && !t.contains("SEGREDO campo"), "{t}");
    assert_eq!(abrir_pdf(&s).load_pdf_page(0).unwrap().widgets().count(), 5, "a outra página não muda");
}

#[test]
fn texto_alternativo() {
    let t = |s: &str| String::from_utf8(sem_texto_alternativo(s.as_bytes())).unwrap();
    assert_eq!(t("/Span<</ActualText(SEGREDO atual)>>BDC EMC"), "/Span<<>>BDC EMC");
    assert_eq!(t("/P<</MCID 3/Alt (um \\) dois \\\\)>>BDC"), "/P<</MCID 3>>BDC");
    assert_eq!(t("/P<</Alt (um (dois) tres)>>BDC"), "/P<<>>BDC");
    assert_eq!(t("/Span<</ActualText<FEFF00 41>>>BDC"), "/Span<<>>BDC");
    let normal = "BT /F1 12 Tf (Alt e ActualText) Tj ET /ExtGState gs /E1 Do /E<<>>";
    assert_eq!(t(normal), normal);
    assert_eq!(t(&format!("<</Alt({})>>", "a\\)".repeat(200_000))), "<<>>");
}

#[test]
fn seleciona_marca_e_escreve_em_pagina_girada() {
    let p = pasta("girada");
    let f = pdf(p.join("a.pdf"), 1, "Boletim");
    // Metade esquerda vermelha e metade direita azul; o alto é transparente
    let img = png(80, 40, |x, y| [if x < 40 { 255 } else { 0 }, 0, if x < 40 { 0 } else { 255 }, if y < 20 { 0 } else { 255 }]);
    for giro in [0, 90, 180, 270] {
        let g = mudar(&f, p.join(format!("g{giro}.pdf")), |d| d.load_pdf_page(0).unwrap().set_rotation(giro).unwrap());
        let mut e = Editor::abrir(&g, "").unwrap();
        let t = letras(&e, 0).unwrap();
        let q = t.letras[t.buscar("cobrimento")[0].start + 5].cantos;
        let (cx, cy) = ((q[0] + q[6]) / 2.0, (q[1] + q[7]) / 2.0);
        let r = t.palavra(cx, cy).unwrap();
        assert_eq!(t.texto(r.clone()), "cobrimento", "giro {giro}");
        e.marcar(0, &t.faixas(r), [1.0, 0.85, 0.0]).unwrap();
        let m = e.anotacao_em(0, cx, cy).unwrap().unwrap();
        assert!(e.e_marcacao(0, m).unwrap(), "giro {giro}");
        e.desfazer().unwrap();
        assert_eq!(e.anotacao_em(0, cx, cy).unwrap(), None);

        let (w, h) = nucleo::pdf::tamanhos(&e).unwrap()[0];
        let (x, y) = (w / 2.0 - 80.0, h / 2.0);
        let antes = desenhar(&e, 0, 1.0).unwrap();
        e.imagem(0, &img, Rect::new(x, y, x + 160.0, y + 80.0)).unwrap();
        let b = desenhar(&e, 0, 1.0).unwrap();
        let cor = |i: &nucleo::Imagem, dx: f32, dy: f32| i.ponto((x + dx) as usize, (y + dy) as usize);
        assert_eq!((cor(&b, 40.0, 60.0), cor(&b, 120.0, 60.0)), ([255, 0, 0], [0, 0, 255]), "giro {giro}");
        assert_eq!(cor(&b, 40.0, 20.0), cor(&antes, 40.0, 20.0), "o transparente continua, giro {giro}");
        // A imagem é uma anotação: dá para apagar depois de salvar e abrir de novo
        let s = p.join(format!("s{giro}.pdf"));
        e.salvar_como(&s).unwrap();
        let mut r = Editor::abrir(&s, "").unwrap();
        assert_eq!(cor(&desenhar(&r, 0, 1.0).unwrap(), 40.0, 60.0), [255, 0, 0]);
        let i = r.anotacao_em(0, x + 40.0, y + 60.0).unwrap().unwrap();
        r.apagar_anotacao(0, i).unwrap();
        assert_eq!(anotacoes(&s, 0), 1);

        // O texto escrito também sai em pé: mais largo do que alto
        e.desfazer().unwrap();
        e.texto(0, x, y, "HHHHHHHHHHHH", [1.0, 0.0, 0.0], 12.0).unwrap();
        let b = desenhar(&e, 0, 1.0).unwrap();
        let (mut x0, mut x1, mut y0, mut y1) = (b.w, 0, b.h, 0);
        for py in 0..b.h {
            for px in 0..b.w {
                let c = b.ponto(px, py);
                if c[0] > 180 && c[1] < 120 && c[2] < 120 {
                    (x0, x1, y0, y1) = (x0.min(px), x1.max(px), y0.min(py), y1.max(py));
                }
            }
        }
        assert!(y1 > y0 && x1 - x0 > 3 * (y1 - y0), "texto de lado, giro {giro}: {x0}..{x1} {y0}..{y1}");
    }
}

#[test]
fn preenche_formulario() {
    let p = pasta("formulario");
    let f = formulario(p.join("f.pdf"));
    let mut e = Editor::abrir(&f, "").unwrap();
    let (nome, aceito, estado, a, b) = ((100.0, 132.0), (60.0, 182.0), (100.0, 232.0), (60.0, 282.0), (90.0, 282.0));
    assert_eq!(e.tocar_campo(0, nome.0, nome.1).unwrap(), Some(Campo::Texto { valor: "".into(), multilinha: false }));
    e.preencher_campo(0, nome.0, nome.1, "José Ação").unwrap();
    assert_eq!(e.tocar_campo(0, nome.0, nome.1).unwrap(), Some(Campo::Texto { valor: "José Ação".into(), multilinha: false }));
    let escolha = |v: &str| Some(Campo::Escolha { opcoes: vec!["Sao Paulo".into(), "Rio de Janeiro".into()], valor: v.into() });
    assert_eq!(e.tocar_campo(0, estado.0, estado.1).unwrap(), escolha("Sao Paulo"));
    e.preencher_campo(0, estado.0, estado.1, "Rio de Janeiro").unwrap();
    assert_eq!(e.tocar_campo(0, estado.0, estado.1).unwrap(), escolha("Rio de Janeiro"));
    let preto = |e: &Editor, c: (f32, f32)| desenhar(e, 0, 1.0).unwrap().ponto(c.0 as usize, c.1 as usize) == [0; 3];
    assert!(!preto(&e, aceito));
    assert_eq!(e.tocar_campo(0, aceito.0, aceito.1).unwrap(), Some(Campo::Alternado));
    assert!(preto(&e, aceito));
    // Só um botão do grupo fica marcado, e tocar nele de novo não desmarca
    for (c, liga, desliga) in [(a, a, b), (b, b, a), (b, b, a)] {
        e.tocar_campo(0, c.0, c.1).unwrap();
        assert!(preto(&e, liga) && !preto(&e, desliga));
    }
    assert_eq!(e.tocar_campo(0, 500.0, 500.0).unwrap(), None);
    e.salvar().unwrap();
    let t = tudo(&f);
    assert!(t.contains("/V(RJ)") || t.contains("/V (RJ)"), "guarda o código da opção: {t}");
    let mut r = Editor::abrir(&f, "").unwrap();
    assert!(preto(&r, aceito) && preto(&r, b) && !preto(&r, a));
    // Quem abre vê o texto da opção, e não o código
    let t = texto_de(&juntar(&[f], &p.join("j.pdf"), &mut |_, _| true).unwrap());
    assert!(t.contains("Rio de Janeiro") && t.contains("José Ação"), "{t}");
    r.tocar_campo(0, aceito.0, aceito.1).unwrap();
    assert!(!preto(&r, aceito));
    r.desfazer().unwrap();
    assert!(preto(&r, aceito));
}

#[test]
fn salvar_mantem_a_senha() {
    let p = pasta("editor senha");
    let f = por_senha(&pdf(p.join("a.pdf"), 1, "Boletim"), "abc é", &p.join("p.pdf")).unwrap();
    assert_eq!(Editor::abrir(&f, "x").err(), Some(Erro::Senha));
    let mut e = Editor::abrir(&f, "abc é").unwrap();
    e.texto(0, 60.0, 650.0, "Nota", [0.0; 3], 12.0).unwrap();
    // Para imprimir sai uma cópia sem senha, e o documento aberto continua protegido
    let i = e.salvar_copia(&p.join("imprimir.pdf"), true).unwrap();
    assert!(!tem_senha(&i).unwrap() && texto_de(&i).contains("cobrimento") && anotacoes(&i, 0) == 1);
    e.salvar().unwrap();
    assert!(tem_senha(&f).unwrap() && abrir_com_senha(&f, "abc é").is_ok());
}

#[test]
fn arquivos_ruins_viram_erro() {
    let p = pasta("ruins");
    for (n, b) in [("vazio.pdf", &b""[..]), ("lixo.pdf", b"nada"), ("cortado.pdf", b"%PDF-1.7\n1 0 obj\n<<")] {
        std::fs::write(p.join(n), b).unwrap();
        assert!(matches!(Editor::abrir(&p.join(n), ""), Err(Erro::NaoAbre(_))), "{n}");
    }
    assert!(matches!(Editor::abrir(&p.join("não existe.pdf"), ""), Err(Erro::NaoAbre(_))));
}
