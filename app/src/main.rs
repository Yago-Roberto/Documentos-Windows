// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Documentos para Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod aba;
mod autoteste;
mod bancada;
mod comentar;
mod comparacao;
mod folhas;
mod medir;
mod janela;
mod motor;
mod oficina;
mod pintura;
mod tela;
mod win;

use std::path::PathBuf;

use fltk::{app, dialog};
use guardado::{Janela, Pastas, entregar};
use nucleo::Erro;

fn main() {
    // O instalador usa estes dois, para a lista do "Abrir com" ter um dono só
    match std::env::args().nth(1).as_deref() {
        Some("--entrar-no-abrir-com") => std::process::exit(win::entrar_no_abrir_com(&janela::TIPOS).is_err().into()),
        Some("--sair-do-abrir-com") => return win::sair_do_abrir_com(&janela::TIPOS),
        _ => {}
    }
    let r = if std::env::var_os("DOCUMENTOS_AUTOTESTE").is_some() {
        autoteste::rodar().map(|()| println!("AUTOTESTE: tudo certo"))
    } else {
        abrir().inspect_err(|e| dialog::alert_default(&e.to_string()))
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn abrir() -> Result<(), Erro> {
    // A outra cópia do programa pode ter sido aberta em outra pasta
    let arquivos: Vec<PathBuf> = std::env::args_os().skip(1).map(|a| std::path::absolute(&a).unwrap_or(a.into())).collect();
    let pastas = Pastas::do_sistema();
    let Some(unica) = Janela::unica(&pastas)? else {
        win::dar_a_vez();
        return entregar(&pastas, &arquivos);
    };
    // O outro processo não consegue avisar a janela: esta thread olha a pasta de pedidos por ela
    let (manda, recebe) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().name("pedidos".into()).spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(250));
            if let Some(l) = unica.receber() {
                if manda.send(l).is_err() {
                    return;
                }
                app::awake();
            }
        }
    });

    let _a = app::App::default();
    let eu = janela::App::novo(pastas);
    eu.borrow_mut().mostrar();
    for p in &arquivos {
        eu.borrow_mut().abrir(p);
    }
    while !eu.borrow().acabou {
        janela::volta(&eu, 0.4);
        while let Ok(l) = recebe.try_recv() {
            let mut a = eu.borrow_mut();
            for p in &l {
                a.abrir(p);
            }
            a.para_a_frente();
        }
    }
    Ok(())
}
