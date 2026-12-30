// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Datas curtas em português.

use chrono::{DateTime, Datelike, Days, TimeZone};

/// "Agora", "Há 5 min", "Hoje, 14:30", "Ontem, 09:10", "12 de mar." ou "12/03/2024".
pub fn quando_foi<Z: TimeZone>(t: &DateTime<Z>, agora: &DateTime<Z>) -> String {
    let passou = agora.clone().signed_duration_since(t);
    let segundos = passou.num_milliseconds();
    if (0..60_000).contains(&segundos) {
        return "Agora".into();
    }
    if (0..3_600_000).contains(&segundos) {
        return format!("Há {} min", passou.num_minutes());
    }
    let (d, a) = (t.naive_local(), agora.naive_local());
    if d.date() == a.date() {
        return d.format("Hoje, %H:%M").to_string();
    }
    if a.date().checked_sub_days(Days::new(1)) == Some(d.date()) {
        return d.format("Ontem, %H:%M").to_string();
    }
    if d.year() != a.year() {
        return d.format("%d/%m/%Y").to_string();
    }
    const MESES: [&str; 12] = ["jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.", "dez."];
    format!("{} de {}", d.day(), MESES[d.month0() as usize])
}
