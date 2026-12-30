// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
mod comum;

use comum::*;
use nucleo::Erro;
use nucleo::ferramentas::*;
use nucleo::pdf::{abrir, abrir_com_senha, sumario};

fn sempre(_: usize, _: usize) -> bool {
    true
}

#[test]
fn intervalos() {
    assert_eq!(ler_intervalos("1-3, 5", 5), Some(vec![0, 1, 2, 4]));
    assert_eq!(ler_intervalos("5 - 4; 1", 5), Some(vec![4, 3, 0]));
    for t in ["0", "7", "abc", "", ",", "1-", "-2", "1-9", "+1", "99999999999999999999-2", "1-99999999999999999999"] {
        assert_eq!(ler_intervalos(t, 5), None, "{t}");
    }
}

#[test]
fn junta_extrai_separa_e_organiza() {
    let p = pasta("ferramentas");
    let (a, b) = (pdf(p.join("a.pdf"), 3, "Boletim"), pdf(p.join("b.pdf"), 2, "Memorial"));
    let foto = p.join("foto.png");
    std::fs::write(&foto, png(120, 80, |_, _| [59, 91, 169, 255])).unwrap();
    let mut vistos = Vec::new();
    let junto = juntar(&[a.clone(), b, foto], &p.join("junto.pdf"), &mut |i, n| {
        vistos.push((i, n));
        true
    })
    .unwrap();
    assert_eq!((paginas(&junto), vistos), (6, vec![(0, 3), (1, 3), (2, 3)]));

    let e = extrair(&junto, &ler_intervalos("5, 1-2", 6).unwrap(), &p.join("ext.pdf")).unwrap();
    assert!(paginas(&e) == 3 && texto_de(&e).trim_start().starts_with("Memorial SP-02"), "{}", texto_de(&e));
    // A mesma página duas vezes também vale
    assert_eq!(paginas(&extrair(&a, &[1, 1, 0], &p.join("dupla.pdf")).unwrap()), 3);

    let partes = separar(&a, &p, "a", &mut sempre).unwrap();
    assert_eq!(partes, [1, 2, 3].map(|k| p.join(format!("a - {k}.pdf"))));
    assert!(partes.iter().all(|f| paginas(f) == 1) && texto_de(&partes[2]).contains("Página 3 de 3"));

    let o = organizar(&a, &[2, 0], &[(0, 90), (2, -90)], &p.join("org.pdf")).unwrap();
    let d = abrir_pdf(&o);
    let giro = |i| d.load_pdf_page(i).unwrap().rotation().unwrap();
    assert_eq!((paginas(&o), giro(0), giro(1)), (2, 270, 90));
    let t = texto_de(&o);
    assert!(t.find("Página 3 de 3").unwrap() < t.find("Página 1 de 3").unwrap() && !t.contains("Página 2 de 3"));

    let c = comprimir(&junto, &p.join("comp.pdf")).unwrap();
    assert!(paginas(&c) == 6 && texto_de(&c).contains("cobrimento"));
}

#[test]
fn nunca_grava_por_cima() {
    let p = pasta("por cima");
    let a = pdf(p.join("a.pdf"), 2, "Boletim");
    let antes = std::fs::read(&a).unwrap();
    assert_eq!(organizar(&a, &[1], &[], &a).unwrap(), p.join("a (2).pdf"));
    assert_eq!(comprimir(&a, &a).unwrap(), p.join("a (3).pdf"));
    assert_eq!(std::fs::read(&a).unwrap(), antes);
    // Cancelar ou falhar não deixa sobra na pasta
    assert_eq!(juntar(&[a.clone(), a.clone()], &p.join("j.pdf"), &mut |i, _| i < 1), Err(Erro::Cancelado));
    let ruim = p.join("ruim.pdf");
    std::fs::write(&ruim, "nada").unwrap();
    let e = juntar(&[a.clone(), ruim], &p.join("j.pdf"), &mut sempre).unwrap_err().to_string();
    assert!(e.starts_with("ruim.pdf: "), "{e}");
    assert!(organizar(&a, &[5], &[], &p.join("j.pdf")).is_err() && organizar(&a, &[], &[], &p.join("j.pdf")).is_err());
    assert_eq!(std::fs::read_dir(&p).unwrap().count(), 4);
}

