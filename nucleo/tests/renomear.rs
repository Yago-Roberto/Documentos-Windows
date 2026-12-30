// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
use std::collections::HashSet;

use chrono::{NaiveDate, Utc};
use nucleo::renomear::*;

fn dia(a: i32, m: u32, d: u32, h: u32, min: u32) -> i64 {
    NaiveDate::from_ymd_opt(a, m, d).unwrap().and_hms_opt(h, min, 0).unwrap().and_utc().timestamp_millis()
}

fn regras(f: impl FnOnce(&mut Regras)) -> Regras {
    let mut r = Regras::default();
    f(&mut r);
    r
}

fn conjunto(l: &[&str]) -> HashSet<String> {
    l.iter().map(|x| x.to_string()).collect()
}

fn propostas(l: &[&str], r: &Regras, ocupados: &[&str]) -> Vec<Proposta> {
    propor(&l.iter().map(|n| ParaRenomear::novo(n)).collect::<Vec<_>>(), r, &conjunto(ocupados), &Utc)
}

fn nomes(r: Regras, l: &[&str]) -> Vec<String> {
    propostas(l, &r, &[]).into_iter().map(|p| p.nome).collect()
}

#[test]
fn prefixo_sufixo_e_numero() {
    assert_eq!(nomes(regras(|r| r.antes = "Obra {n} - ".into()), &["b.pdf", "a.pdf"]), ["Obra 02 - b.pdf", "Obra 01 - a.pdf"]);
    assert_eq!(nomes(regras(|r| r.depois = " rev B".into()), &["a.pdf"]), ["a rev B.pdf"]);
    // 2 antes de 10, e a contagem começa onde a pessoa quiser
    let r = regras(|r| (r.novo, r.inicio, r.casas) = ("{n}".into(), 10, 3));
    assert_eq!(nomes(r, &["foto 10.jpg", "foto 1.jpg", "foto 2.jpg"]), ["012.jpg", "010.jpg", "011.jpg"]);
    // Sem extensão e com ponto no começo, o nome inteiro é o nome
    assert_eq!(nomes(regras(|r| r.antes = "x ".into()), &["LEIAME", ".oculto"]), ["x LEIAME", "x .oculto"]);
}

#[test]
fn trocar_texto() {
    let copia = regras(|r| r.procurar = "CÓPIA DE ".into());
    assert_eq!(nomes(copia.clone(), &["Cópia de relatorio final.pdf"]), ["relatorio final.pdf"]);
    assert_eq!(nomes(Regras { maiusculas: true, ..copia }, &["Cópia de x.pdf"]), ["Cópia de x.pdf"]);
    // Sem a chave da expressão, os sinais valem por eles mesmos
    assert_eq!(nomes(regras(|r| (r.procurar, r.trocar) = ("(1)".into(), "$1".into())), &["a(1)b.pdf"]), ["a$1b.pdf"]);
    // A extensão nunca muda
    assert_eq!(nomes(regras(|r| (r.procurar, r.trocar) = ("pdf".into(), "x".into())), &["pdf.pdf"]), ["x.pdf"]);
}

#[test]
fn expressao_regular() {
    let e = |p: &str, t: &str| Regras { procurar: p.into(), trocar: t.into(), regex: true, ..Default::default() };
    assert_eq!(nomes(e(r"^(\d\d)-(\d\d)-(\d{4})", "$3-$2-$1"), &["12-05-2024 planta.pdf"]), ["2024-05-12 planta.pdf"]);
    // Letra logo depois do grupo, grupo 10 que não existe e sinal com barra
    assert_eq!(nomes(e("(a)(b)", r"$2x$10\$1"), &["ab.pdf"]), ["bxa0$1.pdf"]);
    // Um título com sinais de expressão entra como texto
    let a = ParaRenomear { titulo: Some("R$ 1".into()), ..ParaRenomear::novo("a X b.pdf") };
    assert_eq!(propor(&[a], &e("X", "{titulo}"), &HashSet::new(), &Utc)[0].nome, "a R$ 1 b.pdf");
    // Um campo escrito no nome do arquivo não é trocado
    assert_eq!(nomes(regras(|r| r.antes = "p ".into()), &["{n}.pdf"]), ["p {n}.pdf"]);
    assert!(erro_regex(&e("(", "")).is_some() && erro_regex(&e("(a)", "$2")).is_some());
    assert!(erro_regex(&e("(a)(b)", "$2")).is_none() && erro_regex(&regras(|r| r.procurar = "(".into())).is_none());
    assert_eq!(nomes(e("(", "x"), &["(.pdf"]), ["(.pdf"]);
}

