// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O que um arquivo diz de si mesmo: quando foi feito, o título e o autor.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, TimeZone, Utc};
use mupdf::MetadataName;

use crate::conv::formatos::{Origem, extensao, origem};
use crate::conv::html::decodificar;
use crate::conv::{Achar, re};
use crate::pdf;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metadados {
    /// Quando foi criado, em milissegundos.
    pub data: Option<i64>,
    pub titulo: Option<String>,
    pub autor: Option<String>,
}

/// O que não der para saber vem vazio.
pub fn ler<Z: TimeZone>(p: &Path, fuso: &Z) -> Metadados {
    let nome = crate::arquivo::nome(p);
    let r = match origem(&nome) {
        Some(Origem::Imagem) => da_foto(p, fuso),
        Some(Origem::Pdf | Origem::Livro | Origem::Epub) => do_documento(p, fuso),
        _ if matches!(extensao(&nome).as_str(), "docx" | "xlsx" | "pptx" | "docm" | "xlsm" | "pptm" | "odt" | "ods" | "odp") => {
            do_office(p, fuso)
        }
        _ => None,
    };
    r.unwrap_or_default()
}

fn cheio(s: String) -> Option<String> {
    let s = s.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!s.is_empty()).then(|| s.to_owned())
}

fn da_foto<Z: TimeZone>(p: &Path, fuso: &Z) -> Option<Metadados> {
    let x = exif::Reader::new().read_from_container(&mut BufReader::new(File::open(p).ok()?)).ok()?;
    let campo = |t| match &x.get_field(t, exif::In::PRIMARY)?.value {
        exif::Value::Ascii(v) => cheio(String::from_utf8_lossy(v.first()?).into_owned()),
        _ => None,
    };
    let data = campo(exif::Tag::DateTimeOriginal).or_else(|| campo(exif::Tag::DateTime));
    Some(Metadados { data: data.and_then(|d| data_exif(&d, fuso)), titulo: None, autor: campo(exif::Tag::Artist) })
}

fn do_documento<Z: TimeZone>(p: &Path, fuso: &Z) -> Option<Metadados> {
    let d = pdf::abrir(p).ok()?;
    let campo = |n| d.metadata(n).ok().and_then(cheio);
    Some(Metadados {
        data: campo(MetadataName::CreationDate).and_then(|s| data_pdf(&s, fuso)),
        titulo: campo(MetadataName::Title),
        autor: campo(MetadataName::Author),
    })
}

/// Word, Excel e PowerPoint guardam isso em docProps/core.xml; o OpenDocument, em meta.xml.
fn do_office<Z: TimeZone>(p: &Path, fuso: &Z) -> Option<Metadados> {
    let mut z = zip::ZipArchive::new(BufReader::new(File::open(p).ok()?)).ok()?;
    let nome = ["docProps/core.xml", "meta.xml"].into_iter().find(|n| z.by_name(n).is_ok())?;
    let mut b = Vec::new();
    z.by_name(nome).ok()?.take(1 << 20).read_to_end(&mut b).ok()?;
    Some(do_xml(&String::from_utf8_lossy(&b), fuso))
}

pub fn do_xml<Z: TimeZone>(x: &str, fuso: &Z) -> Metadados {
    let campo = |r: &fancy_regex::Regex| r.grupos(x).and_then(|m| cheio(decodificar(&m[1])));
    let data = campo(re!(r"<dcterms:created(?:\s[^>]*)?>([^<]*)</dcterms:created>"))
        .or_else(|| campo(re!(r"<meta:creation-date(?:\s[^>]*)?>([^<]*)</meta:creation-date>")));
    Metadados {
        data: data.and_then(|d| data_iso(&d, fuso)),
        titulo: campo(re!(r"<dc:title(?:\s[^>]*)?>([^<]*)</dc:title>")),
        autor: campo(re!(r"<meta:initial-creator(?:\s[^>]*)?>([^<]*)</meta:initial-creator>"))
            .or_else(|| campo(re!(r"<dc:creator(?:\s[^>]*)?>([^<]*)</dc:creator>"))),
    }
}

/// Hora local em milissegundos. Na hora que se repete no fim do horário de verão, vale a primeira.
pub(crate) fn em_ms<Z: TimeZone>(t: NaiveDateTime, fuso: &Z) -> Option<i64> {
    fuso.from_local_datetime(&t).earliest().map(|d| d.timestamp_millis())
}

/// "2024:05:12 10:15:00", na hora de onde a foto foi tirada.
pub fn data_exif<Z: TimeZone>(s: &str, fuso: &Z) -> Option<i64> {
    em_ms(numeros(s)?, fuso)
}

/// "D:20240512101500-03'00'". Só o ano é obrigatório.
pub fn data_pdf<Z: TimeZone>(s: &str, fuso: &Z) -> Option<i64> {
    let r = re!(r"^(?:D:)?([0-9]{4})([0-9]{2})?([0-9]{2})?([0-9]{2})?([0-9]{2})?([0-9]{2})?\s*(?:([-+])([0-9]{2})'?([0-9]{2})?'?|(Z).*)?$");
    let Some(m) = r.grupos(s.trim()) else { return data_iso(s, fuso) };
    let n = |i: usize, vazio: u32| m.get(i).map_or(Some(vazio), |x| x.as_str().parse().ok());
    let t = NaiveDate::from_ymd_opt(n(1, 0)? as i32, n(2, 1)?, n(3, 1)?)?.and_hms_opt(n(4, 0)?, n(5, 0)?, n(6, 0)?)?;
    if let Some(sinal) = m.get(7) {
        let v = (n(8, 0)? * 3600 + n(9, 0)? * 60) as i32;
        return em_ms(t, &FixedOffset::east_opt(if sinal.as_str() == "-" { -v } else { v })?);
    }
    if m.get(10).is_some() { em_ms(t, &Utc) } else { em_ms(t, fuso) }
}

/// "2024-05-12T10:15:00Z", com ou sem fuso, ou só o dia.
pub fn data_iso<Z: TimeZone>(s: &str, fuso: &Z) -> Option<i64> {
    match DateTime::parse_from_rfc3339(s.trim()) {
        Ok(d) => Some(d.timestamp_millis()),
        Err(_) => em_ms(numeros(s)?, fuso),
    }
}

fn numeros(s: &str) -> Option<NaiveDateTime> {
    let n: Vec<u32> = s.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).take(6).map(|x| x.parse().unwrap_or(0)).collect();
    if n.len() < 3 || !(1900..=9999).contains(&n[0]) {
        return None;
    }
    let v = |i: usize| n.get(i).copied().unwrap_or(0);
    NaiveDate::from_ymd_opt(n[0] as i32, n[1], n[2])?.and_hms_opt(v(3), v(4), v(5))
}
