// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Nomes, tamanhos, datas e o que cada arquivo diz de si.

use chrono::{DateTime, Duration, FixedOffset, TimeZone, Utc};
use nucleo::arquivo::{livre, nome_limpo, reservado, sem_extensao, tamanho_legivel};
use nucleo::metadados::{Metadados, data_exif, data_iso, data_pdf, do_xml, ler};
use nucleo::quando::quando_foi;

fn t(s: &str) -> Option<i64> {
    Some(DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis())
}

#[test]
fn datas_dos_arquivos() {
    let fuso = FixedOffset::west_opt(3 * 3600).unwrap();
    assert_eq!(data_pdf("D:20240512101500-03'00'", &Utc), t("2024-05-12T13:15:00Z"));
    assert_eq!(data_pdf("D:20240512101500Z", &fuso), t("2024-05-12T10:15:00Z"));
    assert_eq!(data_pdf("D:20240512101500", &fuso), t("2024-05-12T13:15:00Z"));
    assert_eq!(data_pdf("D:2024", &fuso), t("2024-01-01T03:00:00Z"));
    assert_eq!(data_exif("2024:05:12 10:15:09", &fuso), t("2024-05-12T13:15:09Z"));
    assert_eq!(data_iso("2024-05-12T10:15:00Z", &fuso), t("2024-05-12T10:15:00Z"));
    assert_eq!(data_iso("2024-05-12T10:15:00", &fuso), t("2024-05-12T13:15:00Z"));
    // Câmera sem relógio e datas que não existem
    assert_eq!(data_exif("0000:00:00 00:00:00", &fuso), None);
    for s in ["D:20241399", "ontem", "D:20240512101500-99'99'", ""] {
        assert_eq!(data_pdf(s, &fuso), None, "{s}");
    }
}

#[test]
fn propriedades_do_office() {
    let w = do_xml("<cp:coreProperties><dc:title>Laudo &amp; fotos</dc:title><dc:creator>Jos&#233;</dc:creator><dcterms:created xsi:type=\"dcterms:W3CDTF\">2024-05-12T10:15:00Z</dcterms:created></cp:coreProperties>", &Utc);
    assert_eq!(w, Metadados { data: t("2024-05-12T10:15:00Z"), titulo: Some("Laudo & fotos".into()), autor: Some("José".into()) });
    let o = do_xml("<office:meta><meta:initial-creator>Ana</meta:initial-creator><dc:creator>Bia</dc:creator><dc:title/></office:meta>", &Utc);
    assert_eq!(o, Metadados { autor: Some("Ana".into()), ..Default::default() });
    assert_eq!(ler(std::path::Path::new("Não existe.pdf"), &Utc), Metadados::default());
}

#[test]
fn datas_em_portugues() {
    let agora = Utc.with_ymd_and_hms(2026, 6, 15, 14, 0, 0).unwrap();
    let ha = |s: i64| quando_foi(&(agora - Duration::seconds(s)), &agora);
    assert_eq!((ha(5), ha(300), ha(7200), ha(86_400)), ("Agora".into(), "Há 5 min".into(), "Hoje, 12:00".into(), "Ontem, 14:00".into()));
    assert_eq!((ha(86_400 * 95), ha(86_400 * 400)), ("12 de mar.".into(), "11/05/2025".into()));
}

#[test]
fn nomes_que_o_windows_aceita() {
    for (a, b) in [("a/b\\c.pdf", "a_b_c.pdf"), ("..", "documento"), ("nul.pdf", "_nul.pdf"), (" relatório. ", "relatório"), ("a\nb", "a_b")] {
        assert_eq!(nome_limpo(a), b);
    }
    assert!(reservado("COM1") && reservado("lpt9.txt") && !reservado("COM") && !reservado("COM10") && !reservado("CONTA.pdf"));
    assert_eq!((sem_extensao("a.b.pdf"), sem_extensao(".oculto"), sem_extensao("x")), ("a.b", ".oculto", "x"));
    assert_eq!([900, 2048, 1_572_864, 3_221_225_472].map(tamanho_legivel), ["900 B", "2 KB", "1,5 MB", "3,0 GB"]);
}

#[test]
fn nome_livre_nunca_e_o_de_outro_arquivo() {
    let p = std::env::temp_dir().join(format!("Livre ção {}", std::process::id()));
    std::fs::create_dir_all(&p).unwrap();
    let f = p.join("Laudo.v1.pdf");
    assert_eq!(livre(&f), f);
    std::fs::write(&f, "").unwrap();
    std::fs::write(p.join("Laudo.v1 (2).pdf"), "").unwrap();
    assert_eq!(livre(&f), p.join("Laudo.v1 (3).pdf"));
}
