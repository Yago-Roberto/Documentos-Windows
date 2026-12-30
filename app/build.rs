// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O ícone, o nome e a versão que o Windows mostra para o executável.

fn main() {
    println!("cargo::rerun-if-changed=documentos.ico");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() || std::env::var("CARGO_FEATURE_GUI").is_err() {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_icon("documentos.ico")
        // O "Abrir com" mostra a descrição como nome do programa
        .set("FileDescription", "Documentos")
        .set("ProductName", "Documentos")
        .set("OriginalFilename", "documentos.exe")
        .set("LegalCopyright", "Copyright (C) 2026 Yago Roberto Reis Costa. GPL-3.0-or-later.")
        .set_language(0x0416);
    if let Err(e) = r.compile() {
        panic!("recursos do executável: {e}");
    }
}