#[test]
fn organizar_mantem_o_que_funciona_e_nao_leva_o_que_saiu() {
    let p = pasta("organizar");
    let f = formulario(p.join("f.pdf"));
    assert!(tudo(&f).contains("SEGREDO"));
    // Só trocar a ordem mantém tudo, com o sumário apontando para o lugar novo
    let t = organizar(&f, &[1, 0], &[], &p.join("troca.pdf")).unwrap();
    let d = abrir_pdf(&t);
    let s: Vec<_> = sumario(&d).into_iter().map(|i| (i.titulo, i.pagina)).collect();
    assert_eq!(s, [("Primeira".into(), Some(1)), ("SEGREDO dois".into(), Some(0))]);
    assert_eq!((d.load_pdf_page(1).unwrap().widgets().count(), d.load_pdf_page(0).unwrap().widgets().count()), (5, 1));
    assert!(texto_de(&t).contains("Primeira folha"), "o texto usa a fonte herdada");
    // Tirar uma página tira também os campos e os títulos dela
    let e = extrair(&f, &[0], &p.join("um.pdf")).unwrap();
    assert!(!tudo(&e).contains("SEGREDO"), "{}", tudo(&e));
    let d = abrir_pdf(&e);
    assert_eq!((sumario(&d).len(), d.load_pdf_page(0).unwrap().widgets().count()), (1, 5));
    assert_eq!(d.load_page(0).unwrap().links().unwrap().count(), 1, "o link para a página tirada sai");
    // O título acompanha a página dele
    let u = organizar(&f, &[1], &[], &p.join("so a dois.pdf")).unwrap();
    assert_eq!(sumario(&abrir(&u).unwrap()).into_iter().map(|i| (i.titulo, i.pagina)).collect::<Vec<_>>(), [("SEGREDO dois".into(), Some(0))]);
    // Juntar leva o link para a internet
    let j = juntar(&[f.clone(), f], &p.join("j.pdf"), &mut sempre).unwrap();
    let l: Vec<_> = abrir(&j).unwrap().load_page(2).unwrap().links().unwrap().map(|l| l.uri).collect();
    assert_eq!(l, ["https://exemplo.org/a"]);
}

#[test]
fn juntar_nao_perde_anotacoes() {
    let p = pasta("anotacoes");
    let a = mudar(&pdf(p.join("a.pdf"), 1, "Boletim"), p.join("b.pdf"), |d| {
        let mut pg = d.load_pdf_page(0).unwrap();
        let mut n = pg.add_rect_annotation(mupdf::Rect::new(100.0, 400.0, 200.0, 500.0)).unwrap();
        n.set_interior_color(mupdf::color::AnnotationColor::Rgb { red: 1.0, green: 0.0, blue: 0.0 }).unwrap();
        n.update().unwrap();
        pg.update().unwrap();
    });
    let j = juntar(&[a], &p.join("j.pdf"), &mut sempre).unwrap();
    assert_eq!(nucleo::pdf::desenhar(&abrir(&j).unwrap(), 0, 1.0).unwrap().ponto(150, 450), [255, 0, 0]);
}

#[test]
fn fotos_viram_pdf() {
    let p = pasta("fotos");
    let fotos = [png(120, 80, |_, _| [200, 0, 0, 255]), png(60, 90, |_, _| [0, 0, 200, 255])];
    for (a4, tamanhos) in [(true, [(842.0, 595.0), (595.0, 842.0)]), (false, [(842.0, 561.333), (595.0, 892.5)])] {
        let f = imagens_para_pdf(2, |i| Ok(fotos[i].clone()), a4, &p.join("f.pdf"), &mut sempre).unwrap();
        let d = abrir(&f).unwrap();
        for (a, b) in nucleo::pdf::tamanhos(&d).unwrap().iter().zip(tamanhos) {
            assert!((a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1, "{a:?} {b:?}");
        }
        let img = nucleo::pdf::desenhar(&d, 1, 1.0).unwrap();
        assert_eq!(img.ponto(300, 420), [0, 0, 200]);
        assert_eq!(img.ponto(5, 5), if a4 { [255; 3] } else { [0, 0, 200] });
    }
}

#[test]
fn senha_poe_e_tira() {
    let p = pasta("senhas");
    let f = pdf(p.join("s.pdf"), 2, "Boletim");
    for senha in ["simples", "com,vírgula=e \"aspas\"", "ação ç€"] {
        let g = por_senha(&f, senha, &p.join("com.pdf")).unwrap();
        assert!(tem_senha(&g).unwrap());
        assert_eq!(tirar_senha(&g, "errada", &p.join("sem.pdf")), Err(Erro::Senha));
        let l = tirar_senha(&g, senha, &p.join("sem.pdf")).unwrap();
        assert!(!tem_senha(&l).unwrap() && texto_de(&l).contains("cobrimento"));
        assert!(abrir_com_senha(&g, senha).is_ok() && por_senha(&g, "x", &p.join("y.pdf")).is_err());
        // As outras ferramentas explicam o que fazer
        assert!(comprimir(&g, &p.join("z.pdf")).unwrap_err().to_string().contains("Tire a senha"));
    }
    assert_eq!(problema_da_senha("ação ç€ 123"), None);
    for s in ["", "a\nb", "😀", &"x".repeat(121)] {
        assert!(problema_da_senha(s).is_some() && por_senha(&f, s, &p.join("n.pdf")).is_err(), "{s}");
    }
}