#[test]
fn data_e_metadados() {
    let a = ParaRenomear { nome: "x.pdf".into(), data: Some(dia(2024, 5, 12, 14, 30)), titulo: Some("Laudo: bloco A/B".into()), autor: Some("Ana".into()) };
    let p = |r: Regras| propor(std::slice::from_ref(&a), &r, &HashSet::new(), &Utc).remove(0);
    assert_eq!(p(regras(|r| r.novo = "{data} {hora}".into())).nome, "2024-05-12 14-30.pdf");
    assert_eq!(p(regras(|r| r.novo = "{autor} - {titulo}".into())).nome, "Ana - Laudo-bloco A-B.pdf");
    let em = |s| p(regras(|r| r.separar = s)).pasta.unwrap();
    assert_eq!((em(Separar::Mes), em(Separar::Tipo), em(Separar::Autor)), ("2024-05".into(), "PDF".into(), "Ana".into()));
    let sem = propostas(&["y.pdf"], &regras(|r| r.novo = "{titulo}".into()), &[]).remove(0);
    assert_eq!((sem.nome.as_str(), sem.problema.as_deref()), ("y.pdf", Some("Este arquivo não tem título")));
    // Números pela data, e não pelo nome
    let l = [("a.jpg", 2), ("b.jpg", 1)].map(|(n, m)| ParaRenomear { data: Some(dia(2024, m, 1, 0, 0)), ..ParaRenomear::novo(n) });
    let r = regras(|r| (r.novo, r.casas, r.por_data) = ("{n}".into(), 1, true));
    assert!(r.ler_dentro());
    assert_eq!(propor(&l, &r, &HashSet::new(), &Utc).into_iter().map(|p| p.nome).collect::<Vec<_>>(), ["2.jpg", "1.jpg"]);
}

#[test]
fn letras_e_nomes_ruins() {
    assert_eq!(nomes(regras(|r| r.letras = Letras::Iniciais), &["PLANTA D'ÁGUA DO TÉRREO.PDF"]), ["Planta D'água Do Térreo.PDF"]);
    let vazio = propostas(&["abc.pdf"], &regras(|r| r.procurar = "abc".into()), &[]).remove(0);
    assert_eq!(vazio.problema.as_deref(), Some("O nome ficaria vazio"));
    let longo = nomes(regras(|r| r.novo = "ç".repeat(300)), &["a.pdf"]).remove(0);
    assert!(longo.ends_with(".pdf") && longo.len() <= 240);
    // Nomes que o Windows guarda para aparelhos
    assert_eq!(nomes(regras(|r| r.novo = "con".into()), &["a.pdf"]), ["_con.pdf"]);
    assert_eq!(nomes(regras(|r| r.novo = "a?<b>. ".into()), &["LEIAME"]), ["ab"]);
}

#[test]
fn nomes_repetidos() {
    let bons = |l: &[&str], r: Regras, o: &[&str]| propostas(l, &r, o).into_iter().map(|p| p.problema.is_none()).collect::<Vec<_>>();
    let novo = |t: &str| regras(|r| r.novo = t.into());
    assert_eq!(bons(&["a.pdf", "b.pdf"], novo("x"), &[]), [false, false]);
    assert_eq!(bons(&["a.pdf"], novo("X"), &["x.pdf"]), [false]);
    // "a 1" vira "a", que já é de um arquivo da lista que não muda
    assert_eq!(bons(&["a.pdf", "a 1.pdf"], regras(|r| r.procurar = " 1".into()), &[]), [true, false]);
    // O segundo não pode tomar o nome do primeiro, porque o primeiro foi recusado e ficou
    let r = regras(|r| (r.procurar, r.trocar, r.regex) = ("^a?b$".into(), "b".into(), true));
    assert_eq!(bons(&["b.pdf", "ab.pdf"], r, &[]), [true, false]);
    // Na subpasta só conta quem está nela
    let tipo = regras(|r| (r.novo, r.separar) = ("x".into(), Separar::Tipo));
    assert_eq!(bons(&["a.pdf"], tipo.clone(), &["x.pdf"]), [true]);
    assert_eq!(bons(&["a.pdf"], tipo, &["pdf/x.pdf"]), [false]);
}

/// Faz os passos numa pasta de mentira, que recusa nome ocupado como o Windows.
fn fazer(l: &[&str], p: &[Proposta]) -> Vec<String> {
    let mut onde: Vec<String> = l.iter().map(|x| x.to_string()).collect();
    let mut cheios: HashSet<String> = onde.iter().map(|n| n.to_lowercase()).collect();
    for s in passos(&onde.clone(), p, &HashSet::new()) {
        let (i, novo) = match s {
            Passo::Nomear { i, nome } => (i, onde[i].rsplit_once('/').map_or(nome.clone(), |(p, _)| format!("{p}/{nome}"))),
            Passo::Mover { i, pasta } => (i, format!("{pasta}/{}", onde[i])),
        };
        assert!(!cheios.contains(&novo.to_lowercase()), "{} -> {novo}", onde[i]);
        cheios.remove(&onde[i].to_lowercase());
        cheios.insert(novo.to_lowercase());
        onde[i] = novo;
    }
    onde
}

