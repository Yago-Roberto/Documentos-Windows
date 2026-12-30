// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! CSV, JSON, XLSX, legendas, formatos e codificações.

use std::io::Read;

use nucleo::conv::dados::*;
use nucleo::conv::{formatos, legendas, texto};

fn t(l: &[&str]) -> Vec<String> {
    l.iter().map(|x| x.to_string()).collect()
}

#[test]
fn csv_escolhe_separador_e_volta_igual() {
    let s = "Elemento;Seção;Nota\nV1;15x40;\"3 ø10; com \"\"gancho\"\"\"\nV2;12,5;\n";
    assert_eq!(separador(s), ';');
    let l = ler_csv(s, None);
    assert_eq!(l[1][2], "3 ø10; com \"gancho\"");
    assert_eq!(ler_csv(&gravar_csv(&l, ','), Some(',')), l);
    assert_eq!(ler_csv("sep=|\r\na|b\r\n", None), vec![t(&["a", "b"])]);
    assert_eq!(ler_csv("", None), Vec::<Vec<String>>::new());
}

#[test]
fn json_para_tabela_e_volta() {
    let l = ler_json(r#"{"total":1,"itens":[{"nome":"Aço \"CA-50\"","peso":0.617,"dim":{"d":10}},{"nome":"Fio","ok":true}]}"#).unwrap();
    assert_eq!(l[0], t(&["nome", "peso", "dim.d", "ok"]));
    assert_eq!(l[1], t(&["Aço \"CA-50\"", "0.617", "10", ""]));
    assert_eq!(ler_json(&gravar_json(&l)).unwrap(), l);
    assert_eq!(ler_json(r#"["\ud83d\ude00 ok"]"#).unwrap()[1], t(&["😀 ok"]));
}

#[test]
fn json_estragado_da_mensagem() {
    let fundo = "[".repeat(100_000);
    for s in ["{\"a\": }", "", "[1,", "\"\\u12", "\"\\ud83d\\u0041", "[1] x", "{\"a\"", fundo.as_str()] {
        let e = ler_json(s).unwrap_err().to_string();
        assert!(e.starts_with("Este JSON tem um erro perto do caractere"), "{e}");
    }
}

#[test]
fn numeros_em_portugues_sem_estragar_codigos() {
    for (a, b) in [("1.234,56", "1234.56"), ("1,234.56", "1234.56"), ("-0,5", "-0.5"), ("50", "50")] {
        assert_eq!(numero(a).as_deref(), Some(b));
    }
    for s in ["007", "01310-100", "12/03/2024", "11 99999-0000", "1.2.3", "12345678901234567", "", "٣"] {
        assert_eq!(numero(s), None, "{s}");
    }
}

#[test]
fn xlsx_tem_nomes_de_planilha_validos() {
    let f = std::env::temp_dir().join(format!("Planilha ção {}.xlsx", std::process::id()));
    let folha = |n: &str, l: &[&str]| Folha { nome: n.into(), linhas: l.iter().map(|x| t(&[x])).collect() };
    let longo = "é".repeat(40);
    gravar_xlsx(&[folha("a/b", &["x", "1,5"]), folha("a b", &["<&>\u{1}😀"]), folha(&longo, &[]), folha(&longo, &[])], &f).unwrap();
    let mut z = zip::ZipArchive::new(std::fs::File::open(&f).unwrap()).unwrap();
    let mut parte = |n: &str| {
        let mut s = String::new();
        z.by_name(n).unwrap().read_to_string(&mut s).unwrap();
        roxmltree::Document::parse(&s).unwrap_or_else(|e| panic!("{n}: {e}"));
        s
    };
    let w = parte("xl/workbook.xml");
    assert!(w.contains("name=\"a b\"") && w.contains("name=\"a b 2\""), "{w}");
    assert!(parte("xl/worksheets/sheet1.xml").contains("<v>1.5</v>"));
    assert!(parte("xl/worksheets/sheet2.xml").contains("&lt;&amp;&gt;😀"));
    for n in ["[Content_Types].xml", "_rels/.rels", "xl/_rels/workbook.xml.rels", "xl/styles.xml", "xl/worksheets/sheet4.xml"] {
        parte(n);
    }
    assert_eq!((coluna(0), coluna(26), coluna(702)), ("A".into(), "AA".into(), "AAA".into()));
}

#[test]
fn legendas_vao_e_voltam() {
    let srt = "1\n00:00:01,500 --> 00:00:03,000\nOlá\n\n2\n00:01:00,000 --> 00:01:02,000\n<i>Fim</i>\n";
    let vtt = legendas::para_vtt(srt).unwrap();
    assert!(vtt.starts_with("WEBVTT\n\n00:00:01.500 --> 00:00:03.000\nOlá"), "{vtt}");
    assert_eq!(legendas::para_srt(&vtt).unwrap(), srt);
    assert_eq!(legendas::para_texto(srt).unwrap(), "Olá\nFim\n");
    assert!(legendas::para_srt("WEBVTT\n\n01:02.5 --> 01:03.5\n<v Ana>Oi</v>").unwrap().contains("00:01:02,500 --> 00:01:03,500\nOi\n"));
    assert_eq!(legendas::para_srt("nada").unwrap_err().to_string(), "Não há legendas neste arquivo.");
}

#[test]
fn todo_alvo_existe_e_nunca_e_o_proprio_formato() {
    for n in ["a.pdf", "a.jpeg", "a.HEIC", "a.md", "a.htm", "a.csv", "a.json", "a.epub", "a.cbz", "a.srt", "a.svg", "a.xps", "a.tiff"] {
        let l = formatos::alvos(n);
        assert!(!l.is_empty(), "{n}");
        assert!(l.iter().all(|f| f.id != formatos::sigla(n)), "{n}");
    }
    let ids = |l: Vec<&formatos::Fmt>| l.iter().map(|f| f.id).collect::<Vec<_>>();
    assert_eq!(ids(formatos::alvos_comuns(&["a.md", "a.csv", "a.xps", "a.heic"])), ["pdf", "docx"]);
    assert!(formatos::alvos("a.xyz").is_empty() && formatos::alvos("a.docx").is_empty() && formatos::alvos("a.dwg").is_empty());
    assert_eq!(["a.JPEG", "a.htm", "a.markdown", "a.tiff", "a.b.PDF", "sem"].map(formatos::sigla), ["jpg", "html", "md", "tif", "pdf", ""]);
}

#[test]
fn texto_em_qualquer_codificacao() {
    assert_eq!(texto::decodificar(b"a\xE7\xE3o"), "ação");
    assert_eq!(texto::decodificar("\u{FEFF}ação".as_bytes()), "ação");
    let u16: Vec<u8> = "\u{FEFF}ação 😀".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(texto::decodificar(&u16), "ação 😀");
    let d = texto::ler("um\r\ndois\r\n\r\n \r\ntrês\u{C}quatro");
    assert_eq!(d.paragrafos().map(|p| p.texto()).collect::<Vec<_>>(), ["um\ndois", "três", "quatro"]);
}