#[test]
fn ordem_dos_passos() {
    let p = |n: &str| match n.split_once('/') {
        Some((pasta, nome)) => Proposta { nome: nome.into(), pasta: Some(pasta.into()), problema: None },
        None => Proposta { nome: n.into(), ..Default::default() },
    };
    for (de, para) in [
        (&["1", "2", "3"][..], &["2", "3", "4"][..]),
        (&["a", "b"], &["b", "a"]),
        (&["a", "b", "c", "d"], &["b", "c", "a", "D"]),
        (&["a", "b", "n"], &["x/n", "y/n", "m"]),
        (&["a", "b"], &["x/a", "b"]),
    ] {
        assert_eq!(fazer(de, &para.iter().map(|n| p(n)).collect::<Vec<_>>()), para);
    }
    let ruim = Proposta { problema: Some("não".into()), ..p("z") };
    assert_eq!(passos(&["a".into(), "b".into()], &[p("c"), ruim], &HashSet::new()).len(), 1);
}

#[test]
fn data_no_nome_do_arquivo() {
    assert_eq!(data_no_nome("IMG_20240512_101500.jpg", &Utc), Some(dia(2024, 5, 12, 10, 15)));
    for n in ["IMG-20240512-WA0001.jpg", "Captura 2024-05-12.png"] {
        assert_eq!(data_no_nome(n, &Utc), Some(dia(2024, 5, 12, 0, 0)), "{n}");
    }
    for n in ["NBR 6118-2026.pdf", "20241399.pdf", "20240231.pdf"] {
        assert_eq!(data_no_nome(n, &Utc), None, "{n}");
    }
}

mod comum;

fn no_disco(pasta: &std::path::Path, l: &[&str]) -> Vec<std::path::PathBuf> {
    l.iter()
        .map(|n| {
            let p = pasta.join(n);
            std::fs::write(&p, n).unwrap();
            p
        })
        .collect()
}

fn proposta(nome: &str, pasta: Option<&str>) -> Proposta {
    Proposta { nome: nome.into(), pasta: pasta.map(Into::into), problema: None }
}

fn dentro(p: &std::path::Path) -> Vec<String> {
    let mut l: Vec<String> = std::fs::read_dir(p).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    l.sort();
    l
}

#[test]
fn renomeia_no_disco_em_roda_e_em_subpasta_e_desfaz() {
    let p = comum::pasta("renomear ção");
    let l = no_disco(&p, &["a.txt", "b.txt", "c.txt"]);
    let o = ocupados(&p, &l);
    assert!(o.is_empty(), "{o:?}");
    let r = aplicar(&l, &[proposta("b.txt", None), proposta("a.txt", None), proposta("ç.txt", Some("2026"))], &o, &mut |_, _| ());
    assert!(r.falhas.is_empty(), "{r:?}");
    assert_eq!(std::fs::read_to_string(p.join("b.txt")).unwrap(), "a.txt");
    assert_eq!(std::fs::read_to_string(p.join("a.txt")).unwrap(), "b.txt");
    assert_eq!(std::fs::read_to_string(p.join("2026/ç.txt")).unwrap(), "c.txt");
    assert!(ocupados(&p, &[]).contains("2026/ç.txt"));
    assert_eq!(desfazer(&r), 0);
    assert_eq!(dentro(&p), ["a.txt", "b.txt", "c.txt"]);
    assert_eq!(std::fs::read_to_string(p.join("a.txt")).unwrap(), "a.txt");
}

#[test]
fn renomear_nunca_passa_por_cima_e_um_erro_nao_para_os_outros() {
    let p = comum::pasta("renomear por cima");
    let l = no_disco(&p, &["a.txt", "b.txt", "c.txt"]);
    let o = ocupados(&p, &l);
    // Depois da prévia, um arquivo apareceu e outro sumiu
    std::fs::write(p.join("novo.txt"), "de outro").unwrap();
    std::fs::remove_file(&l[1]).unwrap();
    let r = aplicar(&l, &[proposta("novo.txt", None), proposta("x.txt", None), proposta("y.txt", None)], &o, &mut |_, _| ());
    assert_eq!(r.falhas.iter().map(|f| f.0).collect::<Vec<_>>(), [0, 1], "{r:?}");
    assert_eq!(dentro(&p), ["a.txt", "novo.txt", "y.txt"]);
    assert_eq!(std::fs::read_to_string(p.join("novo.txt")).unwrap(), "de outro");
    assert_eq!(r.agora[2], p.join("y.txt"));
}
